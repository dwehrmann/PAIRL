# K1 Context Register — State-Aware Extractive Memory (`@src` / `@sup` / V16)

> **Status:** Draft specification & experimental reference implementation (pre-v1.7).
> Not normative in [SPEC.md](../SPEC.md) until validated on the R5 revision benchmark
> in `pairl-bench` (following the v1.6 evidence-gating rule).

---

## 1. Problem: Stale Values in Append-Only Histories

PAIRL v1.6 §12b keeps compressed conversation prefixes **append-only and
byte-identical** so provider prompt caches stay warm across turns. When a
conversation revises a value across turns (e.g., a budget changes from `120,000 EUR`
in turn 1 to `145,000 EUR` in turn 5, or a deadline moves from `Nov 15` to `Nov 30`),
an append-only body MUST NOT rewrite turn 1 — yet downstream readers can still
accidentally quote the superseded value.

**K1 solves this without breaking §12b cache prefixes:**

1. Facts carry optional provenance (`@src=<rid>`) and supersession (`@sup=<old_rid>`) tags inside the append-only body.
2. A **deterministic Current-State View** is materialized from those tags and placed at the **volatile tail** of the request (after the cached prefix), listing only active (non-superseded) values together with their source RID.

---

## 2. Syntax Extensions (Backward-Compatible Trailing Tags)

Trailing `@`-tags on `#fact` records extend `@m=` and `@rid=` with two optional
keys:

- `@src=<rid>` — points to the `@rid` of the `#req`, `#rpt`, `#evid`, or `#ref`
  record in the same body that verbatim-grounds this fact.
- `@sup=<old_rid>` — points to the `@rid` of an earlier `#fact` record that this
  record supersedes (replaces).

Example:

```pairl
#u1
#req content="Initial budget ceiling is 120000 EUR, deadline 2026-11-15." @rid=q1
#fact budget="120000 EUR" @rid=f1 @src=q1
#fact deadline=2026-11-15 @rid=f2 @src=q1
#a2
#rpt content="Updated: budget revised to 145000 EUR and deadline moved to 2026-11-30." @rid=q2
#fact budget="145000 EUR" @rid=f3 @src=q2 @sup=f1
#fact deadline=2026-11-30 @rid=f4 @src=q2 @sup=f2
```

### Canonical Trailing-Tag Order (§9.4 extension)

When serializing a record, trailing tags appear in fixed order:

```
@m=<turn> @rid=<id> @src=<rid> @sup=<old_rid>
```

---

## 3. Deterministic Current-State Materialization

Given a PAIRL body or parsed `Message`:

1. Collect all `#fact` records in source order.
2. Every `#fact` with `@sup=<old_rid>` marks `<old_rid>` as superseded.
3. The **active register** consists of all `#fact` records whose `@rid` is NOT
   superseded by any later `#fact`.
4. The **Current-State View** renders the active register deterministically for
   injection at the volatile tail of the prompt (never inside the cached prefix):

```pairl
[PAIRL Current State]
#fact budget="145000 EUR" @rid=f3 @src=q2 @sup=f1
#fact deadline=2026-11-30 @rid=f4 @src=q2 @sup=f2
```

Because the body prefix is never mutated and the Current-State View rides at the
request tail alongside the live user turn, **§12b prefix byte-stability stays 100% intact**.

---

## 4. Validation Rule V16 — Context-Register Grounding & Lineage Integrity

When `@src=` or `@sup=` tags are present on `#fact` records:

1. **Source reference exists:** every `@src=<rid>` MUST match the `@rid` of a
   `#req`, `#rpt`, `#evid`, or `#ref` record in the same body.
2. **Supersession target exists & is acyclic:** every `@sup=<old_rid>` MUST match
   an earlier `#fact` record's `@rid` in the same body; self-supersession
   (`@rid=f1 @sup=f1`) and cycles (`f1 -> f2 -> f1`) are errors.
3. **Byte-grounded value check (when `@src` points to `#req`/`#rpt`/`#evid`):**
   every value in the `#fact` record MUST appear verbatim (case-insensitive,
   whitespace-collapsed) inside the referenced `@src` record's text (`content`
   for `#req`/`#rpt`, `claim` for `#evid`). This prevents an encoder from
   hallucinating ungrounded state entries.

**Error behavior:** violation of (1), (2), or (3) is a `V16` error in strict mode
(and warning in loose mode for byte-grounding when `@src` points to an opaque `#ref`).

---

## 5. Bridge to v1.7 Grounded A2A Output

The exact same V16 grounding check applies on the **response side** ([PLAN-v1.7.md](../PLAN-v1.7.md)):
when an agent emits a PAIRL A2A answer containing `#fact ... @src=<rid>`, a
gateway or downstream agent can verify mechanically that every claimed value
traces back to a verified context record before accepting the answer.
