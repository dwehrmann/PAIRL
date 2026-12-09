#!/usr/bin/env python3
"""PAIRL 5-Minute Offline Reproducibility & Verification Demo ($0, stdlib only).

Runs locally in <1 second with zero API keys and zero external packages.
Demonstrates on a realistic multi-party conversation with mid-thread revisions:
  1. Net token reduction (incl. §12a per-body legend overhead)
  2. V15 extractive quotation guarantee ("LLM selects, code copies") + cut_map
  3. §12a grow-only per-body legend & V13/V14 conformance validation
  4. §12b append-only session maintenance (100% prefix byte-stability)
  5. K1 Context Register (@src/@sup) + V16 grounding + volatile-tail state view
  6. Content-free `pairl.audit.v1` offline proof verification

Run:
  python3 scripts/repro_5min.py
"""

from __future__ import annotations

import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "impl" / "python"))

import pairl  # noqa: E402

# Realistic 6-turn, 3-speaker enterprise escalation with two revisions across turns.
TRANSCRIPT = [
    {
        "turn": 1,
        "role": "user",
        "speaker": "alice",
        "content": (
            "Hi everyone, thanks for jumping on the call so quickly on a Monday morning! "
            "We need to lock down the Q4 cloud migration plan for account ACME-EU (contract PO-88412). "
            "Right now our initial budget cap is 120,000 EUR and our target cutover date is 2026-11-15. "
            "Please double-check whether any database extensions or regional residency clauses could block us "
            "before we send the formal sign-off packet to procurement later this week."
        ),
    },
    {
        "turn": 2,
        "role": "assistant",
        "speaker": "bob",
        "content": (
            "Good morning Alice, happy to help and great to have everyone aligned early. "
            "I reviewed the production cluster inventory with the infrastructure engineers yesterday evening. "
            "PostgreSQL must upgrade from PG 12 to PG 16.4, and we confirmed that pg_stat_statements is required. "
            "Also, our SRE team flagged that Redis 7.2 lowered default maxclients from 10000 to 4096, which caused "
            "a brief 800ms P99 latency spike in staging until we raised the connection pool cap. "
            "Let me know if you want a full slide deck or just the key engineering constraints."
        ),
    },
    {
        "turn": 3,
        "role": "user",
        "speaker": "carol",
        "content": (
            "Thanks Bob, that engineering context is super helpful for compliance review! "
            "From Legal & Privacy: EU customer data must remain exclusively in Frankfurt under DSGVO Art. 28, "
            "so no cross-region replication to US buckets is permitted under any circumstance. "
            "Because Frankfurt dedicated nodes cost slightly more, Finance approved revising the budget cap "
            "to 145,000 EUR and shifting the cutover deadline to 2026-11-30. Owner for the compliance sign-off is Carol Weber."
        ),
    },
    {
        "turn": 4,
        "role": "assistant",
        "speaker": "bob",
        "content": (
            "Understood, sounds good! We will provision the PG 16.4 cluster in eu-central-1 (Frankfurt) only "
            "and keep all backups encrypted with customer-managed KMS keys inside Germany. "
            "We also updated the runbook so the blue/green switchover runs at 02:00 UTC with zero planned downtime."
        ),
    },
    {
        "turn": 5,
        "role": "user",
        "speaker": "alice",
        "content": (
            "Quick final update from the CFO meeting that just wrapped up: "
            "CFO approved a final contingency buffer bringing the approved budget cap to 150,000 EUR "
            "for contract PO-88412, keeping the 2026-11-30 cutover date unchanged. "
            "Thanks everyone for the fast turnaround — really appreciate the teamwork!"
        ),
    },
]

# Simulated encoder output for 3 incremental chunks (note turn 1 intentionally contains
# casing drift AND an invented hallucination fragment to demonstrate V15 defense!).
RAW_CHUNKS = [
    "\n".join([
        "#msg m1 r=alice parent=-",
        '#req content="q4 cloud migration plan for account acme-eu (contract po-88412) [...] initial budget cap is 120,000 eur and our target cutover date is 2026-11-15 [...] HALLUCINATED 50% DISCOUNT PROMISED" @rid=q1',
        '#fact contract=PO-88412 @rid=f1 @src=q1',
        '#fact budget="120,000 EUR" @rid=f2 @src=q1',
        '#fact cutover_date=2026-11-15 @rid=f3 @src=q1',
        "#msg m2 r=bob parent=m1",
        '#rpt content="PostgreSQL must upgrade from PG 12 to PG 16.4, and we confirmed that pg_stat_statements is required. [...] Redis 7.2 lowered default maxclients from 10000 to 4096" @rid=q2',
        '#fact db_target="PG 16.4" @rid=f4 @src=q2',
    ]),
    "\n".join([
        "#msg m3 r=carol parent=m2",
        '#req content="EU customer data must remain exclusively in Frankfurt under DSGVO Art. 28 [...] Finance approved revising the budget cap to 145,000 EUR and shifting the cutover deadline to 2026-11-30. Owner for the compliance sign-off is Carol Weber." @rid=q3',
        '#fact residency="Frankfurt under DSGVO Art. 28" @rid=f5 @src=q3',
        '#fact budget="145,000 EUR" @rid=f6 @src=q3 @sup=f2',
        '#fact cutover_date=2026-11-30 @rid=f7 @src=q3 @sup=f3',
        '#fact compliance_owner="Carol Weber" @rid=f8 @src=q3',
        "#msg m4 r=bob parent=m3",
        '#rpt content="provision the PG 16.4 cluster in eu-central-1 (Frankfurt) only [...] blue/green switchover runs at 02:00 UTC with zero planned downtime." @rid=q4',
    ]),
    "\n".join([
        "#msg m5 r=alice parent=m4",
        'upd{t=budget_signoff,s=f,l=1} @rid=a5',
        '#req content="approved budget cap to 150,000 EUR for contract PO-88412, keeping the 2026-11-30 cutover date unchanged." @rid=q5',
        '#fact budget="150,000 EUR" @rid=f9 @src=q5 @sup=f6',
    ]),
]


def est_tokens(text: str) -> int:
    return max(1, round(len(text) / 4))


def main() -> int:
    sources = {t["turn"]: t["content"] for t in TRANSCRIPT}
    raw_transcript_text = "\n\n".join(
        f"[{t['speaker']}] ({t['role']}): {t['content']}" for t in TRANSCRIPT
    )

    print("=== PAIRL 5-Minute Offline Repro ($0, stdlib only) ===\n")

    # Step 1–4: Incremental §12b session maintenance + V15 verification per chunk
    session = pairl.create_session_state()
    prev_body = ""
    frozen_legend = ""
    combined_cut_map: dict[int, list[tuple[int, int]]] = {}
    total_dropped = 0
    total_located = 0

    for idx, raw_chunk in enumerate(RAW_CHUNKS, start=1):
        verified_chunk, stats = pairl.verify_extract_body(raw_chunk, sources)
        total_dropped += stats.fragments_dropped
        total_located += stats.fragments_located
        combined_cut_map.update(stats.cut_map)

        res = pairl.append_session_chunk(session, verified_chunk)
        assert res.ok, f"Chunk {idx} append failed: {res.errors}"
        assert pairl.verify_prefix_stability(prev_body, res.body), "§12b prefix violated!"
        if idx == 1:
            frozen_legend = res.legend
        else:
            assert res.legend == frozen_legend, "§12a.4 frozen baseline legend changed!"
        prev_body = res.body
        session = res.state
        addendum_note = f" | addendum: {res.legend_addendum}" if res.legend_addendum else ""
        print(
            f"[Chunk {idx}] §12b prefix byte-stable=OK | V15 located={stats.fragments_located} "
            f"dropped={stats.fragments_dropped}{addendum_note}"
        )

    full_body = prev_body
    assert "HALLUCINATED" not in full_body, "V15 failed to strip hallucinated fragment!"
    assert "ACME-EU (contract PO-88412)" in full_body, "V15 failed to restore exact source casing!"

    # Validate body (V1–V12) & Legend (V13/V14)
    body_res = pairl.validate_body(full_body, strict=True)
    assert body_res.valid, f"Body validation failed: {body_res.errors}"
    delivered_legend = f"{frozen_legend}, {res.legend_addendum}" if res.legend_addendum else frozen_legend
    leg_res = pairl.validate_legend(full_body, delivered_legend, strict=True)
    assert leg_res.valid, f"V13/V14 legend validation failed: {leg_res.errors}"

    # K1 Context Register + V16 grounding
    v16_res = pairl.verify_context_register(full_body, strict=True)
    assert v16_res.valid, f"V16 context register failed: {v16_res.errors}"
    k1_view = pairl.materialize_context_register(full_body)
    assert 'budget="150,000 EUR"' in k1_view.current_state_view
    assert "120,000 EUR" not in k1_view.current_state_view
    assert "145,000 EUR" not in k1_view.current_state_view

    # Offline pairl.audit.v1 proof verification
    input_wire = json.dumps({"messages": TRANSCRIPT}, sort_keys=True)
    output_wire = json.dumps(
        {"legend": frozen_legend, "body": full_body, "state": k1_view.current_state_view},
        sort_keys=True,
    )
    proof = {
        "schema": "pairl.audit.v1",
        "request_id": "repro_demo_001",
        "input_body_sha256": pairl.sha256_hex(input_wire),
        "wire_body_sha256": pairl.sha256_hex(output_wire),
        "cut_map": combined_cut_map,
    }
    audit_res = pairl.verify_audit_proof(
        proof,
        input_body=input_wire,
        wire_body=output_wire,
        turn_sources=sources,
        verified_pairl_body=full_body,
    )
    assert audit_res.valid, f"Audit proof failed: {audit_res.errors}"

    orig_tok = est_tokens(raw_transcript_text)
    body_tok = est_tokens(full_body)
    net_tok = est_tokens(full_body + "\n" + delivered_legend)
    body_red = (1 - body_tok / orig_tok) * 100
    net_red = (1 - net_tok / orig_tok) * 100

    print("\n--- Verification Summary ---")
    print(f"Raw transcript:          {len(raw_transcript_text):4d} chars (~{orig_tok} tok)")
    print(f"PAIRL Core body:         {len(full_body):4d} chars (~{body_tok} tok, {body_red:+.1f}% body-only)")
    print(f"PAIRL + §12a legend:     {len(full_body) + len(delivered_legend):4d} chars (~{net_tok} tok, {net_red:+.1f}% net)")
    print(f"V15 byte-copy check:     {total_located} located, {total_dropped} invented fragment dropped (PASS)")
    print(f"V1–V12 / V13–V14 / V16:  ALL PASSED (strict)")
    print(f"pairl.audit.v1 offline:  {audit_res.checks} (PASS)")
    print("\n--- K1 Current-State View (volatile tail, §12b cache-safe) ---")
    print(k1_view.current_state_view)
    print("\n✓ 5-minute PAIRL repro PASSED completely offline ($0).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
