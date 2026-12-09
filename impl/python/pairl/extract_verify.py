"""PAIRL v1.6 V15 extractive-quote verifier ("LLM selects, code copies") — SPEC §3.1 / V15."""

from __future__ import annotations

import re
from dataclasses import dataclass, field
from typing import Mapping

EXTRACT_REQ_FALLBACK = 500
EXTRACT_RPT_FALLBACK = 800
FULL_COPY_MAX = 240

_ELISION = " [...] "
_MARKER_RE = re.compile(r"^#[uas](\d+)$|^#msg\s+m(\d+)\s")
_REC_RE = re.compile(r'^#(req|rpt)\s+content="((?:[^"\\]|\\.)*)"\s*(.*)$')
_MODE_COND_RE = re.compile(r"\bmode=cond\b")


@dataclass
class ExtractVerifyStats:
    turns: int = 0
    fragments_emitted: int = 0
    fragments_located: int = 0
    fragments_dropped: int = 0
    fallback_turns: int = 0
    full_copy_turns: int = 0
    cut_map: dict[int, list[tuple[int, int]]] = field(default_factory=dict)


def flatten_turn_text(s: str) -> str:
    s = re.sub(r"[\r\n\t]+", " ", s)
    return re.sub(r"\s+", " ", s).strip()


def _quote_value(value: str) -> str:
    return '"' + value.replace("\\", "\\\\").replace('"', '\\"') + '"'


def _unquote_value(raw: str) -> str:
    return raw.replace('\\"', '"').replace("\\\\", "\\")


def _build_lower_map(source: str) -> tuple[str, list[int]]:
    parts: list[str] = []
    orig_offset: list[int] = []
    for i, ch in enumerate(source):
        lc = ch.lower()
        parts.append(lc)
        for _ in lc:
            orig_offset.append(i)
    orig_offset.append(len(source))
    return "".join(parts), orig_offset


def verify_extract_body(
    body: str,
    sources: Mapping[int, str],
    *,
    full_copy_max: int = FULL_COPY_MAX,
    req_fallback: int = EXTRACT_REQ_FALLBACK,
    rpt_fallback: int = EXTRACT_RPT_FALLBACK,
) -> tuple[str, ExtractVerifyStats]:
    """Verify and repair an extractive PAIRL body against 1-based source turns (V15)."""
    stats = ExtractVerifyStats()
    turn_index = 0
    out: list[str] = []

    for line in body.split("\n"):
        stripped = line.strip()
        mm = _MARKER_RE.match(stripped)
        if mm:
            turn_index = int(mm.group(1) or mm.group(2))
            out.append(line)
            continue

        rm = _REC_RE.match(stripped)
        raw_source = sources.get(turn_index) if rm else None
        if not rm or raw_source is None or _MODE_COND_RE.search(rm.group(3) or ""):
            out.append(line)
            continue

        source = flatten_turn_text(raw_source)
        stats.turns += 1
        rtype, raw_content, trailer = rm.group(1), rm.group(2), rm.group(3)
        tail = f" {trailer.strip()}" if trailer and trailer.strip() else ""

        if len(source) <= full_copy_max:
            stats.full_copy_turns += 1
            stats.cut_map[turn_index] = [(0, len(source))]
            out.append(f"#{rtype} content={_quote_value(source)}{tail}")
            continue

        source_lower, orig_offset = _build_lower_map(source)
        fragments = [
            f
            for f in (flatten_turn_text(p) for p in re.split(r"\s*\[\.\.\.\]\s*", _unquote_value(raw_content)))
            if f
        ]
        stats.fragments_emitted += len(fragments)

        located: list[tuple[int, int]] = []
        cursor = 0
        for frag in fragments:
            needle = frag.lower()
            idx = source_lower.find(needle, cursor)
            if idx == -1 and cursor > 0:
                idx = source_lower.find(needle)
            if idx == -1:
                stats.fragments_dropped += 1
                continue
            stats.fragments_located += 1
            end_lower = idx + len(needle)
            located.append((orig_offset[idx], orig_offset[end_lower]))
            cursor = end_lower

        if not located:
            stats.fallback_turns += 1
            budget = req_fallback if rtype == "req" else rpt_fallback
            end = min(budget, len(source))
            stats.cut_map[turn_index] = [(0, end)]
            out.append(f"#{rtype} content={_quote_value(source[:end])}{tail}")
            continue

        located.sort(key=lambda s: s[0])
        merged: list[tuple[int, int]] = []
        for start, end in located:
            if merged and start <= merged[-1][1]:
                merged[-1] = (merged[-1][0], max(merged[-1][1], end))
            else:
                merged.append((start, end))
        stats.cut_map[turn_index] = merged
        content = _ELISION.join(source[s:e] for s, e in merged)
        out.append(f"#{rtype} content={_quote_value(content)}{tail}")

    return "\n".join(out), stats


def reconstruct_from_cut_map(
    sources: Mapping[int, str],
    cut_map: Mapping[int, list[tuple[int, int]]],
) -> dict[int, str]:
    """Reconstruct quoted turns offline from flattened source turns and a cut_map."""
    out: dict[int, str] = {}
    for turn, spans in cut_map.items():
        raw = sources.get(int(turn))
        if raw is None:
            continue
        flat_src = flatten_turn_text(raw)
        out[int(turn)] = _ELISION.join(flat_src[s:e] for s, e in spans)
    return out
