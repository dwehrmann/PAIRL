/**
 * PAIRL v1.6 §12b Session Maintenance Profile (append-only bodies).
 *
 * Enforces:
 * 1. Append-only chunks (previously emitted bytes are never modified).
 * 2. Frozen legend baseline from the first chunk + post-body addendum for later constructs (§12a.4).
 * 3. Cross-session RID uniqueness (V6 across the full maintained body, §12b.4).
 */

import { legendFromItems, renderLegendItems, selectConstructs } from "./legend.js";

const RID_RE = /@rid=([A-Za-z0-9_-]{1,16})/g;

export interface SessionState {
  /** Immutable append-only body chunks along append boundaries (§12b.5). */
  readonly chunks: readonly string[];
  /** Legend item tokens frozen at the session's first encode (§12a.4). */
  readonly baselineLegendItems: readonly string[];
  /** All lowercased RIDs emitted across the maintained session (§12b.4 / V6). */
  readonly usedRids: ReadonlySet<string>;
}

export interface SessionAppendResult {
  ok: boolean;
  state: SessionState;
  /** Full maintained body (chunks joined by `\n`). */
  body: string;
  /** Frozen legend from first chunk (byte-identical across requests). */
  legend: string;
  /** Post-body legend addendum covering only newly introduced constructs ("" if none). */
  legendAddendum: string;
  errors: string[];
}

function collectRids(chunk: string): string[] {
  const out: string[] = [];
  let inVerbatim = false;
  for (const raw of chunk.split("\n")) {
    const line = raw.trim();
    if (line === ">>>") { inVerbatim = true; continue; }
    if (line === "<<<") { inVerbatim = false; continue; }
    if (inVerbatim) continue;
    RID_RE.lastIndex = 0;
    let m: RegExpExecArray | null;
    while ((m = RID_RE.exec(line)) !== null) {
      out.push(m[1]!.toLowerCase());
    }
  }
  return out;
}

export function createSessionState(): SessionState {
  return {
    chunks: [],
    baselineLegendItems: [],
    usedRids: new Set(),
  };
}

/**
 * Append a new delta body chunk to a maintained PAIRL session (§12b).
 * Rejects duplicate RIDs across the full maintained body without mutating prior state.
 */
export function appendSessionChunk(state: SessionState, deltaBody: string): SessionAppendResult {
  const trimmed = deltaBody.trim();
  const errors: string[] = [];
  if (!trimmed) {
    errors.push("§12b: cannot append empty chunk");
    const full = state.chunks.join("\n");
    return {
      ok: false,
      state,
      body: full,
      legend: legendFromItems(state.baselineLegendItems),
      legendAddendum: "",
      errors,
    };
  }

  const nextRids = new Set(state.usedRids);
  for (const rid of collectRids(trimmed)) {
    if (nextRids.has(rid)) {
      errors.push(`V6/§12b.4: duplicate @rid '${rid}' across maintained session`);
    }
    nextRids.add(rid);
  }
  if (errors.length > 0) {
    const full = state.chunks.join("\n");
    return {
      ok: false,
      state,
      body: full,
      legend: legendFromItems(state.baselineLegendItems),
      legendAddendum: "",
      errors,
    };
  }

  const chunks = [...state.chunks, trimmed];
  const fullBody = chunks.join("\n");
  const constructs = selectConstructs(fullBody);

  // Freeze legend items on the very first chunk (§12a.4).
  const baselineLegendItems =
    state.chunks.length === 0 ? [...constructs.order] : [...state.baselineLegendItems];
  const baseSet = new Set(baselineLegendItems);
  const addedItems = constructs.order.filter((item) => !baseSet.has(item));

  const nextState: SessionState = {
    chunks,
    baselineLegendItems,
    usedRids: nextRids,
  };

  return {
    ok: true,
    state: nextState,
    body: fullBody,
    legend: legendFromItems(baselineLegendItems),
    legendAddendum: renderLegendItems(addedItems),
    errors: [],
  };
}

/**
 * Verify §12b.2 byte-stability: `nextBody` must preserve `previousBody` as an
 * exact byte-prefix (at a line boundary if `nextBody` is longer).
 */
export function verifyPrefixStability(previousBody: string, nextBody: string): boolean {
  if (!previousBody) return true;
  if (nextBody === previousBody) return true;
  return nextBody.startsWith(previousBody + "\n");
}
