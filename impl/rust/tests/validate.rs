use pairl::{canonicalize, compute_hash, parse, validate};

const HEADER: &str = "@v 1\n@id m1\n@ts 2026-06-22T10:00:00.000+02:00\n\n";

fn msg(body: &str) -> pairl::Message {
    parse(&format!("{HEADER}{body}"))
}

#[test]
fn parses_headers_and_records() {
    let m = msg("req{t=demo,s=f,l=1} @rid=a1\n#fact deadline=2026-02-05 @rid=f1\n");
    assert_eq!(m.header("id"), Some("m1"));
    assert_eq!(m.records[0].kind, "intent");
    assert_eq!(m.records[0].name.as_deref(), Some("req"));
    assert_eq!(m.records[0].get("t"), Some("demo"));
    assert_eq!(m.records[0].rid.as_deref(), Some("a1"));
    assert_eq!(m.records[1].kind, "fact");
    assert_eq!(m.records[1].get("deadline"), Some("2026-02-05"));
}

#[test]
fn keeps_quoted_values_with_spaces() {
    let m = msg("#evid claim=\"cost = 60% lower, broadly\" src=s1 conf=0.8\n");
    assert_eq!(m.records[0].get("claim"), Some("cost = 60% lower, broadly"));
    assert_eq!(m.records[0].get("conf"), Some("0.8"));
}

#[test]
fn parses_and_expands_columnar() {
    let m = msg("#evid[claim,src,conf]\n\"a b happened\" s1 0.85\n\"c d\" s2 0.90\n");
    assert_eq!(m.blocks.len(), 1);
    assert_eq!(m.records.len(), 2);
    assert!(m.records.iter().all(|r| r.kind == "evid" && r.from_columnar));
    assert_eq!(m.records[0].get("claim"), Some("a b happened"));
    assert_eq!(m.records[0].get("conf"), Some("0.85"));
}

#[test]
fn parses_turn_markers() {
    let m = msg("#u1\nreq{t=x} @rid=a1\n#a2\nack{t=x} @rid=a2\n");
    let names: Vec<_> = m
        .records
        .iter()
        .filter(|r| r.kind == "marker")
        .filter_map(|r| r.name.clone())
        .collect();
    assert_eq!(names, vec!["u1", "a2"]);
}

#[test]
fn accepts_valid_message() {
    let m = msg("#evid claim=\"x\" src=s1 conf=0.5\n#ref s1=ref:url:ap:2026-01-01\n");
    assert!(validate(&m, false).valid());
}

#[test]
fn v2_flags_missing_conf() {
    let r = validate(&msg("#evid[claim,src]\n\"x\" s1\n"), false);
    assert!(!r.valid());
    assert!(r.errors.iter().any(|e| e.contains("missing")));
}

#[test]
fn v12_flags_field_count_mismatch() {
    let r = validate(&msg("#evid[claim,src,conf]\n\"only two\" s1\n"), false);
    assert!(r.errors.iter().any(|e| e.contains("expected 3")));
}

#[test]
fn v12_forbids_columnar_for_fact() {
    let r = validate(&msg("#fact[key,val]\ndeadline 2026-02-05\n"), false);
    assert!(r.errors.iter().any(|e| e.contains("not allowed for #fact")));
}

#[test]
fn v6_flags_duplicate_rid() {
    let r = validate(&msg("#fact a=1 @rid=f1\n#fact b=2 @rid=f1\n"), false);
    assert!(r.errors.iter().any(|e| e.contains("V6")));
}

#[test]
fn v8_flags_budget_overrun() {
    let m = parse("@v 1\n@id m1\n@ts 2026-06-22T10:00:00.000+02:00\n@budget 0.10USD\n\n#cost val=0.42 cur=USD\n");
    assert!(validate(&m, false).errors.iter().any(|e| e.contains("V8")));
}

#[test]
fn v11_flags_dangling_m_ref() {
    let r = validate(&msg("#u1\nreq{t=x} @rid=a1\n#fact k=v @m=a9 @rid=f1\n"), false);
    assert!(r.errors.iter().any(|e| e.contains("V11")));
}

#[test]
fn v5_verifies_hash_valid_and_mismatch() {
    let h = compute_hash(&msg("#fact a=1\n"));
    let good = parse(&format!(
        "@v 1\n@id m1\n@ts 2026-06-22T10:00:00.000+02:00\n@hash ref:hash:sha256:{h}\n\n#fact a=1\n"
    ));
    assert!(validate(&good, true).valid());
    let bad = parse("@v 1\n@id m1\n@ts 2026-06-22T10:00:00.000+02:00\n@hash ref:hash:sha256:0000\n\n#fact a=1\n");
    assert!(validate(&bad, false).errors.iter().any(|e| e.contains("V5")));
}

#[test]
fn v7_self_dep_loose_warns_strict_errors() {
    let m = parse("@v 1\n@id m1\n@ts 2026-06-22T10:00:00.000+02:00\n@deps @m1\n\n#fact a=1\n");
    let loose = validate(&m, false);
    assert!(loose.valid());
    assert!(loose.warnings.iter().any(|w| w.contains("V7")));
    let strict = validate(&m, true);
    assert!(!strict.valid());
    assert!(strict.errors.iter().any(|e| e.contains("V7")));
}

#[test]
fn v10_state_token_checks() {
    let empty = msg("#s\n");
    assert!(validate(&empty, false).valid());
    assert!(validate(&empty, false).warnings.iter().any(|w| w.contains("V10")));
    assert!(!validate(&empty, true).valid());
    let multi = msg("#s step:1/2\n#s step:2/2\n");
    let res = validate(&multi, true);
    assert!(res.valid());
    assert!(res.warnings.iter().any(|w| w.contains("V10")));
}

#[test]
fn v11_detects_parent_cycle() {
    let r = validate(&msg("#msg t1 r=u parent=t2\n#msg t2 r=a parent=t1\n#fact k=v @m=t1\n"), false);
    assert!(!r.valid());
    assert!(r.errors.iter().any(|e| e.contains("V11") && e.contains("cycle")));
}

#[test]
fn canonical_header_order_and_intent_sort() {
    let m = parse("@v 1\n@id m3\n@ts 2026-06-22T10:00:00.000+02:00\n@p m2\n@root m1\n\n#fact a=1\n");
    let c = canonicalize(&m, true);
    assert!(c.find("@root m1").unwrap() < c.find("@p m2").unwrap());

    let a = msg("req{t=demo,s=f,l=1,m=+,a=i,u=lo,fmt=bul,b=foo,z=bar}\n");
    let b = msg("req{z=bar,fmt=bul,u=lo,a=i,m=+,l=1,s=f,b=foo,t=demo}\n");
    assert_eq!(canonicalize(&a, true), canonicalize(&b, true));
    assert_eq!(compute_hash(&a), compute_hash(&b));
}

#[test]
fn columnar_and_kv_hash_identically() {
    let kv = msg("#evid claim=\"a b\" src=s1 conf=0.5\n#evid claim=\"c d\" src=s2 conf=0.6\n");
    let col = msg("#evid[claim,src,conf]\n\"a b\" s1 0.5\n\"c d\" s2 0.6\n");
    assert_eq!(compute_hash(&kv), compute_hash(&col));
}
