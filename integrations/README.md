# PAIRL Ecosystem Integrations

Copy-ready, zero-bloat reference adapters and wire payloads showing how to plug
[PAIRL Core Profile](../CORE-PROFILE.md) into multi-agent frameworks and
agent-interoperability standards using the standard media type:

```
application/vnd.pairl+utf8
```

| Artifact | Target Ecosystem | What It Shows |
|---|---|---|
| [`multi_agent_adapter.py`](multi_agent_adapter.py) | **LangGraph · AutoGen · CrewAI** | Thin `MultiAgentPairlBridge` mapping named agent turns to `#msg mK r=<speaker>`, V15 verification, §12b append-only session state, and K1 Current-State tail |
| [`mcp-pairl-example.json`](mcp-pairl-example.json) | **Model Context Protocol (MCP)** | MCP `resources/read` & tool-result payload carrying `application/vnd.pairl+utf8` + frozen §12a legend + `pairl.audit.v1` hashes |
| [`a2a-pairl-example.json`](a2a-pairl-example.json) | **Agent-to-Agent (A2A)** | A2A `Task` / `Artifact` payload carrying a K1-grounded PAIRL artifact verifiable offline by the receiving agent (V15 + V16) |

## Quick Self-Test

```bash
python3 integrations/multi_agent_adapter.py
```
