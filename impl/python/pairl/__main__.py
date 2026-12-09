"""CLI: python -m pairl <validate|render|hash|canon|state|verify-audit> [options] <file>"""

from __future__ import annotations

import json
import sys
from typing import Any

from . import (
    canonicalize,
    compute_hash,
    materialize_context_register,
    parse,
    render,
    validate,
    verify_audit_proof,
    verify_context_register,
)


def _usage() -> int:
    print(
        "usage:\n"
        "  python -m pairl <validate|render|hash|canon|state> [--strict] <file.pairl>\n"
        "  python -m pairl verify-audit <proof.json> [--input <file>] [--wire <file>] [--sources <file>] [--body <file>] [--json]"
    )
    return 2


def _parse_turn_sources(raw: Any) -> dict[int, str]:
    if isinstance(raw, list):
        out: dict[int, str] = {}
        turn = 0
        for item in raw:
            if isinstance(item, str) and item.strip():
                turn += 1
                out[turn] = item
            elif isinstance(item, dict):
                content = item.get("content")
                if isinstance(content, str) and content.strip():
                    turn += 1
                    out[turn] = content
        return out
    if isinstance(raw, dict):
        return {int(k): str(v) for k, v in raw.items()}
    raise ValueError("sources JSON must be a {turn: text} object or message list")


def _cmd_verify_audit(args: list[str]) -> int:
    if not args:
        return _usage()
    proof_path: str | None = None
    input_path: str | None = None
    wire_path: str | None = None
    sources_path: str | None = None
    body_path: str | None = None
    as_json = False

    i = 0
    while i < len(args):
        a = args[i]
        if a == "--json":
            as_json = True
            i += 1
        elif a in ("--input", "--wire", "--sources", "--body"):
            if i + 1 >= len(args):
                return _usage()
            val = args[i + 1]
            if a == "--input":
                input_path = val
            elif a == "--wire":
                wire_path = val
            elif a == "--sources":
                sources_path = val
            else:
                body_path = val
            i += 2
        elif not a.startswith("-") and proof_path is None:
            proof_path = a
            i += 1
        else:
            return _usage()

    if proof_path is None:
        return _usage()

    try:
        proof = json.loads(open(proof_path, encoding="utf-8").read())
        input_body = open(input_path, encoding="utf-8").read() if input_path else None
        wire_body = open(wire_path, encoding="utf-8").read() if wire_path else None
        turn_sources = (
            _parse_turn_sources(json.loads(open(sources_path, encoding="utf-8").read()))
            if sources_path
            else None
        )
        verified_body = open(body_path, encoding="utf-8").read() if body_path else None
    except (OSError, ValueError) as e:
        print(f"error: {e}", file=sys.stderr)
        return 2

    res = verify_audit_proof(
        proof,
        input_body=input_body,
        wire_body=wire_body,
        turn_sources=turn_sources,
        verified_pairl_body=verified_body,
    )
    if as_json:
        print(
            json.dumps(
                {
                    "valid": res.valid,
                    "checks": res.checks,
                    "errors": res.errors,
                    **({"reconstructed_turns": res.reconstructed_turns} if res.reconstructed_turns is not None else {}),
                },
                indent=2,
            )
        )
    else:
        for name, ok in res.checks.items():
            print(f"  {'✓' if ok else '✗'} {name}")
        for err in res.errors:
            print(f"  ✗ {err}")
        print(f"{'✓ AUDIT PASSED' if res.valid else '✗ AUDIT FAILED'} — {proof_path}")
    return 0 if res.valid else 1


def main(argv: list[str] | None = None) -> int:
    args = (sys.argv if argv is None else argv)[1:]
    if len(args) < 2:
        return _usage()
    cmd = args[0]
    if cmd == "verify-audit":
        return _cmd_verify_audit(args[1:])

    strict = "--strict" in args
    files = [a for a in args[1:] if not a.startswith("-")]
    if not files:
        return _usage()
    path = files[0]

    try:
        with open(path, encoding="utf-8") as f:
            text = f.read()
    except OSError as e:
        print(f"error: {e}")
        return 2

    if cmd == "state":
        v16 = verify_context_register(text, strict=strict)
        view = materialize_context_register(text)
        if view.current_state_view:
            print(view.current_state_view)
        for e in v16.errors:
            print(f"  ✗ {e}", file=sys.stderr)
        for w in v16.warnings:
            print(f"  ⚠ {w}", file=sys.stderr)
        return 0 if v16.valid else 1

    msg = parse(text)

    if cmd == "validate":
        res = validate(msg, strict=strict)
        for e in res.errors:
            print(f"  ✗ {e}")
        for w in res.warnings:
            print(f"  ⚠ {w}")
        print(f"{'✓ PASSED' if res.valid else '✗ FAILED'} — {path}")
        return 0 if res.valid else 1
    if cmd == "render":
        sys.stdout.write(render(msg))
        return 0
    if cmd == "hash":
        print(f"ref:hash:sha256:{compute_hash(msg)}")
        return 0
    if cmd == "canon":
        sys.stdout.write(canonicalize(msg, for_hash=not strict))
        return 0
    return _usage()


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
