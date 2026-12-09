/**
 * Offline verifier for content-free PAIRL audit proofs (`pairl.audit.v1`).
 *
 * Allows a customer or auditor to verify request hashes and V15 cut-map
 * reconstructions locally against their own transcript without storing
 * customer content at a gateway.
 */

import { createHash } from "node:crypto";
import { flattenTurnText, reconstructFromCutMap } from "./extract-verify.js";

export interface PairlAuditProof {
  schema: "pairl.audit.v1";
  request_id: string;
  tenant_id?: string;
  created_at?: string;
  provider?: string;
  model?: string | null;
  status?: string;
  degraded_mode?: boolean;
  encoder_path?: string;
  encoder_version?: string | null;
  decision_reason?: string | null;
  input_body_sha256?: string | null;
  wire_body_sha256?: string | null;
  original_tokens_estimate?: number;
  original_tokens_actual?: number | null;
  original_tokens_source?: string | null;
  compressed_tokens_actual?: number | null;
  fee_usd_actual?: number;
  cut_map?: Record<number, Array<[number, number]>> | null;
}

export interface AuditVerifyOptions {
  /** Exact UTF-8 input request body sent to the gateway. */
  inputBody?: string;
  /** Exact UTF-8 wire request body forwarded upstream. */
  wireBody?: string;
  /** 1-based original conversation turns for offline V15 cut-map verification. */
  turnSources?: Map<number, string> | Readonly<Record<number, string>>;
  /** Optional verified PAIRL body to compare reconstructed quoted turns against. */
  verifiedPairlBody?: string;
}

export interface AuditVerifyResult {
  valid: boolean;
  checks: {
    schema: boolean;
    inputHash?: boolean;
    wireHash?: boolean;
    cutMapBounds?: boolean;
    cutMapMatchesBody?: boolean;
  };
  reconstructedTurns?: Record<number, string>;
  errors: string[];
}

export function sha256Hex(text: string): string {
  return createHash("sha256").update(text, "utf8").digest("hex");
}

function unquote(raw: string): string {
  return raw.replace(/\\"/g, '"').replace(/\\\\/g, "\\");
}

function extractQuotedTurns(body: string): Map<number, string> {
  const out = new Map<number, string>();
  let turnIndex = 0;
  for (const raw of body.split("\n")) {
    const line = raw.trim();
    const marker = line.match(/^#[uas](\d+)$|^#msg\s+m(\d+)\s/);
    if (marker) {
      turnIndex = Number(marker[1] ?? marker[2]);
      continue;
    }
    const rec = line.match(/^#(req|rpt)\s+content="((?:[^"\\]|\\.)*)"\s*(.*)$/);
    if (!rec || /\bmode=cond\b/.test(rec[3] ?? "")) continue;
    if (turnIndex > 0) out.set(turnIndex, unquote(rec[2]!));
  }
  return out;
}

/**
 * Verify a `pairl.audit.v1` proof offline against local inputs and/or transcript.
 */
export function verifyAuditProof(
  proof: PairlAuditProof,
  opts: AuditVerifyOptions = {},
): AuditVerifyResult {
  const errors: string[] = [];
  const schemaOk = proof.schema === "pairl.audit.v1" && typeof proof.request_id === "string" && proof.request_id.length > 0;
  if (!schemaOk) {
    errors.push(`invalid audit proof schema or missing request_id (got schema=${String(proof.schema)})`);
  }

  const checks: AuditVerifyResult["checks"] = { schema: schemaOk };

  if (opts.inputBody !== undefined && proof.input_body_sha256) {
    const actual = sha256Hex(opts.inputBody);
    const ok = actual === proof.input_body_sha256.toLowerCase();
    checks.inputHash = ok;
    if (!ok) {
      errors.push(`input_body_sha256 mismatch (expected ${proof.input_body_sha256}, got ${actual})`);
    }
  }

  if (opts.wireBody !== undefined && proof.wire_body_sha256) {
    const actual = sha256Hex(opts.wireBody);
    const ok = actual === proof.wire_body_sha256.toLowerCase();
    checks.wireHash = ok;
    if (!ok) {
      errors.push(`wire_body_sha256 mismatch (expected ${proof.wire_body_sha256}, got ${actual})`);
    }
  }

  let reconstructedTurns: Record<number, string> | undefined;
  if (opts.turnSources && proof.cut_map) {
    const getSource = (t: number): string | undefined =>
      opts.turnSources instanceof Map ? opts.turnSources.get(t) : opts.turnSources![t];
    let boundsOk = true;
    for (const [k, spans] of Object.entries(proof.cut_map)) {
      const turn = Number(k);
      const raw = getSource(turn);
      if (raw === undefined) {
        boundsOk = false;
        errors.push(`cut_map references missing source turn ${turn}`);
        continue;
      }
      const flatSrc = flattenTurnText(raw);
      let prevEnd = -1;
      for (const [start, end] of spans) {
        if (start < 0 || end < start || end > flatSrc.length || start < prevEnd) {
          boundsOk = false;
          errors.push(`cut_map invalid or overlapping span [${start}, ${end}] for turn ${turn} (len=${flatSrc.length})`);
        }
        prevEnd = end;
      }
    }
    checks.cutMapBounds = boundsOk;

    if (boundsOk) {
      reconstructedTurns = reconstructFromCutMap(opts.turnSources, proof.cut_map);
      if (opts.verifiedPairlBody !== undefined) {
        const quoted = extractQuotedTurns(opts.verifiedPairlBody);
        let matches = true;
        for (const [k, text] of Object.entries(reconstructedTurns)) {
          const turn = Number(k);
          const actual = quoted.get(turn);
          if (actual !== text) {
            matches = false;
            errors.push(`cut_map reconstruction mismatch on turn ${turn}`);
          }
        }
        checks.cutMapMatchesBody = matches;
      }
    }
  }

  return {
    valid: errors.length === 0,
    checks,
    ...(reconstructedTurns ? { reconstructedTurns } : {}),
    errors,
  };
}
