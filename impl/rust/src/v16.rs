//! PAIRL v1.6 SDK extensions: V15 extractive-quote verification + cutMap,
//! §12a per-body legend builder & V13/V14 validator, §12b append-only session
//! maintenance, and offline `pairl.audit.v1` proof verification (std only).

use std::collections::{HashMap, HashSet};

use crate::{parse, parse_body, serialize_record, sha256_hex, Message, Record, ValidationResult};

pub const EXTRACT_REQ_FALLBACK: usize = 500;
pub const EXTRACT_RPT_FALLBACK: usize = 800;
pub const FULL_COPY_MAX: usize = 240;

const ELISION: &str = " [...] ";

pub const PER_BODY_LEGEND_HEADER: &str =
    "[PAIRL v1.6] Compressed conversation history. Turn markers (#u1/#a2/#s3 or #msg id r=<speaker>) name the speaker. \
     #fact/#ref/#evid values are EXACT — don't paraphrase or invent. atom{params} = tone/structure only. \
     Codes used here:";

pub const HISTORY_ITEM: &str = "req/rpt";
pub const HISTORY_ITEM_DEF: &str =
    "req/rpt=#req(user)/#rpt(assistant) carry QUOTED source-turn text (\"[...]\"=omitted text; mode=cond=encoder summary)";

#[derive(Debug, Clone, Default)]
pub struct ExtractVerifyStats {
    pub turns: usize,
    pub fragments_emitted: usize,
    pub fragments_located: usize,
    pub fragments_dropped: usize,
    pub fallback_turns: usize,
    pub full_copy_turns: usize,
    /// Content-free cut map: per 1-based turn index, char-index `[start, end]` spans.
    pub cut_map: HashMap<usize, Vec<(usize, usize)>>,
}

pub fn flatten_turn_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_space = true;
    for ch in s.chars() {
        if ch.is_whitespace() {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

fn quote_value(v: &str) -> String {
    let mut out = String::with_capacity(v.len() + 2);
    out.push('"');
    for ch in v.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            _ => out.push(ch),
        }
    }
    out.push('"');
    out
}

fn unquote_value(raw: &str) -> String {
    let chars: Vec<char> = raw.chars().collect();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\\' && i + 1 < chars.len() && (chars[i + 1] == '"' || chars[i + 1] == '\\') {
            out.push(chars[i + 1]);
            i += 2;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

fn parse_turn_marker(line: &str) -> Option<usize> {
    if let Some(rest) = line.strip_prefix("#u").or_else(|| line.strip_prefix("#a")).or_else(|| line.strip_prefix("#s")) {
        if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) {
            return rest.parse::<usize>().ok();
        }
    }
    if let Some(rest) = line.strip_prefix("#msg ") {
        let tok = rest.split_whitespace().next()?;
        if let Some(num) = tok.strip_prefix('m') {
            if !num.is_empty() && num.chars().all(|c| c.is_ascii_digit()) {
                return num.parse::<usize>().ok();
            }
        }
    }
    None
}

fn parse_req_rpt_line(line: &str) -> Option<(&str, String, String)> {
    let (rtype, rest) = if let Some(r) = line.strip_prefix("#req ") {
        ("req", r.trim_start())
    } else if let Some(r) = line.strip_prefix("#rpt ") {
        ("rpt", r.trim_start())
    } else {
        return None;
    };
    let after = rest.strip_prefix("content=\"")?;
    let chars: Vec<char> = after.chars().collect();
    let mut i = 0;
    let mut content = String::new();
    let mut closed = false;
    while i < chars.len() {
        if chars[i] == '\\' && i + 1 < chars.len() {
            content.push(chars[i]);
            content.push(chars[i + 1]);
            i += 2;
            continue;
        }
        if chars[i] == '"' {
            closed = true;
            i += 1;
            break;
        }
        content.push(chars[i]);
        i += 1;
    }
    if !closed {
        return None;
    }
    let trailer: String = chars[i..].iter().collect();
    Some((rtype, content, trailer.trim().to_string()))
}

fn has_mode_cond(trailer: &str) -> bool {
    trailer.split_whitespace().any(|tok| tok == "mode=cond")
}

fn build_lower_chars(source: &[char]) -> (Vec<char>, Vec<usize>) {
    let mut lower = Vec::with_capacity(source.len());
    let mut orig_offset = Vec::with_capacity(source.len() + 1);
    for (idx, ch) in source.iter().enumerate() {
        for lc in ch.to_lowercase() {
            lower.push(lc);
            orig_offset.push(idx);
        }
    }
    orig_offset.push(source.len());
    (lower, orig_offset)
}

fn find_subslice(haystack: &[char], needle: &[char], from: usize) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() || from > haystack.len() - needle.len() {
        return None;
    }
    for i in from..=(haystack.len() - needle.len()) {
        if &haystack[i..i + needle.len()] == needle {
            return Some(i);
        }
    }
    None
}

/// Verify and repair an extractive PAIRL body against 1-based source turns (V15).
pub fn verify_extract_body(body: &str, sources: &HashMap<usize, String>) -> (String, ExtractVerifyStats) {
    let mut stats = ExtractVerifyStats::default();
    let mut turn_index: usize = 0;
    let mut out: Vec<String> = Vec::new();

    for line in body.split('\n') {
        let trimmed = line.trim();
        if let Some(t) = parse_turn_marker(trimmed) {
            turn_index = t;
            out.push(line.to_string());
            continue;
        }

        let Some((rtype, raw_content, trailer)) = parse_req_rpt_line(trimmed) else {
            out.push(line.to_string());
            continue;
        };
        let Some(raw_source) = sources.get(&turn_index) else {
            out.push(line.to_string());
            continue;
        };
        if has_mode_cond(&trailer) {
            out.push(line.to_string());
            continue;
        }

        let source_str = flatten_turn_text(raw_source);
        let source_chars: Vec<char> = source_str.chars().collect();
        let tail = if trailer.is_empty() {
            String::new()
        } else {
            format!(" {trailer}")
        };
        stats.turns += 1;

        if source_chars.len() <= FULL_COPY_MAX {
            stats.full_copy_turns += 1;
            stats.cut_map.insert(turn_index, vec![(0, source_chars.len())]);
            out.push(format!("#{rtype} content={}{tail}", quote_value(&source_str)));
            continue;
        }

        let (source_lower, orig_offset) = build_lower_chars(&source_chars);
        let unquoted = unquote_value(&raw_content);
        let fragments: Vec<String> = unquoted
            .split("[...]")
            .map(flatten_turn_text)
            .filter(|f| !f.is_empty())
            .collect();
        stats.fragments_emitted += fragments.len();

        let mut located: Vec<(usize, usize)> = Vec::new();
        let mut cursor = 0usize;
        for frag in &fragments {
            let needle: Vec<char> = frag.chars().flat_map(|c| c.to_lowercase()).collect();
            let found = find_subslice(&source_lower, &needle, cursor)
                .or_else(|| if cursor > 0 { find_subslice(&source_lower, &needle, 0) } else { None });
            match found {
                None => stats.fragments_dropped += 1,
                Some(idx) => {
                    stats.fragments_located += 1;
                    let end_lower = idx + needle.len();
                    located.push((orig_offset[idx], orig_offset[end_lower]));
                    cursor = end_lower;
                }
            }
        }

        if located.is_empty() {
            stats.fallback_turns += 1;
            let budget = if rtype == "req" { EXTRACT_REQ_FALLBACK } else { EXTRACT_RPT_FALLBACK };
            let end = budget.min(source_chars.len());
            stats.cut_map.insert(turn_index, vec![(0, end)]);
            let prefix: String = source_chars[..end].iter().collect();
            out.push(format!("#{rtype} content={}{tail}", quote_value(&prefix)));
            continue;
        }

        located.sort_by_key(|&(s, _)| s);
        let mut merged: Vec<(usize, usize)> = Vec::new();
        for (start, end) in located {
            if let Some(last) = merged.last_mut() {
                if start <= last.1 {
                    if end > last.1 {
                        last.1 = end;
                    }
                    continue;
                }
            }
            merged.push((start, end));
        }

        let parts: Vec<String> = merged
            .iter()
            .map(|&(s, e)| source_chars[s..e].iter().collect())
            .collect();
        stats.cut_map.insert(turn_index, merged);
        out.push(format!("#{rtype} content={}{tail}", quote_value(&parts.join(ELISION))));
    }

    (out.join("\n"), stats)
}

pub fn reconstruct_from_cut_map(
    sources: &HashMap<usize, String>,
    cut_map: &HashMap<usize, Vec<(usize, usize)>>,
) -> HashMap<usize, String> {
    let mut out = HashMap::new();
    for (&turn, spans) in cut_map {
        if let Some(raw) = sources.get(&turn) {
            let flat = flatten_turn_text(raw);
            let chars: Vec<char> = flat.chars().collect();
            let parts: Vec<String> = spans
                .iter()
                .filter_map(|&(s, e)| chars.get(s..e).map(|sl| sl.iter().collect()))
                .collect();
            out.insert(turn, parts.join(ELISION));
        }
    }
    out
}

fn intent_meaning(atom: &str) -> Option<&'static str> {
    match atom {
        "req" => Some("request/task"),
        "qst" => Some("question"),
        "ack" => Some("acknowledge"),
        "pln" => Some("plan/roadmap"),
        "nxt" => Some("next action"),
        "sum" => Some("summary"),
        "upd" => Some("status update"),
        "fin" => Some("completed/done"),
        "hld" => Some("hold/pause"),
        "blk" => Some("blocked/waiting"),
        "ctx" => Some("context/framing"),
        "fnd" => Some("findings/results"),
        "evl" => Some("evaluation/assessment"),
        "cmp" => Some("comparison"),
        "lst" => Some("list"),
        "def" => Some("definition/clarify"),
        "jbl" => Some("jubilation"),
        "wrn" => Some("warning/risk"),
        "cal" => Some("calm/defuse"),
        "cnt" => Some("contrast/however"),
        "emf" => Some("emphasis"),
        "agr" => Some("agreement"),
        "dis" => Some("disagreement"),
        "alt" => Some("alternative"),
        "rpt" => Some("unconfirmed report"),
        "off" => Some("official statement"),
        "inc" => Some("incident/event"),
        "fog" => Some("unclear"),
        "apx" => Some("apologize"),
        "thx" => Some("thank"),
        "grt" => Some("greet"),
        "cls" => Some("close/goodbye"),
        "bid" => Some("propose costs"),
        "ref" => Some("refusal/decline"),
        _ => None,
    }
}

fn param_meaning(key: &str, val: &str) -> Option<(&'static str, &'static str)> {
    match (key, val) {
        ("s", "f") => Some(("style", "formal")),
        ("s", "c") => Some(("style", "casual")),
        ("s", "t") => Some(("style", "terse")),
        ("s", "p") => Some(("style", "poetic")),
        ("s", "e") => Some(("style", "elevated")),
        ("l", "0") => Some(("length", "ultra-short")),
        ("l", "1") => Some(("length", "short")),
        ("l", "2") => Some(("length", "normal")),
        ("l", "3") => Some(("length", "longer")),
        ("m", "+") => Some(("mood", "positive")),
        ("m", "-") => Some(("mood", "negative")),
        ("m", "!") => Some(("mood", "urgent")),
        ("m", "0") => Some(("mood", "neutral")),
        ("a", "i") => Some(("audience", "internal")),
        ("a", "c") => Some(("audience", "client")),
        ("a", "p") => Some(("audience", "public")),
        ("u", "lo") => Some(("uncertainty", "low")),
        ("u", "md") => Some(("uncertainty", "medium")),
        ("u", "hi") => Some(("uncertainty", "high")),
        ("fmt", "par") => Some(("format", "paragraphs")),
        ("fmt", "bul") => Some(("format", "bullets")),
        ("fmt", "num") => Some(("format", "numbered")),
        _ => None,
    }
}

#[derive(Debug, Clone, Default)]
pub struct DetectedConstructs {
    pub atoms: Vec<String>,
    pub params: HashMap<String, Vec<String>>,
    pub unknown_atom: bool,
    pub order: Vec<String>,
}

/// Scan a PAIRL body for constructs requiring legend entries (§12a.1).
pub fn select_constructs(body: &str) -> DetectedConstructs {
    let mut out = DetectedConstructs::default();
    let mut seen_atoms: HashSet<String> = HashSet::new();
    let mut in_verbatim = false;

    for raw in body.split('\n') {
        let line = raw.trim();
        if line == ">>>" {
            in_verbatim = true;
            continue;
        }
        if line == "<<<" {
            in_verbatim = false;
            continue;
        }
        if in_verbatim {
            continue;
        }
        if line.starts_with("#req ") || line.starts_with("#rpt ") {
            if seen_atoms.insert(HISTORY_ITEM.to_string()) {
                out.atoms.push(HISTORY_ITEM.to_string());
                out.order.push(HISTORY_ITEM.to_string());
            }
            continue;
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some(open) = line.find('{') else { continue };
        let Some(close_rel) = line[open + 1..].find('}') else { continue };
        let atom = &line[..open];
        if atom.len() < 2
            || !atom.chars().next().unwrap().is_ascii_lowercase()
            || !atom.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.')
        {
            continue;
        }
        if seen_atoms.insert(atom.to_string()) {
            out.atoms.push(atom.to_string());
            out.order.push(atom.to_string());
        }
        if intent_meaning(atom).is_none() {
            out.unknown_atom = true;
        }
        let inner = &line[open + 1..open + 1 + close_rel];
        for part in inner.split(',') {
            let Some((k, v)) = part.split_once('=') else { continue };
            let k = k.trim();
            let v = v.trim();
            if param_meaning(k, v).is_some() {
                let entry = out.params.entry(k.to_string()).or_default();
                if !entry.iter().any(|x| x == v) {
                    entry.push(v.to_string());
                    out.order.push(format!("{k}={v}"));
                }
            }
        }
    }

    out
}

pub fn render_legend_items(order: &[String]) -> String {
    let mut defs = Vec::new();
    for item in order {
        if let Some((k, v)) = item.split_once('=') {
            if let Some((kname, meaning)) = param_meaning(k, v) {
                defs.push(format!("{k}={kname}({v}={meaning})"));
            }
        } else if item == HISTORY_ITEM {
            defs.push(HISTORY_ITEM_DEF.to_string());
        } else if let Some(m) = intent_meaning(item) {
            defs.push(format!("{item}={m}"));
        }
    }
    defs.join(", ")
}

pub fn legend_from_items(order: &[String]) -> String {
    let rendered = render_legend_items(order);
    if rendered.is_empty() {
        PER_BODY_LEGEND_HEADER.to_string()
    } else {
        format!("{PER_BODY_LEGEND_HEADER}\n{rendered}")
    }
}

pub fn build_legend_addendum(baseline_items: &[String], body: &str) -> String {
    let base: HashSet<&str> = baseline_items.iter().map(|s| s.as_str()).collect();
    let detected = select_constructs(body);
    let added: Vec<String> = detected
        .order
        .into_iter()
        .filter(|item| !base.contains(item.as_str()))
        .collect();
    render_legend_items(&added)
}

/// Validate a delivered per-body legend against SPEC §12a rules V13 and V14.
pub fn validate_legend(body: &str, legend: &str, strict: bool) -> ValidationResult {
    let mut res = ValidationResult::default();
    let mut emit = |msg: String| {
        if strict {
            res.errors.push(msg);
        } else {
            res.warnings.push(msg);
        }
    };

    let detected = select_constructs(body);
    if detected.unknown_atom {
        emit("V13: body contains unknown intent atom not explainable by per-body legend (must fall back to full spec)".into());
    }
    for item in &detected.order {
        let expected = render_legend_items(&[item.clone()]);
        if !expected.is_empty() && !legend.contains(&expected) {
            emit(format!("V13: legend missing explanation for construct '{item}'"));
        }
    }

    let lower = legend.to_lowercase();
    let has_exact = lower.contains("exact");
    let has_prohibition = lower.contains("don't paraphrase")
        || lower.contains("do not paraphrase")
        || lower.contains("never paraphrase")
        || lower.contains("not paraphrase")
        || lower.contains("or invent")
        || lower.contains("never invent");
    if !has_exact || !has_prohibition {
        emit("V14: per-body legend must carry prohibitive fidelity rules (§12a.2(7))".into());
    }

    res
}

#[derive(Debug, Clone, Default)]
pub struct SessionState {
    pub chunks: Vec<String>,
    pub baseline_legend_items: Vec<String>,
    pub used_rids: HashSet<String>,
}

#[derive(Debug, Clone)]
pub struct SessionAppendResult {
    pub ok: bool,
    pub state: SessionState,
    pub body: String,
    pub legend: String,
    pub legend_addendum: String,
    pub errors: Vec<String>,
}

pub fn create_session_state() -> SessionState {
    SessionState::default()
}

fn collect_rids(chunk: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_verbatim = false;
    for raw in chunk.split('\n') {
        let line = raw.trim();
        if line == ">>>" {
            in_verbatim = true;
            continue;
        }
        if line == "<<<" {
            in_verbatim = false;
            continue;
        }
        if in_verbatim {
            continue;
        }
        for tok in line.split_whitespace() {
            if let Some(rid) = tok.strip_prefix("@rid=") {
                if !rid.is_empty() {
                    out.push(rid.to_lowercase());
                }
            }
        }
    }
    out
}

pub fn append_session_chunk(state: &SessionState, delta_body: &str) -> SessionAppendResult {
    let trimmed = delta_body.trim();
    if trimmed.is_empty() {
        return SessionAppendResult {
            ok: false,
            state: state.clone(),
            body: state.chunks.join("\n"),
            legend: legend_from_items(&state.baseline_legend_items),
            legend_addendum: String::new(),
            errors: vec!["§12b: cannot append empty chunk".into()],
        };
    }

    let mut errors = Vec::new();
    let mut next_rids = state.used_rids.clone();
    for rid in collect_rids(trimmed) {
        if !next_rids.insert(rid.clone()) {
            errors.push(format!("V6/§12b.4: duplicate @rid '{rid}' across maintained session"));
        }
    }
    if !errors.is_empty() {
        return SessionAppendResult {
            ok: false,
            state: state.clone(),
            body: state.chunks.join("\n"),
            legend: legend_from_items(&state.baseline_legend_items),
            legend_addendum: String::new(),
            errors,
        };
    }

    let mut chunks = state.chunks.clone();
    chunks.push(trimmed.to_string());
    let full_body = chunks.join("\n");
    let constructs = select_constructs(&full_body);
    let baseline = if state.chunks.is_empty() {
        constructs.order.clone()
    } else {
        state.baseline_legend_items.clone()
    };
    let base_set: HashSet<&str> = baseline.iter().map(|s| s.as_str()).collect();
    let added: Vec<String> = constructs
        .order
        .into_iter()
        .filter(|item| !base_set.contains(item.as_str()))
        .collect();

    let next_state = SessionState {
        chunks,
        baseline_legend_items: baseline.clone(),
        used_rids: next_rids,
    };

    SessionAppendResult {
        ok: true,
        state: next_state,
        body: full_body,
        legend: legend_from_items(&baseline),
        legend_addendum: render_legend_items(&added),
        errors: Vec::new(),
    }
}

pub fn verify_prefix_stability(previous_body: &str, next_body: &str) -> bool {
    if previous_body.is_empty() || next_body == previous_body {
        return true;
    }
    next_body.starts_with(previous_body) && next_body.as_bytes().get(previous_body.len()) == Some(&b'\n')
}

#[derive(Debug, Clone, Default)]
pub struct AuditProof {
    pub schema: String,
    pub request_id: String,
    pub input_body_sha256: Option<String>,
    pub wire_body_sha256: Option<String>,
    pub cut_map: Option<HashMap<usize, Vec<(usize, usize)>>>,
}

#[derive(Debug, Default)]
pub struct AuditVerifyOptions<'a> {
    pub input_body: Option<&'a str>,
    pub wire_body: Option<&'a str>,
    pub turn_sources: Option<&'a HashMap<usize, String>>,
    pub verified_pairl_body: Option<&'a str>,
}

#[derive(Debug, Default)]
pub struct AuditVerifyResult {
    pub valid: bool,
    pub schema_ok: bool,
    pub input_hash_ok: Option<bool>,
    pub wire_hash_ok: Option<bool>,
    pub cut_map_bounds_ok: Option<bool>,
    pub cut_map_matches_body: Option<bool>,
    pub reconstructed_turns: Option<HashMap<usize, String>>,
    pub errors: Vec<String>,
}

fn extract_quoted_turns(body: &str) -> HashMap<usize, String> {
    let mut out = HashMap::new();
    let mut turn_index = 0usize;
    for raw in body.split('\n') {
        let line = raw.trim();
        if let Some(t) = parse_turn_marker(line) {
            turn_index = t;
            continue;
        }
        if let Some((_, content, trailer)) = parse_req_rpt_line(line) {
            if !has_mode_cond(&trailer) && turn_index > 0 {
                out.insert(turn_index, unquote_value(&content));
            }
        }
    }
    out
}

pub fn verify_audit_proof(proof: &AuditProof, opts: &AuditVerifyOptions<'_>) -> AuditVerifyResult {
    let mut res = AuditVerifyResult::default();
    res.schema_ok = proof.schema == "pairl.audit.v1" && !proof.request_id.is_empty();
    if !res.schema_ok {
        res.errors.push(format!(
            "invalid audit proof schema or missing request_id (got schema={})",
            proof.schema
        ));
    }

    if let (Some(body), Some(expected)) = (opts.input_body, proof.input_body_sha256.as_deref()) {
        let actual = sha256_hex(body.as_bytes());
        let ok = actual == expected.to_lowercase();
        res.input_hash_ok = Some(ok);
        if !ok {
            res.errors.push(format!(
                "input_body_sha256 mismatch (expected {expected}, got {actual})"
            ));
        }
    }

    if let (Some(body), Some(expected)) = (opts.wire_body, proof.wire_body_sha256.as_deref()) {
        let actual = sha256_hex(body.as_bytes());
        let ok = actual == expected.to_lowercase();
        res.wire_hash_ok = Some(ok);
        if !ok {
            res.errors.push(format!(
                "wire_body_sha256 mismatch (expected {expected}, got {actual})"
            ));
        }
    }

    if let (Some(sources), Some(cut_map)) = (opts.turn_sources, proof.cut_map.as_ref()) {
        let mut bounds_ok = true;
        for (&turn, spans) in cut_map {
            let Some(raw) = sources.get(&turn) else {
                bounds_ok = false;
                res.errors.push(format!("cut_map references missing source turn {turn}"));
                continue;
            };
            let len = flatten_turn_text(raw).chars().count();
            let mut prev_end: usize = 0;
            for (idx, &(start, end)) in spans.iter().enumerate() {
                if end < start || end > len || (idx > 0 && start < prev_end) {
                    bounds_ok = false;
                    res.errors.push(format!(
                        "cut_map invalid or overlapping span [{start}, {end}] for turn {turn} (len={len})"
                    ));
                }
                prev_end = end;
            }
        }
        res.cut_map_bounds_ok = Some(bounds_ok);
        if bounds_ok {
            let reconstructed = reconstruct_from_cut_map(sources, cut_map);
            if let Some(vbody) = opts.verified_pairl_body {
                let quoted = extract_quoted_turns(vbody);
                let mut matches = true;
                for (&turn, text) in &reconstructed {
                    if quoted.get(&turn) != Some(text) {
                        matches = false;
                        res.errors.push(format!("cut_map reconstruction mismatch on turn {turn}"));
                    }
                }
                res.cut_map_matches_body = Some(matches);
            }
            res.reconstructed_turns = Some(reconstructed);
        }
    }

    res.valid = res.errors.is_empty();
    res
}

#[derive(Debug, Clone, Default)]
pub struct ContextRegisterView {
    pub active: Vec<Record>,
    pub superseded: Vec<Record>,
    pub superseded_by: HashMap<String, String>,
    pub current_state_view: String,
}

fn parse_msg_or_body(text: &str) -> Message {
    if text.trim_start().starts_with('@') {
        parse(text)
    } else {
        parse_body(text)
    }
}

/// Materialize K1 active `#fact` register and volatile-tail `[PAIRL Current State]` view.
pub fn materialize_context_register(text: &str) -> ContextRegisterView {
    let msg = parse_msg_or_body(text);
    let facts: Vec<Record> = msg.records.into_iter().filter(|r| r.kind == "fact").collect();
    let mut superseded_by: HashMap<String, String> = HashMap::new();
    for f in &facts {
        if let Some(sup) = &f.sup {
            superseded_by.insert(
                sup.to_lowercase(),
                f.rid.clone().unwrap_or_else(|| "(anonymous)".into()),
            );
        }
    }
    let mut active = Vec::new();
    let mut superseded = Vec::new();
    for f in facts {
        if f.rid
            .as_ref()
            .map(|r| superseded_by.contains_key(&r.to_lowercase()))
            .unwrap_or(false)
        {
            superseded.push(f);
        } else {
            active.push(f);
        }
    }
    let current_state_view = if active.is_empty() {
        String::new()
    } else {
        let mut lines = vec!["[PAIRL Current State]".to_string()];
        for r in &active {
            lines.push(serialize_record(r));
        }
        lines.join("\n")
    };
    ContextRegisterView {
        active,
        superseded,
        superseded_by,
        current_state_view,
    }
}

/// Validate K1 Context Register provenance (`@src=`), supersession lineage (`@sup=`),
/// and byte-grounded fact values (V16).
pub fn verify_context_register(text: &str, strict: bool) -> ValidationResult {
    let msg = parse_msg_or_body(text);
    let mut res = ValidationResult::default();
    let mut by_rid: HashMap<String, (&Record, usize)> = HashMap::new();
    for (idx, rec) in msg.records.iter().enumerate() {
        if let Some(rid) = &rec.rid {
            by_rid.insert(rid.to_lowercase(), (rec, idx));
        }
    }

    let mut sup_of: HashMap<String, String> = HashMap::new();

    for (idx, rec) in msg.records.iter().enumerate() {
        if let Some(src) = &rec.src {
            match by_rid.get(&src.to_lowercase()) {
                None => res
                    .errors
                    .push(format!("V16: @src={src} references undeclared @rid: {}", rec.raw)),
                Some(&(trec, _)) => {
                    if !matches!(trec.kind.as_str(), "req" | "rpt" | "evid" | "ref") {
                        res.errors.push(format!(
                            "V16: @src={src} must point to #req/#rpt/#evid/#ref (got #{}): {}",
                            trec.kind, rec.raw
                        ));
                    } else if matches!(trec.kind.as_str(), "req" | "rpt" | "evid") {
                        let key = if trec.kind == "evid" { "claim" } else { "content" };
                        let src_norm = flatten_turn_text(trec.get(key).unwrap_or("")).to_lowercase();
                        for (k, v) in &rec.kv {
                            let val_norm = flatten_turn_text(v).to_lowercase();
                            if !val_norm.is_empty() && !src_norm.contains(&val_norm) {
                                let m = format!(
                                    "V16: #{} {k}={v:?} not verbatim in @src={src}: {}",
                                    rec.kind, rec.raw
                                );
                                if strict {
                                    res.errors.push(m);
                                } else {
                                    res.warnings.push(m);
                                }
                            }
                        }
                    }
                }
            }
        }

        if let Some(sup) = &rec.sup {
            let sup_low = sup.to_lowercase();
            if rec.rid.as_deref().map(|r| r.to_lowercase()) == Some(sup_low.clone()) {
                res.errors.push(format!("V16: self-supersession @sup={sup}: {}", rec.raw));
            } else {
                match by_rid.get(&sup_low) {
                    None => res
                        .errors
                        .push(format!("V16: @sup={sup} references undeclared @rid: {}", rec.raw)),
                    Some(&(trec, tidx)) => {
                        if trec.kind != "fact" {
                            res.errors.push(format!(
                                "V16: @sup={sup} must reference a #fact record (got #{}): {}",
                                trec.kind, rec.raw
                            ));
                        } else if tidx >= idx {
                            res.errors.push(format!(
                                "V16: @sup={sup} must reference an earlier #fact record: {}",
                                rec.raw
                            ));
                        } else if let Some(rid) = &rec.rid {
                            sup_of.insert(rid.to_lowercase(), sup_low);
                        }
                    }
                }
            }
        }
    }

    let mut state: HashMap<String, u8> = HashMap::new();
    for start in sup_of.keys() {
        if state.get(start) == Some(&2) {
            continue;
        }
        let mut path: Vec<String> = Vec::new();
        let mut cur: Option<&str> = Some(start.as_str());
        while let Some(node) = cur {
            if !sup_of.contains_key(node) {
                break;
            }
            match state.get(node).copied().unwrap_or(0) {
                1 => {
                    res.errors
                        .push(format!("V16: cycle in @sup supersession chain involving {node}"));
                    break;
                }
                2 => break,
                _ => {
                    state.insert(node.to_string(), 1);
                    path.push(node.to_string());
                    cur = sup_of.get(node).map(|s| s.as_str());
                }
            }
        }
        for node in path {
            state.insert(node, 2);
        }
    }

    res
}
