"""Offline verifier for content-free PAIRL audit proofs (`pairl.audit.v1`)."""

from __future__ import annotations

import hashlib
import re
from dataclasses import dataclass, field
from typing import Any, Mapping

from .extract_verify import flatten_turn_text, reconstruct_from_cut_map

_MARKER_RE = re.compile(r"^#[uas](\d+)$|^#msg\s+m(\d+)\s")
_REC_RE = re.compile(r'^#(req|rpt)\s+content="((?:[^"\\]|\\.)*)"\s*(.*)$')
_MODE_COND_RE = re.compile(r"\bmode=cond\b")


def sha256_hex(text: str) -> str:
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


def _unquote(raw: str) -> str:
    return raw.replace('\\"', '"').replace("\\\\", "\\")


def _extract_quoted_turns(body: str) -> dict[int, str]:
    out: dict[int, str] = {}
    turn_index = 0
    for raw in body.split("\n"):
        line = raw.strip()
        mm = _MARKER_RE.match(line)
        if mm:
            turn_index = int(mm.group(1) or mm.group(2))
            continue
        rm = _REC_RE.match(line)
        if not rm or _MODE_COND_RE.search(rm.group(3) or ""):
            continue
        if turn_index > 0:
            out[turn_index] = _unquote(rm.group(2))
    return out


@dataclass
class AuditVerifyResult:
    valid: bool
    checks: dict[str, bool] = field(default_factory=dict)
    reconstructed_turns: dict[int, str] | None = None
    errors: list[str] = field(default_factory=list)


def verify_audit_proof(
    proof: Mapping[str, Any],
    *,
    input_body: str | None = None,
    wire_body: str | None = None,
    turn_sources: Mapping[int, str] | None = None,
    verified_pairl_body: str | None = None,
) -> AuditVerifyResult:
    errors: list[str] = []
    schema_ok = (
        proof.get("schema") == "pairl.audit.v1"
        and isinstance(proof.get("request_id"), str)
        and len(proof["request_id"]) > 0
    )
    if not schema_ok:
        errors.append(f"invalid audit proof schema or missing request_id (got schema={proof.get('schema')!r})")

    checks: dict[str, bool] = {"schema": schema_ok}

    if input_body is not None and proof.get("input_body_sha256"):
        actual = sha256_hex(input_body)
        ok = actual == str(proof["input_body_sha256"]).lower()
        checks["input_hash"] = ok
        if not ok:
            errors.append(f"input_body_sha256 mismatch (expected {proof['input_body_sha256']}, got {actual})")

    if wire_body is not None and proof.get("wire_body_sha256"):
        actual = sha256_hex(wire_body)
        ok = actual == str(proof["wire_body_sha256"]).lower()
        checks["wire_hash"] = ok
        if not ok:
            errors.append(f"wire_body_sha256 mismatch (expected {proof['wire_body_sha256']}, got {actual})")

    reconstructed: dict[int, str] | None = None
    cut_map_raw = proof.get("cut_map")
    if turn_sources is not None and isinstance(cut_map_raw, Mapping):
        norm_cut_map: dict[int, list[tuple[int, int]]] = {}
        bounds_ok = True
        for k, spans in cut_map_raw.items():
            turn = int(k)
            raw_src = turn_sources.get(turn)
            if raw_src is None:
                bounds_ok = False
                errors.append(f"cut_map references missing source turn {turn}")
                continue
            flat_src = flatten_turn_text(raw_src)
            prev_end = -1
            turn_spans: list[tuple[int, int]] = []
            for s, e in spans:
                start, end = int(s), int(e)
                if start < 0 or end < start or end > len(flat_src) or start < prev_end:
                    bounds_ok = False
                    errors.append(
                        f"cut_map invalid or overlapping span [{start}, {end}] for turn {turn} (len={len(flat_src)})"
                    )
                prev_end = end
                turn_spans.append((start, end))
            norm_cut_map[turn] = turn_spans
        checks["cut_map_bounds"] = bounds_ok
        if bounds_ok:
            reconstructed = reconstruct_from_cut_map(turn_sources, norm_cut_map)
            if verified_pairl_body is not None:
                quoted = _extract_quoted_turns(verified_pairl_body)
                matches = True
                for turn, text in reconstructed.items():
                    if quoted.get(turn) != text:
                        matches = False
                        errors.append(f"cut_map reconstruction mismatch on turn {turn}")
                checks["cut_map_matches_body"] = matches

    return AuditVerifyResult(
        valid=len(errors) == 0,
        checks=checks,
        reconstructed_turns=reconstructed,
        errors=errors,
    )
