//! PAIRL v1.6 parser, validator (rules V1–V12), and canonicalizer/SHA-256 hasher, standard library only.
//!
//! Parses a PAIRL message (headers + body records) into an AST — including v1.3
//! turn markers, v1.4 short references, and v1.5 columnar record blocks — checks
//! the conformance rules, and produces canonical SHA-256 hashes (SPEC §9).

use std::collections::HashMap;

pub mod v16;
pub use v16::*;

pub const SPEC_VERSION: &str = "1.6";

const COLUMNAR_FORBIDDEN: [&str; 2] = ["fact", "ref"];
const HEADER_ORDER: [&str; 11] = [
    "v", "id", "mid", "sid", "ts", "root", "p", "parent", "deps", "budget", "limit",
];
const INTENT_ARG_ORDER: [&str; 7] = ["t", "s", "l", "m", "a", "u", "fmt"];

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// A single body record (or a columnar row expanded to a record).
#[derive(Debug, Clone, Default)]
pub struct Record {
    pub kind: String,
    pub name: Option<String>,
    pub kv: Vec<(String, String)>,
    pub rid: Option<String>,
    pub m: Option<String>,
    /// K1 provenance tag (`@src=<rid>`): record RID that grounds this fact.
    pub src: Option<String>,
    /// K1 supersession tag (`@sup=<old_rid>`): earlier `#fact` RID superseded by this fact.
    pub sup: Option<String>,
    pub raw: String,
    pub from_columnar: bool,
    pub role: Option<String>,
    pub parent: Option<String>,
    /// Positional payload for records with no key=value body, e.g. #s <phase>:<progress>.
    pub arg: Option<String>,
}

impl Record {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.kv.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }
    pub fn has(&self, key: &str) -> bool {
        self.kv.iter().any(|(k, _)| k == key)
    }
}

#[derive(Debug, Clone, Default)]
pub struct ColumnarBlock {
    pub rtype: String,
    pub columns: Vec<String>,
    /// Each row: list of (value, was_quoted).
    pub rows: Vec<Vec<(String, bool)>>,
}

#[derive(Debug, Clone, Default)]
pub struct Message {
    pub headers: Vec<(String, String)>,
    pub records: Vec<Record>,
    pub blocks: Vec<ColumnarBlock>,
    pub errors: Vec<String>,
}

impl Message {
    pub fn header(&self, key: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }
    pub fn has_header(&self, key: &str) -> bool {
        self.headers.iter().any(|(k, _)| k == key)
    }
}

#[derive(Debug, Default)]
pub struct ValidationResult {
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

impl ValidationResult {
    pub fn valid(&self) -> bool {
        self.errors.is_empty()
    }
}

/// Tokenize a whitespace-separated row into (value, was_quoted) fields.
/// A double-quoted field (with `\"` escaping) is one field and may hold spaces.
pub fn split_fields(s: &str) -> Vec<(String, bool)> {
    let chars: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    let n = chars.len();
    while i < n {
        if chars[i] == ' ' {
            i += 1;
            continue;
        }
        if chars[i] == '"' {
            i += 1;
            let mut buf = String::new();
            while i < n {
                if chars[i] == '\\' && i + 1 < n && chars[i + 1] == '"' {
                    buf.push('"');
                    i += 2;
                    continue;
                }
                if chars[i] == '"' {
                    i += 1;
                    break;
                }
                buf.push(chars[i]);
                i += 1;
            }
            out.push((buf, true));
        } else {
            let start = i;
            while i < n && chars[i] != ' ' {
                i += 1;
            }
            out.push((chars[start..i].iter().collect(), false));
        }
    }
    out
}

fn parse_kvpairs(s: &str) -> Vec<(String, String)> {
    let chars: Vec<char> = s.chars().collect();
    let mut kv = Vec::new();
    let mut i = 0;
    let n = chars.len();
    while i < n {
        if chars[i] == ' ' || chars[i] == ',' {
            i += 1;
            continue;
        }
        let kstart = i;
        while i < n && chars[i] != '=' && chars[i] != ' ' && chars[i] != ',' {
            i += 1;
        }
        let key: String = chars[kstart..i].iter().collect();
        if i >= n || chars[i] != '=' {
            continue;
        }
        i += 1; // skip '='
        let val: String = if i < n && chars[i] == '"' {
            i += 1;
            let mut buf = String::new();
            while i < n {
                if chars[i] == '\\' && i + 1 < n && chars[i + 1] == '"' {
                    buf.push('"');
                    i += 2;
                    continue;
                }
                if chars[i] == '"' {
                    i += 1;
                    break;
                }
                buf.push(chars[i]);
                i += 1;
            }
            buf
        } else {
            let vstart = i;
            while i < n && chars[i] != ' ' && chars[i] != ',' {
                i += 1;
            }
            chars[vstart..i].iter().collect()
        };
        kv.push((key, val));
    }
    kv
}

/// Slice off trailing `@m=`/`@rid=`/`@src=`/`@sup=` tags without disturbing the prefix.
fn strip_trailing_tags(
    line: &str,
) -> (String, Option<String>, Option<String>, Option<String>, Option<String>) {
    let mut s = line.trim_end().to_string();
    let mut m = None;
    let mut rid = None;
    let mut src = None;
    let mut sup = None;
    loop {
        let trimmed = s.trim_end();
        if let Some(pos) = trimmed.rfind(char::is_whitespace) {
            let last = &trimmed[pos + 1..];
            if let Some(v) = last.strip_prefix("@rid=") {
                rid = Some(v.to_string());
                s = trimmed[..pos].to_string();
                continue;
            }
            if let Some(v) = last.strip_prefix("@m=") {
                m = Some(v.to_string());
                s = trimmed[..pos].to_string();
                continue;
            }
            if let Some(v) = last.strip_prefix("@src=") {
                src = Some(v.to_string());
                s = trimmed[..pos].to_string();
                continue;
            }
            if let Some(v) = last.strip_prefix("@sup=") {
                sup = Some(v.to_string());
                s = trimmed[..pos].to_string();
                continue;
            }
        }
        break;
    }
    (s.trim_end().to_string(), m, rid, src, sup)
}

fn columnar_header(line: &str) -> Option<(String, Vec<String>)> {
    if !line.starts_with('#') || !line.ends_with(']') {
        return None;
    }
    let open = line.find('[')?;
    let ident = &line[1..open];
    if ident.is_empty() || !ident.chars().next().unwrap().is_ascii_lowercase() {
        return None;
    }
    if !ident.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
        return None;
    }
    let cols_str = &line[open + 1..line.len() - 1];
    let cols: Vec<String> = cols_str.split(',').map(|c| c.trim().to_string()).collect();
    Some((ident.to_string(), cols))
}

fn is_compact_marker(line: &str) -> Option<(char, String)> {
    let b = line.as_bytes();
    if b.len() < 3 || b[0] != b'#' {
        return None;
    }
    let role = b[1] as char;
    if !matches!(role, 'u' | 'a' | 's') {
        return None;
    }
    let num = &line[2..];
    if num.is_empty() || num.len() > 7 || !num.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some((role, num.to_string()))
}

fn parse_body_lines(body_part: &str, msg: &mut Message) {
    let lines: Vec<&str> = body_part.lines().collect();
    let mut i = 0;
    let mut in_verbatim = false;
    while i < lines.len() {
        let line = lines[i].trim();
        if line == ">>>" {
            in_verbatim = true;
            i += 1;
            continue;
        }
        if line == "<<<" {
            in_verbatim = false;
            i += 1;
            continue;
        }
        if in_verbatim || line.is_empty() || line == "---" || line == "--- recent ---" {
            i += 1;
            continue;
        }
        if let Some((rtype, columns)) = columnar_header(line) {
            let mut block = ColumnarBlock {
                rtype: rtype.clone(),
                columns: columns.clone(),
                rows: Vec::new(),
            };
            i += 1;
            while i < lines.len() {
                let row = lines[i].trim();
                if row.is_empty()
                    || row.starts_with('#')
                    || row == "---"
                    || row == "--- recent ---"
                    || row == ">>>"
                    || row == "<<<"
                {
                    break;
                }
                let (body, m, rid, src, sup) = strip_trailing_tags(row);
                let cells = split_fields(&body);
                let mut rec = Record {
                    kind: rtype.clone(),
                    name: Some(rtype.clone()),
                    from_columnar: true,
                    raw: lines[i].to_string(),
                    m,
                    rid,
                    src,
                    sup,
                    ..Default::default()
                };
                for (idx, col) in columns.iter().enumerate() {
                    if let Some((val, _)) = cells.get(idx) {
                        rec.kv.push((col.clone(), val.clone()));
                    }
                }
                block.rows.push(cells);
                msg.records.push(rec);
                i += 1;
            }
            msg.blocks.push(block);
            continue;
        }
        msg.records.push(parse_record(line));
        i += 1;
    }
}

/// Parse a body-only PAIRL payload (without `@v`/`@id`/`@ts` message headers).
pub fn parse_body(body_text: &str) -> Message {
    let mut msg = Message::default();
    parse_body_lines(body_text, &mut msg);
    msg
}

/// Parse a PAIRL message into a `Message` AST.
pub fn parse(text: &str) -> Message {
    let mut msg = Message::default();
    let trimmed = text.trim_matches('\n');
    let (header_part, body_part) = match trimmed.split_once("\n\n") {
        Some((h, b)) => (h, b),
        None => {
            msg.errors
                .push("message must have a header block and a body separated by a blank line".into());
            if trimmed.trim_start().starts_with('@') {
                (trimmed, "")
            } else {
                ("", trimmed)
            }
        }
    };

    for raw in header_part.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if !line.starts_with('@') {
            msg.errors.push(format!("invalid header line (must start with @): {line}"));
            continue;
        }
        let rest = &line[1..];
        if let Some(sp) = rest.find(char::is_whitespace) {
            let key = rest[..sp].to_string();
            let val = rest[sp..].trim().to_string();
            msg.headers.push((key, val));
        } else {
            msg.errors.push(format!("malformed header: {line}"));
        }
    }

    parse_body_lines(body_part, &mut msg);
    msg
}

fn parse_record(line: &str) -> Record {
    if let Some((role, num)) = is_compact_marker(line) {
        return Record {
            kind: "marker".into(),
            name: Some(format!("{role}{num}")),
            role: Some(role.to_string()),
            raw: line.to_string(),
            ..Default::default()
        };
    }
    if let Some(rest) = line.strip_prefix("#msg ") {
        let toks: Vec<&str> = rest.split_whitespace().collect();
        let id = toks.first().copied().unwrap_or("");
        let mut role = None;
        let mut parent = None;
        for t in &toks[1.min(toks.len())..] {
            if let Some(v) = t.strip_prefix("r=") {
                role = Some(v.to_string());
            } else if let Some(v) = t.strip_prefix("parent=") {
                parent = Some(v.to_string());
            }
        }
        return Record {
            kind: "marker".into(),
            name: Some(id.to_string()),
            role,
            parent,
            raw: line.to_string(),
            ..Default::default()
        };
    }

    let (body, m, rid, src, sup) = strip_trailing_tags(line);

    if let Some(rest) = body.strip_prefix('#') {
        let split = rest.find(char::is_whitespace);
        let (tag, kvstr) = match split {
            Some(p) => (&rest[..p], &rest[p..]),
            None => (rest, ""),
        };
        if !tag.is_empty() && tag.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
            if tag == "s" {
                // #s carries a positional <phase>:<progress> payload, not key=value (§7.5)
                let arg = kvstr.trim();
                return Record {
                    kind: "s".into(),
                    name: Some("s".into()),
                    arg: (!arg.is_empty()).then(|| arg.to_string()),
                    rid,
                    m,
                    src,
                    sup,
                    raw: line.to_string(),
                    ..Default::default()
                };
            }
            return Record {
                kind: tag.to_string(),
                name: Some(tag.to_string()),
                kv: parse_kvpairs(kvstr),
                rid,
                m,
                src,
                sup,
                raw: line.to_string(),
                ..Default::default()
            };
        }
    }

    // intent: name{params}
    if let Some(open) = body.find('{') {
        if body.ends_with('}') {
            let name = body[..open].to_string();
            let params = parse_kvpairs(&body[open + 1..body.len() - 1]);
            return Record {
                kind: "intent".into(),
                name: Some(name),
                kv: params,
                rid,
                m,
                src,
                sup,
                raw: line.to_string(),
                ..Default::default()
            };
        }
    }
    if !body.is_empty() && !body.starts_with('#') {
        return Record {
            kind: "intent".into(),
            name: Some(body.clone()),
            rid,
            m,
            src,
            sup,
            raw: line.to_string(),
            ..Default::default()
        };
    }

    Record {
        kind: "unknown".into(),
        raw: line.to_string(),
        rid,
        m,
        src,
        sup,
        ..Default::default()
    }
}

/// Check whether `s` contains a run of ≥`min_len` consecutive hex digits.
/// Mirrors the Python/TypeScript regex `[a-fA-F0-9]{12,}`.
fn contains_hex_run(s: &str, min_len: usize) -> bool {
    let mut run = 0usize;
    for c in s.chars() {
        if c.is_ascii_hexdigit() {
            run += 1;
            if run >= min_len {
                return true;
            }
        } else {
            run = 0;
        }
    }
    false
}

fn is_valid_ref(v: &str) -> bool {
    if !v.starts_with("ref:") || v.contains(' ') {
        return false;
    }
    let main = v.split('#').next().unwrap_or(v);
    let parts: Vec<&str> = main.split(':').collect();
    if parts.len() < 3 {
        return false;
    }
    // ns must be non-empty alnum/_/-
    !parts[1].is_empty()
        && parts[1].chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        && parts[2..].iter().all(|p| !p.is_empty())
}

fn is_sloc_ref(v: &str) -> bool {
    let mut it = v.chars();
    if it.next() != Some('@') {
        return false;
    }
    let rest: String = it.collect();
    let (id, frag) = match rest.split_once('#') {
        Some((a, b)) => (a, Some(b)),
        None => (rest.as_str(), None),
    };
    if id.is_empty() || id.len() > 8 || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
        return false;
    }
    if let Some(f) = frag {
        if f.is_empty() || f.len() > 8 || !f.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
            return false;
        }
    }
    true
}

fn is_bare_dep(v: &str) -> bool {
    let (id, frag) = match v.split_once('#') {
        Some((a, b)) => (a, Some(b)),
        None => (v, None),
    };
    if id.is_empty() || id.len() > 8 || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
        return false;
    }
    if let Some(f) = frag {
        if f.is_empty() || !f.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
            return false;
        }
    }
    true
}

fn parse_budget(b: &str) -> Option<(f64, String)> {
    let split = b.find(|c: char| c.is_ascii_alphabetic())?;
    let (num, unit) = b.split_at(split);
    let val: f64 = num.parse().ok()?;
    if unit.is_empty() || unit.len() > 16 || !unit.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    Some((val, unit.to_string()))
}

fn col_key_ok(c: &str) -> bool {
    !c.is_empty()
        && c.chars().next().unwrap().is_ascii_lowercase()
        && c.chars().all(|x| x.is_ascii_lowercase() || x.is_ascii_digit() || x == '_')
}

fn is_atom_ok(v: &str) -> bool {
    !v.is_empty()
        && v.bytes().all(|b| {
            b.is_ascii_alphanumeric()
                || matches!(b, b':' | b'.' | b'_' | b'/' | b'@' | b'+' | b'-')
        })
}

fn fmt_value(v: &str) -> String {
    if is_atom_ok(v) {
        v.to_string()
    } else {
        format!("\"{}\"", v.replace('"', "\\\""))
    }
}

/// Serialize a single `Record` to canonical PAIRL text (SPEC §9.3–§9.4).
pub fn serialize_record(r: &Record) -> String {
    if r.kind == "marker" {
        let name = r.name.as_deref().unwrap_or("");
        if let Some(parent) = &r.parent {
            let role = r.role.as_deref().unwrap_or("");
            return format!("#msg {name} r={role} parent={parent}");
        }
        return format!("#{name}");
    }

    let head = if r.kind == "intent" {
        let name = r.name.as_deref().unwrap_or("");
        let mut ordered: Vec<&(String, String)> = Vec::new();
        for k in INTENT_ARG_ORDER {
            if let Some(pair) = r.kv.iter().find(|(key, _)| key.as_str() == k) {
                ordered.push(pair);
            }
        }
        let mut extra: Vec<&(String, String)> = r
            .kv
            .iter()
            .filter(|(key, _)| !INTENT_ARG_ORDER.contains(&key.as_str()))
            .collect();
        extra.sort_by(|a, b| a.0.cmp(&b.0));
        ordered.extend(extra);
        let params: Vec<String> = ordered
            .into_iter()
            .map(|(k, v)| format!("{k}={}", fmt_value(v)))
            .collect();
        format!("{name}{{{}}}", params.join(","))
    } else if r.kind == "s" {
        match &r.arg {
            Some(a) if !a.is_empty() => format!("#s {a}"),
            _ => "#s".to_string(),
        }
    } else {
        let name = r.name.as_deref().unwrap_or(&r.kind);
        if r.kv.is_empty() {
            format!("#{name}")
        } else {
            let pairs: Vec<String> = r
                .kv
                .iter()
                .map(|(k, v)| format!("{k}={}", fmt_value(v)))
                .collect();
            format!("#{name} {}", pairs.join(" "))
        }
    };

    let mut out = head;
    if let Some(m) = &r.m {
        out.push_str(" @m=");
        out.push_str(m);
    }
    if let Some(rid) = &r.rid {
        out.push_str(" @rid=");
        out.push_str(rid);
    }
    if let Some(src) = &r.src {
        out.push_str(" @src=");
        out.push_str(src);
    }
    if let Some(sup) = &r.sup {
        out.push_str(" @sup=");
        out.push_str(sup);
    }
    out
}

/// Produce canonical PAIRL text (SPEC §9). With `for_hash`, `@hash` is omitted (§9.6).
pub fn canonicalize(msg: &Message, for_hash: bool) -> String {
    let mut lines: Vec<String> = Vec::new();
    for k in HEADER_ORDER {
        if let Some(v) = msg.header(k) {
            lines.push(format!("@{k} {v}"));
        }
    }
    let mut extra: Vec<(&str, &str)> = msg
        .headers
        .iter()
        .filter(|(k, _)| !HEADER_ORDER.contains(&k.as_str()) && k.as_str() != "hash")
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    extra.sort_by(|a, b| a.0.cmp(b.0));
    for (k, v) in extra {
        lines.push(format!("@{k} {v}"));
    }
    if !for_hash {
        if let Some(v) = msg.header("hash") {
            lines.push(format!("@hash {v}"));
        }
    }
    lines.push(String::new());
    for r in &msg.records {
        lines.push(serialize_record(r));
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// Compute the lowercase hex SHA-256 digest of arbitrary bytes (FIPS 180-4, std only).
pub fn sha256_hex(data: &[u8]) -> String {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(data.len() + 72);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0x00);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[4 * i],
                chunk[4 * i + 1],
                chunk[4 * i + 2],
                chunk[4 * i + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = String::with_capacity(64);
    for word in &h {
        out.push_str(&format!("{:08x}", word));
    }
    out
}

/// Compute the canonical SHA-256 hex digest of a message (SPEC §9.6).
pub fn compute_hash(msg: &Message) -> String {
    sha256_hex(canonicalize(msg, true).as_bytes())
}

/// Compute the `@hash` reference value `ref:hash:sha256:<hex>` (SPEC §9.6).
pub fn hash_ref(msg: &Message) -> String {
    format!("ref:hash:sha256:{}", compute_hash(msg))
}

/// Validate a parsed message against rules V1–V12.
pub fn validate(msg: &Message, strict: bool) -> ValidationResult {
    let mut r = ValidationResult::default();
    r.errors.extend(msg.errors.iter().cloned());

    // Required headers
    for h in ["v", "ts"] {
        if !msg.has_header(h) {
            r.errors.push(format!("missing required header: @{h}"));
        }
    }
    if !msg.has_header("id") && !msg.has_header("mid") {
        r.errors.push("missing required header: @id (or legacy @mid)".into());
    }

    let has_rule = |name: &str| {
        msg.records
            .iter()
            .any(|rec| rec.kind == "rule" && rec.get(name) == Some("true"))
    };
    let emit = |r: &mut ValidationResult, as_err: bool, msg: String| {
        if as_err {
            r.errors.push(msg)
        } else {
            r.warnings.push(msg)
        }
    };

    // V1 — no new facts in intents (policy/heuristic)
    let enforce_v1 = strict && has_rule("no_new_facts");
    for rec in &msg.records {
        if rec.kind != "intent" {
            continue;
        }
        for (k, v) in &rec.kv {
            if v.contains("http://") || v.contains("https://") {
                emit(&mut r, enforce_v1, format!("V1: intent param '{k}' has a URL (move to #ref): {v}"));
            } else if contains_hex_run(v, 12)
            {
                emit(&mut r, enforce_v1, format!("V1: intent param '{k}' looks like a hash (move to #ref): {v}"));
            } else if k != "l" && k != "m" && v.chars().any(|c| c.is_ascii_digit()) {
                emit(&mut r, enforce_v1, format!("V1: intent param '{k}' has a number (consider #fact): {k}={v}"));
            }
        }
    }

    // V2 — evidence completeness
    for rec in &msg.records {
        if rec.kind != "evid" {
            continue;
        }
        let missing: Vec<&str> = ["claim", "src", "conf"].into_iter().filter(|k| !rec.has(k)).collect();
        if !missing.is_empty() {
            r.errors.push(format!("V2: #evid missing {}: {}", missing.join(", "), rec.raw));
            continue;
        }
        match rec.get("conf").unwrap().parse::<f64>() {
            Ok(c) if !(0.0..=1.0).contains(&c) => {
                r.errors.push(format!("V2: #evid conf must be in [0,1]: {}", rec.raw))
            }
            Err(_) => r.errors.push(format!("V2: #evid conf is not a number: {}", rec.raw)),
            _ => {}
        }
    }

    // V3 — ref format
    for rec in &msg.records {
        if rec.kind == "ref" {
            for (_, v) in &rec.kv {
                if !(is_valid_ref(v) || is_sloc_ref(v)) {
                    r.errors.push(format!("V3: invalid ref format: {v}"));
                }
            }
        }
    }
    if let Some(deps) = msg.header("deps") {
        for d in deps.split(',') {
            let d = d.trim();
            if d.is_empty() || !(is_valid_ref(d) || is_sloc_ref(d) || is_bare_dep(d)) {
                r.errors.push(format!("V3: invalid @deps entry: {d:?}"));
            }
        }
    }
    for k in ["p", "root", "parent"] {
        if let Some(v) = msg.header(k) {
            if (v.starts_with("ref:") && !is_valid_ref(v))
                || (v.starts_with('@') && !is_sloc_ref(v))
                || v.contains(' ')
            {
                r.errors.push(format!("V3: invalid ref in @{k}: {v}"));
            }
        }
    }

    // V5 — canonicalization safety (@hash verification)
    if let Some(h) = msg.header("hash") {
        let expected = hash_ref(msg);
        let prefix = "ref:hash:sha256:";
        if !h.starts_with(prefix) {
            r.errors.push(format!(
                "V5: unsupported or malformed @hash (expected {expected}, got {h})"
            ));
        } else if h[prefix.len()..].to_lowercase() != expected[prefix.len()..] {
            r.errors.push(format!("V5: @hash mismatch (expected {expected}, got {h})"));
        }
    }

    // V6 — RID uniqueness
    let mut seen: Vec<String> = Vec::new();
    for rec in &msg.records {
        if let Some(rid) = &rec.rid {
            let low = rid.to_lowercase();
            if seen.contains(&low) {
                r.errors.push(format!("V6: duplicate @rid: {rid}"));
            }
            seen.push(low);
        }
    }

    // V7 — circular dependency detection (single-message self-reference)
    let msg_id = msg.header("id");
    let msg_mid = msg.header("mid");
    let targets_self = |ref_val: &str| -> bool {
        let base = ref_val.split('#').next().unwrap_or(ref_val);
        if let Some(id) = msg_id {
            if base == id || (base.starts_with('@') && &base[1..] == id) {
                return true;
            }
        }
        if let Some(mid) = msg_mid {
            if base == mid {
                return true;
            }
        }
        false
    };
    if msg_id.is_some() || msg_mid.is_some() {
        for k in ["p", "parent"] {
            if let Some(v) = msg.header(k) {
                if targets_self(v) {
                    emit(&mut r, strict, format!("V7: circular self-reference in @{k}: {v}"));
                }
            }
        }
        if let Some(deps) = msg.header("deps") {
            for d in deps.split(',') {
                let d = d.trim();
                if !d.is_empty() && targets_self(d) {
                    emit(&mut r, strict, format!("V7: circular self-reference in @deps: {d}"));
                }
            }
        }
    }

    // V8 — budget compliance
    if let Some(b) = msg.header("budget") {
        match parse_budget(b) {
            None => r.errors.push(format!("V8: invalid @budget format: {b}")),
            Some((limit, cur)) => {
                let mut total = 0.0;
                for rec in &msg.records {
                    if rec.kind == "cost" && rec.get("cur") == Some(cur.as_str()) {
                        if let Some(v) = rec.get("val").and_then(|x| x.parse::<f64>().ok()) {
                            total += v;
                        }
                    }
                }
                if total > limit {
                    r.errors.push(format!("V8: total cost {total} {cur} exceeds budget {limit} {cur}"));
                }
            }
        }
    }

    // V9 — tool chain integrity
    let call_rids: Vec<String> = msg
        .records
        .iter()
        .filter(|rec| rec.kind == "call")
        .filter_map(|rec| rec.rid.as_ref().map(|s| s.to_lowercase()))
        .collect();
    for rec in &msg.records {
        match rec.kind.as_str() {
            "call" if !rec.has("tool") => r.errors.push(format!("V9: #call missing 'tool': {}", rec.raw)),
            "ret" => {
                match rec.get("call") {
                    None => r.errors.push(format!("V9: #ret missing 'call': {}", rec.raw)),
                    Some(c) if !call_rids.contains(&c.to_lowercase()) => {
                        emit(&mut r, strict, format!("V9: #ret references unknown call '{c}': {}", rec.raw))
                    }
                    _ => {}
                }
                match rec.get("status") {
                    None => r.errors.push(format!("V9: #ret missing 'status': {}", rec.raw)),
                    Some(s) if s != "ok" && s != "err" => {
                        r.errors.push(format!("V9: #ret status must be ok|err: {}", rec.raw))
                    }
                    _ => {}
                }
            }
            "think" if !rec.has("summary") => r.errors.push(format!("V9: #think missing 'summary': {}", rec.raw)),
            "edit" => {
                if !rec.has("file") {
                    r.errors.push(format!("V9: #edit missing 'file': {}", rec.raw));
                }
                let ok = rec
                    .get("changes")
                    .and_then(|c| c.parse::<i64>().ok())
                    .map(|n| n >= 1)
                    .unwrap_or(false);
                if !ok {
                    r.errors.push(format!("V9: #edit 'changes' must be a positive integer: {}", rec.raw));
                }
            }
            _ => {}
        }
    }

    // V10 — state token validity
    let mut state_count = 0usize;
    for rec in &msg.records {
        if rec.kind != "s" {
            continue;
        }
        state_count += 1;
        let empty = rec.arg.as_deref().map(|a| a.trim().is_empty()).unwrap_or(true);
        if empty {
            emit(&mut r, strict, format!("V10: #s missing state value: {}", rec.raw));
        }
    }
    if state_count > 1 {
        r.warnings.push(format!(
            "V10: multiple #s records ({state_count}); only the last is meaningful"
        ));
    }

    // V11 — turn marker integrity
    let mut ids: Vec<String> = Vec::new();
    let mut refs: Vec<(String, &str)> = Vec::new();
    let mut parent_of: HashMap<String, String> = HashMap::new();
    for rec in &msg.records {
        if rec.kind == "marker" {
            if let Some(name) = &rec.name {
                if ids.contains(name) {
                    r.errors.push(format!("V11: duplicate turn marker {name}"));
                }
                ids.push(name.clone());
            }
            if let Some(p) = &rec.parent {
                if p != "-" {
                    refs.push((p.clone(), "parent"));
                    if let Some(name) = &rec.name {
                        parent_of.insert(name.clone(), p.clone());
                    }
                }
            }
        }
        if let Some(m) = &rec.m {
            refs.push((m.clone(), "@m"));
        }
    }
    if !ids.is_empty() {
        for (id, kind) in &refs {
            if !ids.contains(id) {
                r.errors.push(format!("V11: {kind}={id} references undeclared turn marker"));
            }
        }
    }
    let mut cycle_state: HashMap<String, u8> = HashMap::new(); // 1 = visiting, 2 = done
    for start in parent_of.keys() {
        if cycle_state.get(start) == Some(&2) {
            continue;
        }
        let mut path: Vec<String> = Vec::new();
        let mut cur: Option<&str> = Some(start.as_str());
        while let Some(node) = cur {
            if !parent_of.contains_key(node) {
                break;
            }
            match cycle_state.get(node).copied().unwrap_or(0) {
                1 => {
                    r.errors.push(format!(
                        "V11: cycle in turn marker parent chain (cf. V7): {node}"
                    ));
                    break;
                }
                2 => break,
                _ => {
                    cycle_state.insert(node.to_string(), 1);
                    path.push(node.to_string());
                    cur = parent_of.get(node).map(|s| s.as_str());
                }
            }
        }
        for node in path {
            cycle_state.insert(node, 2);
        }
    }

    // V12 — columnar block integrity
    for blk in &msg.blocks {
        let label = format!("#{}[{}]", blk.rtype, blk.columns.join(","));
        if COLUMNAR_FORBIDDEN.contains(&blk.rtype.as_str()) {
            r.errors.push(format!("V12: columnar form not allowed for #{} (key is data): {label}", blk.rtype));
        }
        if blk.columns.is_empty() || blk.columns.iter().any(|c| !col_key_ok(c)) {
            r.errors.push(format!("V12: malformed column list: {label}"));
            continue;
        }
        let mut uniq = blk.columns.clone();
        uniq.sort();
        uniq.dedup();
        if uniq.len() != blk.columns.len() {
            r.errors.push(format!("V12: duplicate column key in {label}"));
        }
        if blk.rows.is_empty() {
            r.warnings.push(format!("V12: columnar block has no rows: {label}"));
        }
        for row in &blk.rows {
            if row.len() != blk.columns.len() {
                r.errors.push(format!(
                    "V12: row has {} field(s), expected {} for {label}",
                    row.len(),
                    blk.columns.len()
                ));
            }
        }
    }

    r
}

/// Validate a body-only PAIRL string (without `@v`/`@id`/`@ts` message headers).
pub fn validate_body(body: &str, strict: bool, enforce_v1: bool) -> ValidationResult {
    if body.trim().is_empty() {
        return ValidationResult {
            errors: vec!["empty body".into()],
            warnings: Vec::new(),
        };
    }
    let msg = parse_body(body);
    let synthetic = Message {
        headers: vec![
            ("v".into(), "1".into()),
            ("id".into(), "body".into()),
            ("ts".into(), "1970-01-01T00:00:00Z".into()),
        ],
        records: msg.records.clone(),
        blocks: msg.blocks.clone(),
        errors: msg.errors.clone(),
    };
    let mut res = validate(&synthetic, strict);
    if enforce_v1 {
        for rec in &msg.records {
            if rec.kind != "intent" {
                continue;
            }
            for (k, v) in &rec.kv {
                if v.contains("http://") || v.contains("https://") {
                    let err = format!("V1: intent param '{k}' has a URL (move to #ref): {v}");
                    if !res.errors.contains(&err) {
                        res.errors.push(err);
                    }
                } else if contains_hex_run(v, 12) {
                    let err = format!("V1: intent param '{k}' looks like a hash (move to #ref): {v}");
                    if !res.errors.contains(&err) {
                        res.errors.push(err);
                    }
                } else if k != "l" && k != "m" && v.chars().any(|c| c.is_ascii_digit()) {
                    let err = format!("V1: intent param '{k}' has a number (consider #fact): {k}={v}");
                    if !res.errors.contains(&err) {
                        res.errors.push(err);
                    }
                }
            }
        }
    }
    for rec in &msg.records {
        if rec.kind == "unknown" {
            res.errors.push(format!("unknown record type: {}", rec.raw));
        }
    }
    res
}
