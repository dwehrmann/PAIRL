import json
import unittest

import pairl

PAD = (
    " Additionally, there are many further considerations that make this turn comfortably"
    " exceed the full-copy threshold for testing purposes, padding padding padding padding padding padding."
)


class TestV16Sdk(unittest.TestCase):
    def test_v15_verify_extract_body_and_cut_map(self):
        src1 = f"API latency spiked to 800ms P99 after the Redis upgrade and connection pool exhaustion started at 14:32 UTC.{PAD}"
        src2 = "Yes, roll back Redis to 7.0."
        sources = {1: src1, 2: src2}
        raw = "\n".join([
            "#u1",
            '#req content="connection pool exhaustion started at 14:32 utc [...] api latency spiked to 800ms p99 [...] invented phrase" @rid=q1',
            "#a2",
            '#rpt content="roll back" @rid=q2',
        ])
        body, stats = pairl.verify_extract_body(raw, sources)
        self.assertEqual(stats.turns, 2)
        self.assertEqual(stats.fragments_located, 2)
        self.assertEqual(stats.fragments_dropped, 1)
        self.assertEqual(stats.full_copy_turns, 1)
        self.assertIn("API latency spiked to 800ms P99 [...] connection pool exhaustion started at 14:32 UTC", body)
        self.assertNotIn("invented phrase", body)
        self.assertIn('content="Yes, roll back Redis to 7.0."', body)

        reconstructed = pairl.reconstruct_from_cut_map(sources, stats.cut_map)
        self.assertEqual(
            reconstructed[1],
            "API latency spiked to 800ms P99 [...] connection pool exhaustion started at 14:32 UTC",
        )
        self.assertEqual(reconstructed[2], src2)

    def test_legend_v13_v14_and_addendum(self):
        body = "\n".join([
            "#u1",
            "req{t=outage,s=t,l=1} @rid=a1",
            '#req content="API latency spiked" @rid=q1',
            "#a2",
            "wrn{t=risk,m=!} @rid=a2",
            '#rpt content="Pool limit 4096" @rid=q2',
        ])
        c = pairl.select_constructs(body)
        self.assertFalse(c.unknown_atom)
        self.assertEqual(c.order, ["req", "s=t", "l=1", "req/rpt", "wrn", "m=!"])
        legend = pairl.build_opaque_legend(c.atoms, c.params, c.order)
        self.assertTrue(pairl.validate_legend(body, legend, strict=True).valid)

        partial = pairl.legend_from_items(["req", "s=t"])
        r13 = pairl.validate_legend(body, partial, strict=True)
        self.assertFalse(r13.valid)
        self.assertTrue(any("V13" in e for e in r13.errors))

        weak = "Codes: " + pairl.render_legend_items(c.order)
        r14 = pairl.validate_legend(body, weak, strict=True)
        self.assertFalse(r14.valid)
        self.assertTrue(any("V14" in e for e in r14.errors))

        addendum = pairl.build_legend_addendum(["req", "s=t", "l=1", "req/rpt"], body)
        self.assertIn("wrn=warning/risk", addendum)
        self.assertNotIn("req=request/task", addendum)

    def test_session_maintenance(self):
        s0 = pairl.create_session_state()
        c1 = pairl.append_session_chunk(s0, '#u1\n#req content="hello" @rid=q1')
        self.assertTrue(c1.ok)
        self.assertEqual(c1.legend_addendum, "")

        c2 = pairl.append_session_chunk(c1.state, '#a2\nwrn{t=risk,m=!} @rid=a2\n#rpt content="careful" @rid=q2')
        self.assertTrue(c2.ok)
        self.assertEqual(c2.legend, c1.legend)
        self.assertIn("wrn=warning/risk", c2.legend_addendum)
        self.assertTrue(pairl.verify_prefix_stability(c1.body, c2.body))

        dup = pairl.append_session_chunk(c2.state, '#u3\n#req content="again" @rid=q1')
        self.assertFalse(dup.ok)
        self.assertTrue(any("V6" in e for e in dup.errors))

    def test_validate_body(self):
        ok_body = '#u1\n#call tool=Read file="a.ts" @rid=c1\n>>>\nfree text here\n<<<\n#ret call=c1 status=ok @rid=r1'
        self.assertTrue(pairl.validate_body(ok_body).valid)
        self.assertEqual(pairl.validate_body("").errors[0], "empty body")
        self.assertFalse(pairl.validate_body("req{t=test,count=5} @rid=a1", enforce_v1=True).valid)
        self.assertFalse(pairl.validate_body("not valid pairl").valid)

    def test_verify_audit_proof(self):
        src1 = f"Database migration from PG 12 to PG 16 requires pg_stat_statements extension verification.{PAD}"
        sources = {1: src1}
        body, stats = pairl.verify_extract_body(
            '#u1\n#req content="Database migration from PG 12 to PG 16 [...] pg_stat_statements extension verification" @rid=q1',
            sources,
        )
        input_body = json.dumps({"model": "claude", "messages": [{"role": "user", "content": "hello"}]})
        wire_body = json.dumps({"model": "claude", "messages": [{"role": "user", "content": body}]})
        proof = {
            "schema": "pairl.audit.v1",
            "request_id": "req_123",
            "input_body_sha256": pairl.sha256_hex(input_body),
            "wire_body_sha256": pairl.sha256_hex(wire_body),
            "cut_map": stats.cut_map,
        }
        ok = pairl.verify_audit_proof(
            proof,
            input_body=input_body,
            wire_body=wire_body,
            turn_sources=sources,
            verified_pairl_body=body,
        )
        self.assertTrue(ok.valid)
        self.assertEqual(ok.checks["input_hash"], True)
        self.assertEqual(ok.checks["wire_hash"], True)
        self.assertEqual(ok.checks["cut_map_matches_body"], True)

        tampered = pairl.verify_audit_proof(proof, input_body=input_body + "x")
        self.assertFalse(tampered.valid)
        self.assertEqual(tampered.checks["input_hash"], False)

    def test_k1_context_register_and_v16(self):
        body = "\n".join([
            "#u1",
            '#req content="Initial budget is 120000 EUR, deadline 2026-11-15, owner Max." @rid=q1',
            '#fact budget="120000 EUR" @rid=f1 @src=q1',
            "#fact deadline=2026-11-15 @rid=f2 @src=q1",
            "#fact owner=Max @rid=f3 @src=q1",
            "#a2",
            '#rpt content="Revised budget to 145000 EUR and moved deadline to 2026-11-30." @rid=q2',
            '#fact budget="145000 EUR" @rid=f4 @src=q2 @sup=f1',
            "#fact deadline=2026-11-30 @rid=f5 @src=q2 @sup=f2",
            "#u3",
            '#req content="Final budget approved at 150000 EUR." @rid=q3',
            '#fact budget="150000 EUR" @rid=f6 @src=q3 @sup=f4',
        ])
        v16 = pairl.verify_context_register(body, strict=True)
        self.assertTrue(v16.valid, f"errors={v16.errors}")
        view = pairl.materialize_context_register(body)
        self.assertEqual([r.rid for r in view.active], ["f3", "f5", "f6"])
        self.assertEqual([r.rid for r in view.superseded], ["f1", "f2", "f4"])
        self.assertIn('budget="150000 EUR"', view.current_state_view)
        self.assertNotIn("120000 EUR", view.current_state_view)

        hallucinated = '#u1\n#req content="Budget is 120000 EUR." @rid=q1\n#fact budget="999999 EUR" @rid=f1 @src=q1'
        bad = pairl.verify_context_register(hallucinated, strict=True)
        self.assertFalse(bad.valid)
        self.assertTrue(any("V16" in e and "not verbatim" in e for e in bad.errors))

        self_sup = "#u1\n#fact a=1 @rid=f1 @src=q99 @sup=f1"
        bad2 = pairl.verify_context_register(self_sup, strict=True)
        self.assertFalse(bad2.valid)
        self.assertTrue(any("self-supersession" in e for e in bad2.errors))


if __name__ == "__main__":
    unittest.main()
