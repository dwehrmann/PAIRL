/**
 * K1 Context Register — State-Aware Extractive Memory (`@src` / `@sup` / V16).
 *
 * Experimental draft implementation (docs/K1-CONTEXT-REGISTER.md).
 * Materializes a deterministic Current-State View from append-only `#fact`
 * supersession chains and enforces V16 provenance + byte-grounding checks.
 */

import { serializeRecord } from "./canonical.js";
import { flattenTurnText } from "./extract-verify.js";
import type { Message, PairlRecord } from "./model.js";
import { parse, parseBody } from "./parser.js";
import type { Result } from "./validate.js";

const VALID_SRC_KINDS = new Set(["req", "rpt", "evid", "ref"]);

export interface ContextRegisterView {
  /** Active (non-superseded) `#fact` records in source order. */
  active: PairlRecord[];
  /** Superseded `#fact` records in source order. */
  superseded: PairlRecord[];
  /** Map from lowercased superseded `@rid` -> superseding `@rid`. */
  supersededBy: Record<string, string>;
  /** Deterministic `[PAIRL Current State]` block for volatile request-tail injection. */
  currentStateView: string;
}

function toMessage(input: Message | string): Message {
  if (typeof input !== "string") return input;
  return input.trimStart().startsWith("@") ? parse(input) : parseBody(input);
}

/**
 * Materialize the active state register and volatile tail Current-State View
 * from an append-only PAIRL message or body without mutating prefix bytes (§12b).
 */
export function materializeContextRegister(input: Message | string): ContextRegisterView {
  const msg = toMessage(input);
  const facts = msg.records.filter((r) => r.kind === "fact");
  const supersededBy: Record<string, string> = {};

  for (const f of facts) {
    if (f.sup) {
      supersededBy[f.sup.toLowerCase()] = f.rid ?? "(anonymous)";
    }
  }

  const active: PairlRecord[] = [];
  const superseded: PairlRecord[] = [];
  for (const f of facts) {
    if (f.rid && f.rid.toLowerCase() in supersededBy) {
      superseded.push(f);
    } else {
      active.push(f);
    }
  }

  const currentStateView =
    active.length > 0
      ? ["[PAIRL Current State]", ...active.map((r) => serializeRecord(r))].join("\n")
      : "";

  return { active, superseded, supersededBy, currentStateView };
}

/**
 * Validate K1 Context Register provenance (`@src=`), supersession lineage (`@sup=`),
 * and byte-grounded fact values (V16).
 */
export function verifyContextRegister(input: Message | string, strict = true): Result {
  const msg = toMessage(input);
  const errors: string[] = [];
  const warnings: string[] = [];
  const emit = (asErr: boolean, m: string) => (asErr ? errors : warnings).push(m);

  const byRid = new Map<string, { rec: PairlRecord; idx: number }>();
  msg.records.forEach((rec, idx) => {
    if (rec.rid) byRid.set(rec.rid.toLowerCase(), { rec, idx });
  });

  // Track @sup edges for cycle detection.
  const supOf = new Map<string, string>();

  msg.records.forEach((rec, idx) => {
    if (rec.src) {
      const target = byRid.get(rec.src.toLowerCase());
      if (!target) {
        errors.push(`V16: @src=${rec.src} references undeclared @rid: ${rec.raw}`);
      } else if (!VALID_SRC_KINDS.has(target.rec.kind)) {
        errors.push(`V16: @src=${rec.src} must point to #req/#rpt/#evid/#ref (got #${target.rec.kind}): ${rec.raw}`);
      } else if (target.rec.kind === "req" || target.rec.kind === "rpt" || target.rec.kind === "evid") {
        const srcText = target.rec.kind === "evid" ? target.rec.kv.claim : target.rec.kv.content;
        const srcNorm = flattenTurnText(srcText ?? "").toLowerCase();
        for (const [k, v] of Object.entries(rec.kv)) {
          const valNorm = flattenTurnText(v).toLowerCase();
          if (!valNorm) continue;
          if (!srcNorm.includes(valNorm)) {
            emit(
              strict,
              `V16: #${rec.kind} ${k}=${JSON.stringify(v)} not verbatim in @src=${rec.src}: ${rec.raw}`,
            );
          }
        }
      }
    }

    if (rec.sup) {
      const supLow = rec.sup.toLowerCase();
      if (rec.rid && rec.rid.toLowerCase() === supLow) {
        errors.push(`V16: self-supersession @sup=${rec.sup}: ${rec.raw}`);
      } else {
        const target = byRid.get(supLow);
        if (!target) {
          errors.push(`V16: @sup=${rec.sup} references undeclared @rid: ${rec.raw}`);
        } else if (target.rec.kind !== "fact") {
          errors.push(`V16: @sup=${rec.sup} must reference a #fact record (got #${target.rec.kind}): ${rec.raw}`);
        } else if (target.idx >= idx) {
          errors.push(`V16: @sup=${rec.sup} must reference an earlier #fact record: ${rec.raw}`);
        } else if (rec.rid) {
          supOf.set(rec.rid.toLowerCase(), supLow);
        }
      }
    }
  });

  // Cycle check on @sup graph (defensive for programmatically constructed ASTs).
  const state = new Map<string, number>();
  for (const start of supOf.keys()) {
    if (state.get(start) === 2) continue;
    const path: string[] = [];
    let cur: string | undefined = start;
    while (cur !== undefined && supOf.has(cur)) {
      const st = state.get(cur) ?? 0;
      if (st === 1) {
        errors.push(`V16: cycle in @sup supersession chain involving ${cur}`);
        break;
      }
      if (st === 2) break;
      state.set(cur, 1);
      path.push(cur);
      cur = supOf.get(cur);
    }
    for (const node of path) state.set(node, 2);
  }

  return { valid: errors.length === 0, errors, warnings };
}
