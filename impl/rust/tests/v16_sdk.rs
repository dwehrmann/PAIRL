use std::collections::HashMap;

use pairl::{
    append_session_chunk, build_legend_addendum, create_session_state, legend_from_items,
    materialize_context_register, reconstruct_from_cut_map, select_constructs, sha256_hex,
    validate_body, validate_legend, verify_audit_proof, verify_context_register,
    verify_extract_body, verify_prefix_stability, AuditProof, AuditVerifyOptions,
};

const PAD: &str = " Additionally, there are many further considerations that make this turn comfortably exceed the full-copy threshold for testing purposes, padding padding padding padding padding padding.";

#[test]
fn v15_verify_extract_body_and_cut_map() {
    let src1 = format!(
        "API latency spiked to 800ms P99 after the Redis upgrade and connection pool exhaustion started at 14:32 UTC.{PAD}"
    );
    let src2 = "Yes, roll back Redis to 7.0.".to_string();
    let mut sources = HashMap::new();
    sources.insert(1usize, src1);
    sources.insert(2usize, src2.clone());

    let raw = "#u1\n#req content=\"connection pool exhaustion started at 14:32 utc [...] api latency spiked to 800ms p99 [...] invented phrase\" @rid=q1\n#a2\n#rpt content=\"roll back\" @rid=q2";
    let (body, stats) = verify_extract_body(raw, &sources);
    assert_eq!(stats.turns, 2);
    assert_eq!(stats.fragments_located, 2);
    assert_eq!(stats.fragments_dropped, 1);
    assert_eq!(stats.full_copy_turns, 1);
    assert!(body.contains("API latency spiked to 800ms P99 [...] connection pool exhaustion started at 14:32 UTC"));
    assert!(!body.contains("invented phrase"));

    let reconstructed = reconstruct_from_cut_map(&sources, &stats.cut_map);
    assert_eq!(
        reconstructed.get(&1).map(|s| s.as_str()),
        Some("API latency spiked to 800ms P99 [...] connection pool exhaustion started at 14:32 UTC")
    );
    assert_eq!(reconstructed.get(&2).map(|s| s.as_str()), Some(src2.as_str()));
}

#[test]
fn legend_v13_v14_and_session_maintenance() {
    let s0 = create_session_state();
    let c1 = append_session_chunk(&s0, "#u1\n#req content=\"hello\" @rid=q1");
    assert!(c1.ok);
    assert!(c1.legend_addendum.is_empty());

    let c2 = append_session_chunk(
        &c1.state,
        "#a2\nwrn{t=risk,m=!} @rid=a2\n#rpt content=\"careful\" @rid=q2",
    );
    assert!(c2.ok);
    assert_eq!(c2.legend, c1.legend);
    assert!(c2.legend_addendum.contains("wrn=warning/risk"));
    assert!(verify_prefix_stability(&c1.body, &c2.body));

    let full_legend = format!("{}, {}", c2.legend, c2.legend_addendum);
    assert!(validate_legend(&c2.body, &full_legend, true).valid());
    let addendum = build_legend_addendum(&c1.state.baseline_legend_items, &c2.body);
    assert!(addendum.contains("wrn=warning/risk"));

    let detected = select_constructs(&c2.body);
    assert!(!detected.unknown_atom);
    let partial = legend_from_items(&["req/rpt".to_string()]);
    assert!(!validate_legend(&c2.body, &partial, true).valid());

    let dup = append_session_chunk(&c2.state, "#u3\n#req content=\"again\" @rid=q1");
    assert!(!dup.ok);
    assert!(dup.errors.iter().any(|e| e.contains("V6")));
}

#[test]
fn validate_body_and_audit_proof() {
    let ok_body = "#u1\n#call tool=Read file=\"a.ts\" @rid=c1\n>>>\nfree text\n<<<\n#ret call=c1 status=ok @rid=r1";
    assert!(validate_body(ok_body, true, false).valid());
    assert!(!validate_body("", true, false).valid());

    let src1 = format!("Database migration from PG 12 to PG 16 requires extension check.{PAD}");
    let mut sources = HashMap::new();
    sources.insert(1usize, src1);
    let (body, stats) = verify_extract_body(
        "#u1\n#req content=\"Database migration from PG 12 to PG 16 [...] extension check\" @rid=q1",
        &sources,
    );
    let input_body = "{\"messages\":[{\"role\":\"user\",\"content\":\"hello\"}]}";
    let proof = AuditProof {
        schema: "pairl.audit.v1".into(),
        request_id: "req_1".into(),
        input_body_sha256: Some(sha256_hex(input_body.as_bytes())),
        wire_body_sha256: Some(sha256_hex(body.as_bytes())),
        cut_map: Some(stats.cut_map),
    };
    let res = verify_audit_proof(
        &proof,
        &AuditVerifyOptions {
            input_body: Some(input_body),
            wire_body: Some(&body),
            turn_sources: Some(&sources),
            verified_pairl_body: Some(&body),
        },
    );
    assert!(res.valid, "errors={:?}", res.errors);
    assert_eq!(res.input_hash_ok, Some(true));
    assert_eq!(res.wire_hash_ok, Some(true));
    assert_eq!(res.cut_map_matches_body, Some(true));
}

#[test]
fn k1_context_register_and_v16() {
    let body = "\
#u1
#req content=\"Initial budget is 120000 EUR, deadline 2026-11-15, owner Max.\" @rid=q1
#fact budget=\"120000 EUR\" @rid=f1 @src=q1
#fact deadline=2026-11-15 @rid=f2 @src=q1
#fact owner=Max @rid=f3 @src=q1
#a2
#rpt content=\"Revised budget to 145000 EUR and moved deadline to 2026-11-30.\" @rid=q2
#fact budget=\"145000 EUR\" @rid=f4 @src=q2 @sup=f1
#fact deadline=2026-11-30 @rid=f5 @src=q2 @sup=f2
#u3
#req content=\"Final budget approved at 150000 EUR.\" @rid=q3
#fact budget=\"150000 EUR\" @rid=f6 @src=q3 @sup=f4";

    let v16 = verify_context_register(body, true);
    assert!(v16.valid(), "errors={:?}", v16.errors);
    let view = materialize_context_register(body);
    let active_rids: Vec<&str> = view.active.iter().filter_map(|r| r.rid.as_deref()).collect();
    assert_eq!(active_rids, vec!["f3", "f5", "f6"]);
    assert!(view.current_state_view.contains("150000 EUR"));
    assert!(!view.current_state_view.contains("120000 EUR"));

    let bad = verify_context_register(
        "#u1\n#req content=\"Budget is 120000 EUR.\" @rid=q1\n#fact budget=\"999999 EUR\" @rid=f1 @src=q1",
        true,
    );
    assert!(!bad.valid());
    assert!(bad.errors.iter().any(|e| e.contains("V16") && e.contains("not verbatim")));
}
