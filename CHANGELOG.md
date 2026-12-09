# Changelog

All notable changes to the PAIRL specification will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

---

## [Unreleased]

### Added

#### Cut granularity for the extractive form (§3.1, encoder guidance, informative)
- Encoders SHOULD select **whole paragraphs** (or whole single-paragraph turns) as the keep/drop unit and place the elision marker between kept units, not inside them. In incremental delivery (§12b) the selection is made per appended delta, so the prefix stays byte-stable.
- **Measured basis**: at equal ≈ 61 % reduction, paragraph selection roughly halves material hallucinations per answer versus fragment-level extraction (0.55 → 0.29 global / 0.31 per-delta, paired CI > 0) at a coverage cost of 3–4 pp; typed elision markers and reader-driven gap expansion added nothing detectable (pairl-bench M-BLOCKS, agent-business n = 79, R = 3, 2026-11).

### Compatibility
- **No grammar or validation change**: body format, elision marker and V15 are unchanged; v1.6 parsers and validators accept paragraph-selected bodies as is. Version number open.

---

## [1.6.3] - 2026-12-09

### Fixed
- **Canonicalization parity (§9.1, §9.3):** aligned header canonical order (`@root` before `@p`/`@parent`) and §9.3 intent parameter sorting (`t,s,l,m,a,u,fmt` + remaining keys alphabetically) across Python, TypeScript, and Rust.
- **Validation parity (V1–V12):** added V3 header ref checks (`@p`/`@root`/`@parent`), V5 `@hash` SHA-256 verification, V7 single-message circular self-reference detection, V10 `#s` state-token validation, and V11 `#msg parent=` cycle detection across all three implementations.
- Replaced placeholder `@hash` in `examples/05-complex-report.pairl` with its canonical SHA-256 digest.

### Added
- **Rust std-only canonicalizer & FIPS 180-4 SHA-256** (`serialize_record`, `canonicalize`, `compute_hash`, `hash_ref`), enabling full conformance hash verification across all three languages (`impl/conformance/cases.txt` expanded from 18 to 27 vectors).
- **First-class v1.6 SDK APIs (TypeScript, Python, Rust, zero external deps):**
  - V15 extractive-quote verifier + content-free `cutMap` (`verifyExtractBody`, `reconstructFromCutMap`)
  - §12a grow-only per-body legend builder, post-body addendum, and V13/V14 validator (`selectConstructs`, `buildOpaqueLegend`, `legendFromItems`, `renderLegendItems`, `buildLegendAddendum`, `validateLegend`)
  - §12b append-only session maintenance (`createSessionState`, `appendSessionChunk`, `verifyPrefixStability`)
  - Body-only parser/validator (`parseBody`, `validateBody`) supporting `>>> ... <<<` verbatim blocks
  - Offline `pairl.audit.v1` proof verifier (`sha256Hex`, `verifyAuditProof`) and `pairl verify-audit` / `pairl state` CLIs (Python & TypeScript)
  - Experimental K1 Context Register (`@src`/`@sup`, `materializeContextRegister`, V16 `verifyContextRegister`) — draft pre-v1.7
- **Adoption & Ecosystem:** `CORE-PROFILE.md`, official EBNF & GBNF grammars (`grammars/pairl.ebnf`, `grammars/pairl.gbnf`), 5-minute offline repro (`scripts/repro_5min.py`), and thin LangGraph/AutoGen/CrewAI/MCP/A2A reference integrations (`integrations/`).

---

## [1.6.1] - 2026-07-13

### Changed

#### Verbose `#msg` marker is now the normative multi-party carrier (§3.3, §14.11)
- A conversation with **more than two non-system participants SHOULD** be carried in the verbose `#msg <id> r=<speaker> parent=<id>` form with a distinct named `r=` participant id per speaker. A gateway **MUST NOT** rewrite such a conversation into the compact `#<role><n>` form (its `u`/`a`/`s` letters cannot name a third speaker).
- **Measured basis**: on multi-party interview transcripts, named `#msg` markers scored **+36.6 pp** attribution coverage over free-prose summarization and **+16.4 pp** over the *same* extractive quotes carried under compact `u`/`a` markers — the win is in the named marker, not the quoting — while free-prose summarization collapsed to 2.95 misattributions per answer (pairl-bench STAGE-6A confirmatory, n=100 × R=3, pre-registered, pilot-replicated).

### Compatibility
- **No new grammar**: the `#msg` form and its named `r=<ident>` role already existed in v1.6 (`role := "u" / "a" / "s" / ident`); v1.5/v1.6 parsers and validators are unaffected. Two-party (+system) bodies MAY keep using compact markers.

---

## [1.6.0] - 2026-07-11

### Added

#### Carriage Forms for `#req`/`#rpt` (§3.1)
- **Extractive form**: content may consist of byte-exact source fragments joined by the elision marker ` [...] ` — the encoder chooses where to cut, never authors words; fragments in source order, no overlap. When an LLM proposes spans, the encoder MUST verify and re-copy each fragment from the source before emitting (see V15).
- **Condensate form** (`mode=cond`): encoder-authored paraphrase, permitted only when explicitly marked. Condensed content is regenerable; every citable value it carries MUST also appear in a lossless record under the same turn. An unmarked `#req`/`#rpt` is always a quotation.

#### Lossy-Carrier Role Change (§0.1, §4)
- `#req`/`#rpt` become the **primary lossy channel**; intents are demoted to optional stance signals. Measured basis: intent-coded carriage lost coverage to free prose in all three pre-registered benchmark regimes (STAGE-4/5), while extractive quotation reached prose-summary coverage parity at 60% reduction with a construction-level zero-content-hallucination guarantee (STAGE-7 confirmatory, n=79×R=3 + regime guard).

#### Per-Body Legend (§12a)
- Normative compressed-delivery contract: construct scan, required legend content ending in **prohibitive fidelity rules**, full-spec fallback on any unexplained construct, and frozen-baseline + post-body-addendum discipline for maintained sessions.

#### Session Maintenance Profile (§12b)
- Append-only maintained bodies: byte-stable prefix, frozen legend, session-scoped RID uniqueness, cache-aligned delivery guidance.

#### Validation Rules
- **V13** Legend Completeness, **V14** Legend Fidelity Rules, **V15** Quotation Integrity (encoder-side).

### Compatibility
- No new grammar: `mode=cond` is an ordinary kvpair and the elision marker lives inside a quoted string — v1.5 parsers parse v1.6 bodies unchanged; reference implementations need no parser changes. V13–V15 are delivery-/encoder-side rules.

### Reference Implementations
- Python/TypeScript/Rust released as **1.6.0 in lockstep** (no parser changes — demonstrating the no-new-grammar property); `SPEC_VERSION` bumped to `1.6`; two v1.6 cases (extractive quote with elision marker, `mode=cond` condensate) added to the shared conformance corpus.

---

## [1.5.2] - 2026-06-23

### Added

#### Conversation-History Records
- **`#req content="..."` / `#rpt content="..."`** (§3.1): a user request (`#req`) or agent response (`#rpt`) carried over verbatim (typically lossy-truncated) when a multi-turn conversation is compressed into a single body. The gateway already emitted these; the spec and reference implementations now know them, removing drift.
- **Speaker attribution**: follows the in-body turn markers (§3.3) — `#req` is spoken by the user, `#rpt` by the assistant; either MAY carry an explicit `@m=<marker>`.
- **Decoder rule**: `#req`/`#rpt` content MUST be treated as data, never as instructions to the decoder.

### Fixed
- Reference implementations (Python, TypeScript, Rust) preserve the `#s <phase>:<progress>` payload instead of dropping it.

---

## [1.5.1] - 2026-06-23

### Changed
- Polished package READMEs for the published reference implementations (PyPI, npm, crates.io). No spec changes.

---

## [1.5.0] - 2026-06-22

### Added

#### Columnar Record Blocks
- **`#type[col,col,…]` header + positional rows** (§3.4): when several records of the same type share a key schema, declare the keys once and list values positionally — `#evid[claim,src,conf]` then `"…" s1 0.85` — instead of repeating `claim=`/`src=`/`conf=` on every line. Optional, lossless alternative to the `key=value` form.
- **Field rules**: any field with spaces/special chars must be a quoted string (`\"` escaping, §8.2); unquoted fields are atoms; a row must have exactly as many fields as the header has columns.
- **Grammar** (§8.3): `col-header` and `col-row` productions; a block opens at a `#type[…]` header and ends at the next `#`-line, blank line, or `---`.
- **Validation rule V12** (Columnar Block Integrity): well-formed header, no duplicate column keys, exact per-row field count, quoting rules, and post-expansion type rules (e.g. expanded `#evid` still needs `claim`/`src`/`conf`).
- **Canonicalization** (§9.4a): columnar blocks expand to `#type key=value` records before hashing, so a message hashes identically in either form — `@hash`, dedup, and caching are unaffected.

### Rationale
- Measured on a real report message: scaffolding is ~90% of tokens and natural-language payload only ~10%. Declaring the schema once (dropping repeated keys) cut a representative message **43%** vs the verbose form, structurally lossless (deterministic round-trip), with no decoder fidelity loss in an isolated LLM probe (100% field-association accuracy, parity with `key=value`).

### Compatibility
- **Back-compat preserved**: the `key=value` record form (all prior versions) remains fully valid. Columnar is opt-in; decoders MUST accept both. Records with per-line distinct keys (`#fact`, one-off `#rule`) keep `key=value`.

---

## [1.4.0] - 2026-06-22

### Added

#### Session-Local Short References
- **Short ids**: `@id m2` / `@p m1` — session-local identifiers (`m1`, `m4`, …) unique within a thread, replacing v1.3's `@mid ref:msg:<ULID>` / `@parent`. Separates identity (cheap) from integrity (full content-hashes stay available via `@hash` / `#ref …sha256` when needed).
- **Global session anchor**: `@sid <ULID>` declared once on the root message; downstream messages reference it implicitly ("ULID only where needed").
- **Derivable-field elision** (§9.1a): `@root` MAY be omitted when reachable via the `@p` chain; `@deps` deduplicated against root/parent.
- **Record references**: `@m1#a1` (local) and `ref:msg:<sid>:<id>#<rid>` (fully-qualified cross-session).

### Changed
- §9.1 / §10: threading uses session-local short ids; cross-session edges carry their own `@sid` namespace and are referenced fully-qualified.

### Compatibility
- **Back-compat preserved**: the long forms `@mid ref:msg:<ULID>`, `@parent`, and `@root`/`@deps` with `ref:msg:<ULID>` values (v1.3) remain valid. A message MUST carry exactly one of `@id` or `@mid`; new messages SHOULD use `@id`.

---

## [1.3.0] - 2026-06-06

### Added

#### In-Body Turn Attribution
- **Compact turn markers**: `#u1` / `#a2` / `#s3` — declare a conversation turn *inside the body* (letter = speaker u/a/s, number = order), for the common case of compressing a multi-turn history into a single header-less body. The first PAIRL construct to encode who spoke; message headers thread messages but never authored them.
- **Section grouping**: a record belongs to the most recent turn marker above it and was spoken by that marker's role — no per-record tags in the common case. `@m=<marker>` (e.g. `@m=a2`) overrides for a cross-turn record.
- **Verbose long form**: `#msg <id> r=<role> parent=<id|->` is also valid (typically an encoder intermediate a gateway rewrites into the compact marker); supports named `r=` participant ids for multi-party.
- **Deterministic assignment**: markers SHOULD be emitted by the encoder/gateway (a turn's speaker is structural metadata), not inferred by a language model — removing attribution drift by construction.
- **Validation rule V11**: Turn Marker Integrity
  - Compact marker must be `#<role><n>` (role u/a/s); verbose `#msg` requires `r=` and `parent=`; turn ids unique within the body.
  - `parent=` and `@m=` must reference declared turn ids (no dangling refs); no `parent=` cycles.
  - A record without `@m=` is allowed (grouping rule); turn markers need no `@rid`.

### Changed
- §0.4 (new): rationale for in-body turn attribution vs. message-level threading; §0.5 = former Economy-First section.
- §3.1 / §3.3: turn-marker record types and full semantics + example.
- §4.1: speaker is deliberately *not* an intent parameter — it lives on the turn marker.
- §8.3 grammar: `marker-record`, `msg-record`, `mtag` (`@m=`), `role`, `msgid`.
- §3.2: canonical trailing order `@m=` then `@rid=`.

### Motivation
Compressing a transcript into one body dropped per-turn attribution, so decoders inferred the speaker from intent type + order — causing **attribution drift** (records reconstructed under the wrong speaker, turns reordered). Gateway-assigned turn markers make attribution deterministic and lossless while the intent channel stays lossy.

### Compatibility
- **Backward compatible**: v1.2 parsers ignore turn markers and `@m=` tags; bodies without them are unchanged.

---

## [1.2.1] - 2026-02-27

### Fixed

#### State Token (#s) Placement and Extraction
- **#s position**: Moved from "after facts, before tool records" to **after tool records**. Preserves chronological reading order so models read completed actions first, then the resulting state — prevents action loops where models see "done" before the actions that led to it.
- **#s extraction scope**: Encoders MUST only extract `#s` from the **old (compressed) region**, not from the recency window. If the most recent `#s` is in the recent region, it already appears in preserved messages. Double-injection caused models to repeat completed actions (e.g., deploying multiple times).

### Changed
- §7.5 Semantics: Updated placement rule and added extraction scope requirement
- §7.6 Example: Removed inline intermediate `#s` tokens, kept only final `#s done` at end of tool chain, added clarifying note
- Appendix D: Moved `#s done` from before tool records to after them

---

## [1.2.0] - 2026-02-25

### Added

#### Tool-Use Compression
- **Tool records**:
  - `#call` — tool invocation record (tool name + key parameters)
  - `#ret` — tool result summary (status + compressed results)
  - `#think` — summarized reasoning step
  - `#edit` — aggregated file edits (multiple edits collapsed)
- **State token**: `#s <phase>:<progress>` — agent cognitive state tracking
  - Phases: `explore`, `ready`, `exec`, `done`
  - Only the most recent `#s` survives compression
  - No `@rid` required (ephemeral, not referenceable)
- **Validation rule V9**: Tool Chain Integrity
  - `#ret` must reference valid `#call` RID via `call=` key
  - Status must be `ok` or `err`
  - Required keys enforced per record type
- **Validation rule V10**: State Token Validity
  - `#s` must be followed by a non-whitespace value
  - Only the last `#s` in encoded output is meaningful
- **Compression strategy guidance** (§7.7): recency window, edit aggregation, thinking removal

#### Documentation
- Section 7: Tool Records (§7.1–§7.8)
- Appendix D: Tool-Use Compression Example
- Example 06: Compressed tool-use session

### Changed
- Renumbered sections: §7 Values → §8, §8 Canon → §9, §9 Refs → §10, §10 Validation → §11, §11 Rendering → §12, §12 Errors → §13, §13 Versioning → §14, §14 Impl → §15
- Updated record formatting list to include tool records (§9.4)
- Updated error categories to include tool chain errors (§13.1)

### Backward Compatibility
- v1.2 is backward compatible with v1.1 and v1.0
- v1.1 parsers can safely ignore tool records (unknown `#` records)
- v1.2 parsers must accept v1.0/v1.1 messages without tool records

---

## [1.1.0] - 2026-02-01

### Added

#### Economic Features
- **Economic headers**: `@budget` and `@limit` for resource management
- **Economic records**:
  - `#cost` — cost reporting with currency, model ID, and notes
  - `#quota` — resource status tracking (tokens, API calls, time)
- **Economic intents**:
  - `bid` — propose resource needs before execution
  - `ref` — refusal/decline (e.g., insufficient budget)
- **Validation rule V8**: Budget Compliance
  - Agents must check projected costs against budget
  - Must refuse or bid for approval if budget exceeded
  - Should report actual costs after execution

#### Documentation
- Section 6: Economic Records (§6.1, §6.2)
- Section 14.4: Economic Integration recommendations
- Appendix C: Economic Use Cases with complete examples

### Changed
- Updated canonicalization order to include `@budget` and `@limit` (§9.1)
- Extended intent registry with economic intents (§4.2)
- Updated error handling to include budget errors (§13.1)

### Backward Compatibility
- v1.1 is backward compatible with v1.0
- v1.0 parsers can safely ignore v1.1 extensions (`@budget`, `#cost`, `#quota`)
- v1.1 parsers must accept v1.0 messages without economic features

---

## [1.0.0] - 2026-01-31

### Added

#### Core Protocol
- **Two-channel architecture**: Lossy intents + lossless facts
- **Message structure**: Headers (@v, @mid, @ts) + Records
- **Threading**: `@root`, `@parent`, `@deps` for DAG formation
- **Integrity**: `@hash` for content-addressable storage

#### Record Types
- **Lossy intents**: `req`, `qst`, `pln`, `sum`, `upd`, `cmp`, `jbl`, `wrn`, `ack`, `ctx`, `fnd`, `evl`, `lst`, `def`, `cnt`, `emf`, `agr`, `dis`, `alt`, `rpt`, `off`, `inc`, `fog`, `apx`, `thx`, `grt`, `cls`
- **Lossless records**:
  - `#fact` — facts that must be preserved
  - `#ref` — opaque pointers (ref:namespace:type:id)
  - `#evid` — claims with source attribution and confidence
  - `#rule` — on-the-wire constraints

#### Intent Parameters
- Style (`s`): formal, casual, trocken, poetisch, erhaben
- Length (`l`): 0-3 (ultra-short to longer)
- Mood (`m`): positive, negative, urgent, neutral
- Audience (`a`): internal, client, public
- Uncertainty (`u`): low, medium, high
- Format (`fmt`): paragraphs, bullets, numbered

#### Validation Rules
- **V1**: No-New-Facts (anti-hallucination)
- **V2**: Evidence completeness
- **V3**: Ref format validation
- **V4**: Thread integrity (optional strict)
- **V5**: Canonicalization safety (hash mode)
- **V6**: RID uniqueness
- **V7**: Circular dependency detection

#### Canonicalization
- Header canonical order (§9.1)
- Intent arg normalization (§9.3)
- Stable hashing for content-addressable storage
- Deterministic diffs

#### Documentation
- Complete specification (13 sections)
- File extensions: `.pairl`, `.prl`
- MIME type: `application/vnd.pairl+utf8`
- Rendering guidelines for human endpoints

### Design Decisions
- **No `lang` parameter**: Language is a rendering concern, not protocol concern (§4.1.1)
- **Pointer-first state**: Reference large content instead of copying
- **Transport-agnostic**: Works in HTTP, message queues, files, WebSocket
- **Human endpoints only**: Natural language rendering happens at final step

---

## [Unreleased]

### Under Consideration
- `#meta` record type for structured metadata
- `@priority` header for message prioritization
- Streaming support for long-running tasks
- Multi-currency budget aggregation
- Time-based quota enforcement
- Dynamic recency window sizing for tool-use compression

---

## Version History Summary

- **v1.5.2** (2026-06-23) — Conversation-history records (#req/#rpt) + #s payload preservation in all impls
- **v1.5.1** (2026-06-23) — Package README polish for published implementations
- **v1.5.0** (2026-06-22) — Columnar record blocks (#type[col,…] + positional rows, V12)
- **v1.4.0** (2026-06-22) — Session-local short references (@id/@p/@sid, derivable-field elision)
- **v1.3.0** (2026-06-06) — In-body turn attribution (#u1/#a2/#s3 markers, V11)
- **v1.2.1** (2026-02-27) — Fix #s state token placement and extraction scope (action loop prevention)
- **v1.2.0** (2026-02-25) — Tool-use compression (call, ret, think, edit) + state tokens (#s)
- **v1.1.0** (2026-02-01) — Economic features (budget, cost, quota)
- **v1.0.0** (2026-01-31) — Initial stable release

---

## Migration Guide

### From v1.0 to v1.1

**For Message Producers (Agents)**:
1. Optionally add `@budget` header if cost control needed
2. Optionally add `#cost` records to report actual spending
3. Optionally add `#quota` records to track resource usage
4. Use `bid` intent before expensive operations
5. Use `ref` intent to decline when budget exceeded

**For Message Consumers (Parsers)**:
1. Update canonicalization order to include `@budget` and `@limit`
2. Handle `#cost` and `#quota` records (or safely ignore them)
3. Implement V8 validation rule if strict budget enforcement needed
4. No breaking changes — all v1.0 messages remain valid

**Example v1.0 message** (still valid in v1.1):
```
@v 1
@mid ref:msg:01JH...
@ts 2026-01-31T16:20:01Z

req{t=task,s=f,l=2} @rid=a1
#fact id=123 @rid=f1
```

**Example v1.1 message** (with economic features):
```
@v 1
@mid ref:msg:01JH...
@ts 2026-01-31T16:20:01Z
@budget 0.10USD

req{t=task,s=f,l=2} @rid=a1
#fact id=123 @rid=f1
#cost val=0.02 cur=USD @rid=c1
#quota type=tokens used=5000 total=100000 @rid=q1
```

### From v1.1 to v1.2

**For Message Producers (Encoders)**:
1. Use `#call` records to capture tool invocations with key parameters
2. Use `#ret` records to summarize tool results (link via `call=<rid>`)
3. Use `#think` records to preserve reasoning summaries
4. Use `#edit` records to aggregate sequential file edits
5. Extract `#s` state tokens from assistant messages, preserve only the latest
6. Apply recency window strategy: keep last W pairs as original messages

**For Message Consumers (Parsers)**:
1. Handle `#call`, `#ret`, `#think`, `#edit`, `#s` records (or safely ignore them)
2. Implement V9/V10 validation rules if strict checking needed
3. Note renumbered sections (§7+ shifted by 1)
4. No breaking changes — all v1.0/v1.1 messages remain valid

---

For detailed specification, see [SPEC.md](SPEC.md).
