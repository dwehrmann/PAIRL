#!/usr/bin/env python3
"""Thin PAIRL Core Profile adapter for LangGraph, AutoGen, and CrewAI (stdlib + pairl).

Zero framework runtime dependencies: accepts standard dict/object message lists
from LangGraph (`StateGraph` messages), AutoGen (`GroupChat` messages with `name`),
or CrewAI (`TaskOutput` / agent handoff history) and produces:
  - Deterministic named speaker markers (`#msg mK r=<speaker> parent=…`)
  - V15 byte-copied `#req`/`#rpt` records + content-free `cut_map`
  - §12b append-only `SessionState` (frozen baseline legend + post-body addendum)
  - Optional K1 `[PAIRL Current State]` tail block

Run self-test:
  python3 integrations/multi_agent_adapter.py
"""

from __future__ import annotations

import re
import sys
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Callable, Iterable

ROOT = Path(__file__).resolve().parents[1]
if str(ROOT / "impl" / "python") not in sys.path:
    sys.path.insert(0, str(ROOT / "impl" / "python"))

import pairl  # noqa: E402


def normalize_speaker(name: str | None, role: str) -> str:
    if name:
        clean = re.sub(r"[^a-z0-9_]+", "_", name.lower()).strip("_")[:32]
        if clean and clean not in ("u", "a", "s"):
            return clean
    return "u" if role == "user" else "a" if role == "assistant" else "s"


def _quote(val: str) -> str:
    return '"' + val.replace("\\", "\\\\").replace('"', '\\"') + '"'


@dataclass
class HandoffMessage:
    role: str
    content: str
    speaker: str | None = None


def from_langgraph_messages(messages: Iterable[Any]) -> list[HandoffMessage]:
    """Convert LangGraph / LangChain message objects or dicts."""
    out: list[HandoffMessage] = []
    for m in messages:
        if isinstance(m, dict):
            role = str(m.get("role") or m.get("type") or "user")
            content = str(m.get("content") or "")
            speaker = m.get("name") or m.get("speaker")
        else:
            role = str(getattr(m, "type", None) or getattr(m, "role", "user"))
            content = str(getattr(m, "content", ""))
            speaker = getattr(m, "name", None)
        norm_role = "user" if role in ("user", "human") else "assistant" if role in ("assistant", "ai") else "system"
        if content.strip():
            out.append(HandoffMessage(role=norm_role, content=content, speaker=str(speaker) if speaker else None))
    return out


def from_autogen_messages(messages: Iterable[dict[str, Any]]) -> list[HandoffMessage]:
    """Convert AutoGen GroupChat `{role, name, content}` messages."""
    return from_langgraph_messages(messages)


def from_crewai_outputs(tasks: Iterable[dict[str, Any]]) -> list[HandoffMessage]:
    """Convert CrewAI task handoffs `{agent, description, raw}`."""
    out: list[HandoffMessage] = []
    for t in tasks:
        agent = str(t.get("agent") or "worker")
        raw = str(t.get("raw") or t.get("output") or "")
        if raw.strip():
            out.append(HandoffMessage(role="assistant", content=raw, speaker=agent))
    return out


class MultiAgentPairlBridge:
    """Maintains an append-only §12b PAIRL context across multi-agent hops."""

    def __init__(self, selector: Callable[[str], str] | None = None) -> None:
        self._selector = selector or (lambda text: text)
        self._state = pairl.create_session_state()
        self._turn_count = 0
        self._last_marker = "-"
        self._cut_map: dict[int, list[tuple[int, int]]] = {}
        self._sources: dict[int, str] = {}

    def append_turns(self, turns: list[HandoffMessage]) -> dict[str, Any]:
        """Append new multi-agent turns causally, verifying V15 and §12b invariants."""
        raw_lines: list[str] = []
        delta_sources: dict[int, str] = {}
        for msg in turns:
            self._turn_count += 1
            k = self._turn_count
            speaker = normalize_speaker(msg.speaker, msg.role)
            marker_id = f"m{k}"
            raw_lines.append(f"#msg {marker_id} r={speaker} parent={self._last_marker}")
            self._last_marker = marker_id
            rec_kind = "req" if msg.role == "user" else "rpt"
            selected = self._selector(msg.content)
            raw_lines.append(f"#{rec_kind} content={_quote(selected)} @rid=q{k}")
            delta_sources[k] = msg.content
            self._sources[k] = msg.content

        verified_delta, stats = pairl.verify_extract_body("\n".join(raw_lines), delta_sources)
        self._cut_map.update(stats.cut_map)
        appended = pairl.append_session_chunk(self._state, verified_delta)
        if not appended.ok:
            raise ValueError(f"PAIRL §12b append failed: {appended.errors}")
        self._state = appended.state

        return {
            "media_type": "application/vnd.pairl+utf8",
            "legend": appended.legend,
            "body": appended.body,
            "legend_addendum": appended.legend_addendum,
            "cut_map": dict(self._cut_map),
            "v15_stats": stats,
        }


def _self_test() -> int:
    # 1. LangGraph / AutoGen 3-agent handoff
    bridge = MultiAgentPairlBridge()
    r1 = bridge.append_turns(
        from_autogen_messages([
            {"role": "user", "name": "Planner", "content": "Goal: migrate DB to PG 16.4 before 2026-11-30."},
            {"role": "assistant", "name": "Security", "content": "Constraint: Frankfurt only under DSGVO Art. 28."},
        ])
    )
    r2 = bridge.append_turns(
        from_crewai_outputs([
            {"agent": "DBA_Agent", "raw": "Verified pg_stat_statements compatibility; zero-downtime cutover ready."},
        ])
    )
    assert pairl.verify_prefix_stability(r1["body"], r2["body"])
    assert r1["legend"] == r2["legend"]
    assert pairl.validate_body(r2["body"], strict=True).valid
    assert "#msg m1 r=planner parent=-" in r2["body"]
    assert "#msg m2 r=security parent=m1" in r2["body"]
    assert "#msg m3 r=dba_agent parent=m2" in r2["body"]
    print("✓ MultiAgentPairlBridge (LangGraph / AutoGen / CrewAI) self-test PASSED.")
    return 0


if __name__ == "__main__":
    raise SystemExit(_self_test())
