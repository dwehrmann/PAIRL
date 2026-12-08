# PAIRL Reference Implementations

Reference implementations of the [PAIRL v1.6](../SPEC.md) protocol in three
languages. All parse the same grammar (headers, intents, lossless/economic/tool
records, v1.3 turn markers, v1.4 short references, v1.5 columnar blocks) and
enforce the same validation rules (V1–V12). They agree on all files in
[`../examples`](../examples).

v1.6 adds no grammar (extractive/condensate carriage lives inside quoted
strings and ordinary kvpairs), so the v1.5.2 parsers handle v1.6 bodies
unchanged; the new rules V13–V15 are delivery-/encoder-side and out of parser
scope.

| Dir | Language | Scope | Tests |
|-----|----------|-------|-------|
| [`python/`](python) | Python ≥3.10 (stdlib) | parser · validator (V1–V12) · canonicalize+SHA-256 · NL renderer · CLI | `python -m unittest` (48) |
| [`typescript/`](typescript) | TypeScript / Node ≥18 (ESM) | parse · serialize · validate (V1–V12) · canonicalize+SHA-256 · render · encode/decode | `vitest` (48) |
| [`rust/`](rust) | Rust 2021 (stdlib only) | parser · validator (V1–V12) · canonicalize+SHA-256 · CLI | `cargo test` (18) |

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
