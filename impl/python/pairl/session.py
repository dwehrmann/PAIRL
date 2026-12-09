"""PAIRL v1.6 §12b Session Maintenance Profile (append-only bodies)."""

from __future__ import annotations

import re
from dataclasses import dataclass, field

from .legend import legend_from_items, render_legend_items, select_constructs

_RID_RE = re.compile(r"@rid=([A-Za-z0-9_-]{1,16})")


@dataclass(frozen=True)
class SessionState:
    chunks: tuple[str, ...] = ()
    baseline_legend_items: tuple[str, ...] = ()
    used_rids: frozenset[str] = field(default_factory=frozenset)


@dataclass
class SessionAppendResult:
    ok: bool
    state: SessionState
    body: str
    legend: str
    legend_addendum: str
    errors: list[str] = field(default_factory=list)


def _collect_rids(chunk: str) -> list[str]:
    out: list[str] = []
    in_verbatim = False
    for raw in chunk.split("\n"):
        line = raw.strip()
        if line == ">>>":
            in_verbatim = True
            continue
        if line == "<<<":
            in_verbatim = False
            continue
        if in_verbatim:
            continue
        for m in _RID_RE.finditer(line):
            out.append(m.group(1).lower())
    return out


def create_session_state() -> SessionState:
    return SessionState()


def append_session_chunk(state: SessionState, delta_body: str) -> SessionAppendResult:
    trimmed = delta_body.strip()
    if not trimmed:
        full = "\n".join(state.chunks)
        return SessionAppendResult(
            ok=False,
            state=state,
            body=full,
            legend=legend_from_items(state.baseline_legend_items),
            legend_addendum="",
            errors=["§12b: cannot append empty chunk"],
        )

    errors: list[str] = []
    next_rids = set(state.used_rids)
    for rid in _collect_rids(trimmed):
        if rid in next_rids:
            errors.append(f"V6/§12b.4: duplicate @rid '{rid}' across maintained session")
        next_rids.add(rid)
    if errors:
        full = "\n".join(state.chunks)
        return SessionAppendResult(
            ok=False,
            state=state,
            body=full,
            legend=legend_from_items(state.baseline_legend_items),
            legend_addendum="",
            errors=errors,
        )

    chunks = state.chunks + (trimmed,)
    full_body = "\n".join(chunks)
    constructs = select_constructs(full_body)
    baseline = tuple(constructs.order) if not state.chunks else state.baseline_legend_items
    base_set = set(baseline)
    added = [item for item in constructs.order if item not in base_set]
    next_state = SessionState(
        chunks=chunks,
        baseline_legend_items=baseline,
        used_rids=frozenset(next_rids),
    )
    return SessionAppendResult(
        ok=True,
        state=next_state,
        body=full_body,
        legend=legend_from_items(baseline),
        legend_addendum=render_legend_items(added),
        errors=[],
    )


def verify_prefix_stability(previous_body: str, next_body: str) -> bool:
    if not previous_body or next_body == previous_body:
        return True
    return next_body.startswith(previous_body + "\n")
