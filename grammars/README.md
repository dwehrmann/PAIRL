# Official PAIRL Grammars (EBNF & GBNF)

Formal machine-readable grammars for [PAIRL v1.6](../SPEC.md), the
[PAIRL Core Profile](../CORE-PROFILE.md), and the draft
[K1 Context Register](../docs/K1-CONTEXT-REGISTER.md) (`@src`/`@sup`).

| File | Format | Use Case |
|---|---|---|
| [`pairl.ebnf`](pairl.ebnf) | ISO/IEC 14977 EBNF | Specification reference, parser generators, formal tooling |
| [`pairl.gbnf`](pairl.gbnf) | GBNF (`llama.cpp` / vLLM / Outlines) | Constrained decoding of PAIRL Core Profile bodies (0% syntax errors) |

## Constrained Decoding with `llama.cpp`

```bash
llama-cli \
  -m model.gguf \
  --grammar-file grammars/pairl.gbnf \
  -p "Encode the conversation history into PAIRL v1.6 Core records:"
```

## Constrained Decoding with vLLM / OpenAI-compatible Servers

Pass the contents of `grammars/pairl.gbnf` via `guided_grammar` / `structured_outputs.grammar`, then run V15 `verifyExtractBody` (and optionally V16 `verifyContextRegister`) on the generated body before delivery.
