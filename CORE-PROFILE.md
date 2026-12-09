# PAIRL Core Profile (v1.6+)

> **Purpose:** A minimal, high-signal entry profile for teams adopting PAIRL for
> verifiable context compression, multi-agent attribution, and auditability —
> without needing the full 1,700-line specification on day one.
> Every Core Profile message is 100% valid under [SPEC.md](SPEC.md).

---

## 1. What is in the Core Profile?

The Core Profile covers the **six empirically validated primitives** that drive
PAIRL's hallucination reduction, prompt-cache compatibility, and offline
auditability:

| Primitive | Syntax | Normative Spec | Why it is Core |
|---|---|---|---|
| **Turn Markers** | `#u1`, `#a2`, `#s3` (2-party) · `#msg m1 r=<speaker> parent=-` (>2 speakers) | §3.3, V11 | Preserves speaker attribution deterministically across compressed history |
| **Extractive Quotes** | `#req content="… [...] …" @rid=q1` · `#rpt content="…" @rid=q2` | §3.1, V15 | Byte-exact source fragments ("LLM selects, code copies"); `mode=cond` required for any paraphrase |
| **Lossless Records** | `#fact key=value @rid=f1` · `#ref k=ref:...` · `#evid claim="…" src=… conf=0.9` | §5, V2, V3, V6 | Authoritative channel for numbers, dates, IDs, URLs, and evidence |
| **Per-Body Legend** | Grow-only legend of constructs present + prohibitive fidelity rules | §12a, V13, V14 | Cuts decoder-spec overhead (~100–190 tok vs ~1,200 tok) while preserving cache prefixes |
| **Append-Only Session** | Frozen prefix chunks + frozen baseline legend + post-body addendum | §12b, V6 | Keeps downstream provider prompt caches warm across multi-turn conversations |
| **Content-Free Audit** | `pairl.audit.v1` (`input_body_sha256`, `wire_body_sha256`, `cut_map`) | SDK `verifyAuditProof` | Lets customers verify compression fidelity offline without storing plaintext at a proxy |

---

## 2. Minimal Core Example

```pairl
#u1
#req content="API latency spiked to 800ms P99 after the Redis upgrade. [...] connection pool exhaustion starting at 14:32 UTC." @rid=q1
#fact p99_latency=800ms @rid=f1
#fact issue_start="14:32 UTC" @rid=f2
#a2
#rpt content="Redis 7.2 lowered the default from 10000 to 4096." @rid=q2
#fact redis_default_maxclients=4096 @rid=f3
```

Multi-party conversation (>2 speakers — verbose `#msg` preserves every participant's name):

```pairl
#msg m1 r=alice parent=-
#req content="Budget ceiling is 120,000 EUR until 2026-11-15." @rid=q1
#msg m2 r=bob parent=m1
#rpt content="Agreed — Platform team owns the SLA 99.9% risk." @rid=q2
#msg m3 r=carol parent=m2
#req content="Exception: EU customer data must stay in Frankfurt (DSGVO Art. 28)." @rid=q3
```

---

## 3. Optional Extensions (Outside Core)

The following [SPEC.md](SPEC.md) features remain fully supported by all three
reference implementations (`pairl` in TypeScript, Python, and Rust) and are
layered cleanly on top of Core when needed:

- **Optional Stance Intents (§4):** 29 compact speech-act atoms (`req`, `wrn`, `dis`, `ack`, …) with style/length/mood parameters (`t,s,l,m,a,u,fmt`).
- **Columnar Record Blocks (§3.4, V12):** `#evid[claim,src,conf]` / `#quota[type,total,used,rem]` for schema-heavy batches (~40% fewer tokens, canonical-hash-invariant under §9.4a).
- **Economic & Budget Records (§6, V8):** `@budget`, `@limit`, `#cost`, `#quota`.
- **Tool-Use Records (§7, V9):** `#call`, `#ret`, `#think`, `#edit`, `#s` state tokens, and `>>> ... <<<` verbatim content blocks.
- **Draft v1.7 Extensions:** [K1 Context Register (`@src` / `@sup` / V16)](docs/K1-CONTEXT-REGISTER.md) and [A2A-Native Output](PLAN-v1.7.md).

---

## 4. Conformance Checklist for Core Implementers

1. Parse & validate bodies with `validateBody` (enforces V2, V3, V6, V11, V12).
2. Run V15 `verifyExtractBody` on every unmarked `#req`/`#rpt` record before emission.
3. Deliver with a §12a per-body legend passing V13 + V14 (or full decoder spec fallback on unknown constructs).
4. In multi-turn sessions, maintain byte-identical prefixes per §12b (`appendSessionChunk` + `verifyPrefixStability`).
5. For regulated / enterprise deployments, emit `pairl.audit.v1` proofs verifiable offline via `pairl verify-audit`.
