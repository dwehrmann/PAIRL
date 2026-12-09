"""K1 Context Register — State-Aware Extractive Memory (@src / @sup / V16).

Experimental draft implementation (docs/K1-CONTEXT-REGISTER.md).
"""

from __future__ import annotations

from dataclasses import dataclass, field

from .canonical import serialize_record
from .core import Message, Record, parse, parse_body
from .extract_verify import flatten_turn_text
from .validate import Result

_VALID_SRC_KINDS = {"req", "rpt", "evid", "ref"}


@dataclass
class ContextRegisterView:
    active: list[Record] = field(default_factory=list)
    superseded: list[Record] = field(default_factory=list)
    superseded_by: dict[str, str] = field(default_factory=dict)
    current_state_view: str = ""


def _to_message(inp: Message | str) -> Message:
    if isinstance(inp, Message):
        return inp
    return parse(inp) if inp.lstrip().startswith("@") else parse_body(inp)


def materialize_context_register(inp: Message | str) -> ContextRegisterView:
    """Materialize the active state register and volatile tail Current-State View."""
    msg = _to_message(inp)
    facts = [r for r in msg.records if r.kind == "fact"]
    superseded_by: dict[str, str] = {}
    for f in facts:
        if f.sup:
            superseded_by[f.sup.lower()] = f.rid or "(anonymous)"

    active: list[Record] = []
    superseded: list[Record] = []
    for f in facts:
        if f.rid and f.rid.lower() in superseded_by:
            superseded.append(f)
        else:
            active.append(f)

    view = (
        "\n".join(["[PAIRL Current State]", *(serialize_record(r) for r in active)])
        if active
        else ""
    )
    return ContextRegisterView(
        active=active,
        superseded=superseded,
        superseded_by=superseded_by,
        current_state_view=view,
    )


def verify_context_register(inp: Message | str, *, strict: bool = True) -> Result:
    """Validate K1 Context Register provenance (@src=), lineage (@sup=), and byte-grounding (V16)."""
    msg = _to_message(inp)
    res = Result()
    by_rid: dict[str, tuple[Record, int]] = {}
    for idx, rec in enumerate(msg.records):
        if rec.rid:
            by_rid[rec.rid.lower()] = (rec, idx)

    sup_of: dict[str, str] = {}

    for idx, rec in enumerate(msg.records):
        if rec.src:
            target = by_rid.get(rec.src.lower())
            if target is None:
                res.errors.append(f"V16: @src={rec.src} references undeclared @rid: {rec.raw}")
            else:
                trec, _ = target
                if trec.kind not in _VALID_SRC_KINDS:
                    res.errors.append(
                        f"V16: @src={rec.src} must point to #req/#rpt/#evid/#ref (got #{trec.kind}): {rec.raw}"
                    )
                elif trec.kind in ("req", "rpt", "evid"):
                    src_text = trec.kv.get("claim" if trec.kind == "evid" else "content", "")
                    src_norm = flatten_turn_text(src_text).lower()
                    for k, v in rec.kv.items():
                        val_norm = flatten_turn_text(v).lower()
                        if val_norm and val_norm not in src_norm:
                            msg_txt = f"V16: #{rec.kind} {k}={v!r} not verbatim in @src={rec.src}: {rec.raw}"
                            (res.errors if strict else res.warnings).append(msg_txt)

        if rec.sup:
            sup_low = rec.sup.lower()
            if rec.rid and rec.rid.lower() == sup_low:
                res.errors.append(f"V16: self-supersession @sup={rec.sup}: {rec.raw}")
            else:
                target = by_rid.get(sup_low)
                if target is None:
                    res.errors.append(f"V16: @sup={rec.sup} references undeclared @rid: {rec.raw}")
                else:
                    trec, tidx = target
                    if trec.kind != "fact":
                        res.errors.append(
                            f"V16: @sup={rec.sup} must reference a #fact record (got #{trec.kind}): {rec.raw}"
                        )
                    elif tidx >= idx:
                        res.errors.append(
                            f"V16: @sup={rec.sup} must reference an earlier #fact record: {rec.raw}"
                        )
                    elif rec.rid:
                        sup_of[rec.rid.lower()] = sup_low

    state: dict[str, int] = {}
    for start in sup_of:
        if state.get(start) == 2:
            continue
        path: list[str] = []
        cur: str | None = start
        while cur is not None and cur in sup_of:
            st = state.get(cur, 0)
            if st == 1:
                res.errors.append(f"V16: cycle in @sup supersession chain involving {cur}")
                break
            if st == 2:
                break
            state[cur] = 1
            path.append(cur)
            cur = sup_of[cur]
        for node in path:
            state[node] = 2

    return res
