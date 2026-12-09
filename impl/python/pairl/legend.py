"""PAIRL v1.6 §12a Per-Body Legend builder & V13/V14 conformance validator."""

from __future__ import annotations

import re
from dataclasses import dataclass, field
from typing import Iterable, Mapping

from .validate import Result

INTENT_REGISTRY: dict[str, str] = {
    "req": "request/task", "qst": "question", "ack": "acknowledge", "pln": "plan/roadmap",
    "nxt": "next action", "sum": "summary", "upd": "status update", "fin": "completed/done",
    "hld": "hold/pause", "blk": "blocked/waiting",
    "ctx": "context/framing", "fnd": "findings/results", "evl": "evaluation/assessment",
    "cmp": "comparison", "lst": "list", "def": "definition/clarify",
    "jbl": "jubilation", "wrn": "warning/risk", "cal": "calm/defuse", "cnt": "contrast/however",
    "emf": "emphasis", "agr": "agreement", "dis": "disagreement", "alt": "alternative",
    "rpt": "unconfirmed report", "off": "official statement", "inc": "incident/event", "fog": "unclear",
    "apx": "apologize", "thx": "thank", "grt": "greet", "cls": "close/goodbye",
    "bid": "propose costs", "ref": "refusal/decline",
}

PARAM_KEY_NAME: dict[str, str] = {
    "s": "style", "l": "length", "m": "mood", "a": "audience", "u": "uncertainty", "fmt": "format",
}

PARAM_VALUE_MEANING: dict[str, dict[str, str]] = {
    "s": {"f": "formal", "c": "casual", "t": "terse", "p": "poetic", "e": "elevated"},
    "l": {"0": "ultra-short", "1": "short", "2": "normal", "3": "longer"},
    "m": {"+": "positive", "-": "negative", "!": "urgent", "0": "neutral"},
    "a": {"i": "internal", "c": "client", "p": "public"},
    "u": {"lo": "low", "md": "medium", "hi": "high"},
    "fmt": {"par": "paragraphs", "bul": "bullets", "num": "numbered"},
}

_PARAM_KEY_ORDER = ("s", "l", "m", "a", "u", "fmt")

PER_BODY_LEGEND_HEADER = (
    "[PAIRL v1.6] Compressed conversation history. Turn markers (#u1/#a2/#s3 or #msg id r=<speaker>) name the speaker. "
    "#fact/#ref/#evid values are EXACT — don't paraphrase or invent. atom{params} = tone/structure only. "
    "Codes used here:"
)

HISTORY_ITEM = "req/rpt"
HISTORY_ITEM_DEF = (
    'req/rpt=#req(user)/#rpt(assistant) carry QUOTED source-turn text ("[...]"=omitted text; mode=cond=encoder summary)'
)

_INTENT_LINE = re.compile(r"^([a-z][a-z0-9.]{1,})\{([^}]*)\}")


@dataclass
class DetectedConstructs:
    atoms: set[str] = field(default_factory=set)
    params: dict[str, set[str]] = field(default_factory=dict)
    unknown_atom: bool = False
    order: list[str] = field(default_factory=list)


def select_constructs(pairl_raw: str) -> DetectedConstructs:
    """Scan a PAIRL body for constructs requiring legend entries (§12a.1)."""
    atoms: set[str] = set()
    params: dict[str, set[str]] = {}
    order: list[str] = []
    unknown_atom = False
    in_verbatim = False

    for raw in pairl_raw.split("\n"):
        line = raw.strip()
        if line == ">>>":
            in_verbatim = True
            continue
        if line == "<<<":
            in_verbatim = False
            continue
        if in_verbatim:
            continue

        if line.startswith("#req ") or line.startswith("#rpt "):
            if HISTORY_ITEM not in atoms:
                order.append(HISTORY_ITEM)
            atoms.add(HISTORY_ITEM)
            continue
        if not line or line.startswith("#"):
            continue
        m = _INTENT_LINE.match(line)
        if not m:
            continue
        atom = m.group(1)
        if atom not in atoms:
            order.append(atom)
        atoms.add(atom)
        if atom not in INTENT_REGISTRY:
            unknown_atom = True
        for part in m.group(2).split(","):
            if "=" not in part:
                continue
            key, val = (p.strip() for p in part.split("=", 1))
            if key in PARAM_KEY_NAME and val in PARAM_VALUE_MEANING.get(key, {}):
                vals = params.setdefault(key, set())
                if val not in vals:
                    order.append(f"{key}={val}")
                vals.add(val)

    return DetectedConstructs(atoms=atoms, params=params, unknown_atom=unknown_atom, order=order)


def render_legend_items(order: Iterable[str]) -> str:
    defs: list[str] = []
    for item in order:
        if "=" in item:
            key, val = item.split("=", 1)
            meaning = PARAM_VALUE_MEANING.get(key, {}).get(val)
            if meaning and key in PARAM_KEY_NAME:
                defs.append(f"{key}={PARAM_KEY_NAME[key]}({val}={meaning})")
        elif item == HISTORY_ITEM:
            defs.append(HISTORY_ITEM_DEF)
        elif item in INTENT_REGISTRY:
            defs.append(f"{item}={INTENT_REGISTRY[item]}")
    return ", ".join(defs)


def legend_from_items(order: Iterable[str]) -> str:
    rendered = render_legend_items(order)
    return f"{PER_BODY_LEGEND_HEADER}\n{rendered}" if rendered else PER_BODY_LEGEND_HEADER


def build_opaque_legend(
    atoms: set[str],
    params: Mapping[str, set[str]],
    order: Iterable[str] | None = None,
) -> str:
    if order is None:
        seq: list[str] = []
        for k in _PARAM_KEY_ORDER:
            for v in sorted(params.get(k, ())):
                seq.append(f"{k}={v}")
        seq.extend(sorted(atoms))
    else:
        seq = list(order)
    return legend_from_items(seq)


def build_legend_addendum(baseline_items: Iterable[str], body: str) -> str:
    base = set(baseline_items)
    detected = select_constructs(body)
    added = [item for item in detected.order if item not in base]
    return render_legend_items(added)


def validate_legend(body: str, legend: str, *, strict: bool = False) -> Result:
    """Validate a per-body legend against V13 (completeness) and V14 (fidelity rules)."""
    res = Result()

    def emit(msg: str) -> None:
        (res.errors if strict else res.warnings).append(msg)

    detected = select_constructs(body)
    if detected.unknown_atom:
        emit("V13: body contains unknown intent atom not explainable by per-body legend (must fall back to full spec)")
    for item in detected.order:
        expected_def = render_legend_items([item])
        if expected_def and expected_def not in legend:
            emit(f"V13: legend missing explanation for construct '{item}'")

    has_exact = bool(re.search(r"\bEXACT\b", legend, re.IGNORECASE))
    has_prohibition = bool(
        re.search(r"(don't|do\s+not|never)\s+(paraphrase|invent)", legend, re.IGNORECASE)
        or re.search(r"(not\s+paraphrase|or\s+invent)", legend, re.IGNORECASE)
    )
    if not has_exact or not has_prohibition:
        emit("V14: per-body legend must carry prohibitive fidelity rules (§12a.2(7))")

    return res
