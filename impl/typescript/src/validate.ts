/** PAIRL v1.6 validation rules (V1–V12). */

import { hashRef } from "./canonical.js";
import { COLUMNAR_FORBIDDEN, type Message, type PairlRecord } from "./model.js";
import { parseBody } from "./parser.js";

const REF = /^ref:[A-Za-z0-9_-]+:[^\s]+$/;
const SLOC = /^@[A-Za-z0-9]{1,8}(?:#[A-Za-z0-9_-]{1,8})?$/;
const BARE_DEP = /^[A-Za-z0-9]{1,8}(?:#[A-Za-z0-9_-]{1,8})?$/;
const BUDGET = /^([0-9]+(?:\.[0-9]+)?)([A-Za-z]{1,16})$/;
const COL_KEY = /^[a-z][a-z0-9_]*$/;
const NUMERIC_INTENT_KEYS = new Set(["l", "m"]);

export interface Result {
  valid: boolean;
  errors: string[];
  warnings: string[];
}

export interface ValidateBodyOptions {
  strict?: boolean;
  /** Enforce V1 (no digits/URLs in non-standard intent params) even without `#rule no_new_facts=true`. */
  enforceV1?: boolean;
  /** Reject unrecognized non-empty record lines (default: true). */
  rejectUnknown?: boolean;
}

export function isValidRef(v: string): boolean {
  if (!v.startsWith("ref:") || v.includes(" ")) return false;
  const main = v.split("#")[0];
  return main.split(":").length >= 3 && REF.test(main);
}
export function isSlocRef(v: string): boolean {
  return SLOC.test(v);
}

export function validate(msg: Message, strict = false): Result {
  const errors: string[] = [...msg.errors];
  const warnings: string[] = [];
  const emit = (asErr: boolean, m: string) => (asErr ? errors : warnings).push(m);

  for (const h of ["v", "ts"]) if (!(h in msg.headers)) errors.push(`missing required header: @${h}`);
  if (!("id" in msg.headers) && !("mid" in msg.headers))
    errors.push("missing required header: @id (or legacy @mid)");

  const hasRule = (name: string) =>
    msg.records.some((r) => r.kind === "rule" && r.kv[name] === "true");

  // V1 — no new facts in intents (policy/heuristic)
  const enforceV1 = strict && hasRule("no_new_facts");
  for (const r of msg.records) {
    if (r.kind !== "intent") continue;
    for (const [k, v] of Object.entries(r.kv)) {
      if (/https?:\/\//.test(v)) emit(enforceV1, `V1: intent param '${k}' has a URL (move to #ref): ${v}`);
      else if (/[a-fA-F0-9]{12,}/.test(v)) emit(enforceV1, `V1: intent param '${k}' looks like a hash (move to #ref): ${v}`);
      else if (!NUMERIC_INTENT_KEYS.has(k) && /\d/.test(v)) emit(enforceV1, `V1: intent param '${k}' has a number (consider #fact): ${k}=${v}`);
    }
  }

  // V2 — evidence completeness
  for (const r of msg.records) {
    if (r.kind !== "evid") continue;
    const missing = ["claim", "src", "conf"].filter((k) => !(k in r.kv));
    if (missing.length) { errors.push(`V2: #evid missing ${missing.join(", ")}: ${r.raw}`); continue; }
    const c = Number(r.kv.conf);
    if (Number.isNaN(c)) errors.push(`V2: #evid conf is not a number: ${r.raw}`);
    else if (c < 0 || c > 1) errors.push(`V2: #evid conf must be in [0,1]: ${r.raw}`);
  }

  // V3 — ref format
  for (const r of msg.records) {
    if (r.kind === "ref")
      for (const v of Object.values(r.kv))
        if (!(isValidRef(v) || isSlocRef(v))) errors.push(`V3: invalid ref format: ${v}`);
  }
  if (msg.headers.deps)
    for (const d of msg.headers.deps.split(",").map((x) => x.trim()))
      if (!d || !(isValidRef(d) || isSlocRef(d) || BARE_DEP.test(d)))
        errors.push(`V3: invalid @deps entry: ${JSON.stringify(d)}`);
  for (const k of ["p", "root", "parent"] as const) {
    const v = msg.headers[k];
    if (!v) continue;
    if ((v.startsWith("ref:") && !isValidRef(v)) || (v.startsWith("@") && !isSlocRef(v)) || v.includes(" "))
      errors.push(`V3: invalid ref in @${k}: ${v}`);
  }

  // V5 — canonicalization safety (@hash verification)
  if (msg.headers.hash) {
    const h = msg.headers.hash;
    const expected = hashRef(msg);
    const prefix = "ref:hash:sha256:";
    if (!h.startsWith(prefix)) {
      errors.push(`V5: unsupported or malformed @hash (expected ${expected}, got ${h})`);
    } else if (h.slice(prefix.length).toLowerCase() !== expected.slice(prefix.length)) {
      errors.push(`V5: @hash mismatch (expected ${expected}, got ${h})`);
    }
  }

  // V6 — RID uniqueness
  const seen = new Set<string>();
  for (const r of msg.records) {
    if (!r.rid) continue;
    const low = r.rid.toLowerCase();
    if (seen.has(low)) errors.push(`V6: duplicate @rid: ${r.rid}`);
    seen.add(low);
  }

  // V7 — circular dependency detection (single-message self-reference)
  const msgId = msg.headers.id;
  const msgMid = msg.headers.mid;
  const targetsSelf = (refVal: string): boolean => {
    const base = refVal.split("#", 1)[0];
    if (msgId && (base === msgId || base === `@${msgId}`)) return true;
    if (msgMid && base === msgMid) return true;
    return false;
  };
  if (msgId || msgMid) {
    for (const k of ["p", "parent"] as const) {
      const v = msg.headers[k];
      if (v && targetsSelf(v)) emit(strict, `V7: circular self-reference in @${k}: ${v}`);
    }
    if (msg.headers.deps) {
      for (const d of msg.headers.deps.split(",").map((x) => x.trim())) {
        if (d && targetsSelf(d)) emit(strict, `V7: circular self-reference in @deps: ${d}`);
      }
    }
  }

  // V8 — budget compliance
  if (msg.headers.budget) {
    const bm = BUDGET.exec(msg.headers.budget);
    if (!bm) errors.push(`V8: invalid @budget format: ${msg.headers.budget}`);
    else {
      const limit = Number(bm[1]);
      const cur = bm[2];
      let total = 0;
      for (const r of msg.records)
        if (r.kind === "cost" && r.kv.cur === cur) total += Number(r.kv.val ?? "0") || 0;
      if (total > limit) errors.push(`V8: total cost ${total} ${cur} exceeds budget ${limit} ${cur}`);
    }
  }

  // V9 — tool chain integrity
  const callRids = new Set(msg.records.filter((r) => r.kind === "call" && r.rid).map((r) => r.rid!.toLowerCase()));
  for (const r of msg.records) {
    if (r.kind === "call" && !("tool" in r.kv)) errors.push(`V9: #call missing required tool=: ${r.raw}`);
    else if (r.kind === "ret") {
      if (!("call" in r.kv)) errors.push(`V9: #ret missing 'call': ${r.raw}`);
      else if (!callRids.has(r.kv.call.toLowerCase())) emit(strict, `V9: orphaned #ret references unknown call '${r.kv.call}': ${r.raw}`);
      if (!("status" in r.kv)) errors.push(`V9: #ret missing 'status': ${r.raw}`);
      else if (r.kv.status !== "ok" && r.kv.status !== "err") errors.push(`V9: #ret has invalid status (must be ok|err): ${r.raw}`);
    } else if (r.kind === "think" && !("summary" in r.kv)) errors.push(`V9: #think missing required summary=: ${r.raw}`);
    else if (r.kind === "edit") {
      if (!("file" in r.kv)) errors.push(`V9: #edit missing required file=: ${r.raw}`);
      const ch = r.kv.changes;
      if (!ch || !/^\d+$/.test(ch) || Number(ch) < 1) errors.push(`V9: #edit 'changes' must be a positive integer: ${r.raw}`);
      if ("total" in r.kv) {
        const tot = r.kv.total;
        if (!tot || !/^\d+$/.test(tot) || Number(tot) < 1) errors.push(`V9: #edit 'total' must be a positive integer: ${r.raw}`);
      }
    }
  }

  // V10 — state token validity
  let stateCount = 0;
  for (const r of msg.records) {
    if (r.kind !== "s") continue;
    stateCount++;
    if (!r.arg || !r.arg.trim()) emit(strict, `V10: #s missing state value: ${r.raw}`);
  }
  if (stateCount > 1)
    warnings.push(`V10: multiple #s records (${stateCount}); only the last is meaningful`);

  // V11 — turn marker integrity
  const ids = new Set<string>();
  const refs: Array<[string, string]> = [];
  const parentOf = new Map<string, string>();
  for (const r of msg.records) {
    if (r.kind === "marker") {
      if (r.name && ids.has(r.name)) errors.push(`V11: duplicate turn marker ${r.name}`);
      if (r.name) ids.add(r.name);
      if (r.parent && r.parent !== "-") {
        refs.push([r.parent, "parent"]);
        if (r.name) parentOf.set(r.name, r.parent);
      }
    }
    if (r.m) refs.push([r.m, "@m"]);
  }
  if (ids.size)
    for (const [id, kind] of refs)
      if (!ids.has(id)) errors.push(`V11: ${kind}=${id} references undeclared turn marker`);
  const cycleState = new Map<string, number>(); // 1 = visiting, 2 = done
  for (const start of parentOf.keys()) {
    if (cycleState.get(start) === 2) continue;
    const path: string[] = [];
    let cur: string | undefined = start;
    while (cur !== undefined && parentOf.has(cur)) {
      const st = cycleState.get(cur) ?? 0;
      if (st === 1) {
        errors.push(`V11: cycle in turn marker parent chain (cf. V7): ${cur}`);
        break;
      }
      if (st === 2) break;
      cycleState.set(cur, 1);
      path.push(cur);
      cur = parentOf.get(cur);
    }
    for (const node of path) cycleState.set(node, 2);
  }

  // V12 — columnar block integrity
  for (const blk of msg.blocks) {
    const label = `#${blk.rtype}[${blk.columns.join(",")}]`;
    if (COLUMNAR_FORBIDDEN.has(blk.rtype)) errors.push(`V12: columnar form not allowed for #${blk.rtype} (key is data): ${label}`);
    if (!blk.columns.length || blk.columns.some((c) => !COL_KEY.test(c))) { errors.push(`V12: malformed column list: ${label}`); continue; }
    if (new Set(blk.columns).size !== blk.columns.length) errors.push(`V12: duplicate column key in ${label}`);
    if (!blk.rows.length) warnings.push(`V12: columnar block has no rows: ${label}`);
    for (const row of blk.rows)
      if (row.length !== blk.columns.length)
        errors.push(`V12: row has ${row.length} field(s), expected ${blk.columns.length} for ${label}`);
  }

  return { valid: errors.length === 0, errors, warnings };
}

/**
 * Validate a body-only PAIRL string (as emitted by an encoder, without `@v`/`@id`/`@ts`
 * message headers). Enforces body-level rules V1, V2, V3, V6, V9, V10, V11, V12.
 */
export function validateBody(body: string, options: ValidateBodyOptions = {}): Result {
  if (!body.trim()) {
    return { valid: false, errors: ["empty body"], warnings: [] };
  }
  const strict = options.strict ?? true;
  const rejectUnknown = options.rejectUnknown ?? true;
  const msg = parseBody(body);
  // Synthesize minimal headers so validate() checks all body-level rules without header errors.
  const synthetic: Message = {
    headers: { v: "1", id: "body", ts: "1970-01-01T00:00:00Z" },
    records: msg.records,
    blocks: msg.blocks,
    errors: [...msg.errors],
  };
  const res = validate(synthetic, strict);
  if (options.enforceV1) {
    for (const r of msg.records) {
      if (r.kind !== "intent") continue;
      for (const [k, v] of Object.entries(r.kv)) {
        if (/https?:\/\//.test(v)) {
          const msgErr = `V1: intent param '${k}' has a URL (move to #ref): ${v}`;
          if (!res.errors.includes(msgErr)) res.errors.push(msgErr);
        } else if (/[a-fA-F0-9]{12,}/.test(v)) {
          const msgErr = `V1: intent param '${k}' looks like a hash (move to #ref): ${v}`;
          if (!res.errors.includes(msgErr)) res.errors.push(msgErr);
        } else if (!NUMERIC_INTENT_KEYS.has(k) && /\d/.test(v)) {
          const msgErr = `V1: intent param '${k}' has a number (consider #fact): ${k}=${v}`;
          if (!res.errors.includes(msgErr)) res.errors.push(msgErr);
        }
      }
    }
  }
  // V3 for ref:-prefixed values inside lossless records beyond #ref
  for (const r of msg.records) {
    if (r.kind === "ref" || r.kind === "marker" || r.kind === "intent") continue;
    for (const v of Object.values(r.kv)) {
      if (v.startsWith("ref:") && !isValidRef(v)) {
        res.errors.push(`V3: invalid ref format: ${v}`);
      }
    }
  }
  if (rejectUnknown) {
    for (const r of msg.records) {
      if (r.kind === "unknown") {
        res.errors.push(`unknown record type: "${r.raw.slice(0, 60)}"`);
      }
    }
  }
  res.valid = res.errors.length === 0;
  return res;
}
