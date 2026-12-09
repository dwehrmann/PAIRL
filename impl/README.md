# PAIRL Reference Implementations

Reference implementations of the [PAIRL v1.6](../SPEC.md) protocol in three
languages. All parse the same grammar (headers, intents, lossless/economic/tool
records, v1.3 turn markers, v1.4 short references, v1.5 columnar blocks) and
enforce the same validation rules (V1–V12). They agree on all files in
[`../examples`](../examples).

v1.6 adds no grammar (extractive/condensate carriage lives inside quoted
strings and ordinary kvpairs), so the core parsers handle v1.6 bodies
unchanged. All three SDKs also ship first-class v1.6 delivery, encoder, and
audit helpers: V15 extractive-quote verification (+ content-free `cutMap`),
§12a per-body legend builder & V13/V14 validator, §12b append-only session
maintenance, body-only validation (`validateBody`), and offline `pairl.audit.v1`
proof verification.

| Dir | Language | Scope | Tests |
|-----|----------|-------|-------|
| [`python/`](python) | Python ≥3.10 (stdlib) | parser · validator (V1–V16) · canonicalize+SHA-256 · V15/§12a/§12b/K1/audit · renderer · CLI (`verify-audit`, `state`) | `python -m unittest` (54) |
| [`typescript/`](typescript) | TypeScript / Node ≥18 (ESM) | parse · serialize · validate (V1–V16) · canonicalize+SHA-256 · V15/§12a/§12b/K1/audit · render · CLI (`verify-audit`, `state`) | `vitest` (58) |
| [`rust/`](rust) | Rust 2021 (stdlib only) | parser · validator (V1–V16) · canonicalize+SHA-256 · V15/§12a/§12b/K1/audit · CLI | `cargo test` (22) |

Each test count includes the shared [`conformance/`](conformance) corpus that all
three run (27 vectors), so the implementations are verified to agree on validity,
error reporting, and canonical SHA-256 hashes across Python, TypeScript, and Rust.

## Shared guarantees

- **Columnar invariance (§9.4a) & canonicalization (§9.1, §9.3):** all three
  canonicalizers (Python, TypeScript, Rust) enforce §9.1 header order (`@root`
  before `@p`), §9.3 intent parameter sorting, and expand `#type[col,…]` columnar
  blocks before hashing, so a message produces the **same SHA-256** everywhere.
- **Validation parity:** the same rule set (V1–V12) across implementations;
  columnar integrity (V12) and the `#fact`/`#ref` columnar prohibition are
  enforced everywhere.

## Quick check

```bash
# Python
cd python && python -m unittest discover -s tests

# TypeScript
cd typescript && npm install && npm test

# Rust
cd rust && cargo test
```
