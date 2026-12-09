/**
 * PAIRL v1.6 V15 extractive-quote verifier ("LLM selects, code copies") — SPEC §3.1 / V15.
 *
 * Locates every proposed fragment in the source turn (case-insensitive,
 * whitespace-collapsed, Unicode-offset-safe), replaces it with the source's own
 * verbatim bytes, merges overlaps in source order, and records a content-free
 * cutMap (`[start, end]` UTF-16 spans per turn) for offline audit reconstruction.
 */

export const EXTRACT_REQ_FALLBACK = 500;
export const EXTRACT_RPT_FALLBACK = 800;
/** Turns at or under this length are always carried in full, uncut. */
export const FULL_COPY_MAX = 240;

const ELISION = " [...] ";

export interface ExtractVerifyOptions {
  /** Max length for automatic full-turn copy (default: 240). */
  fullCopyMax?: number;
  /** Deterministic fallback truncation length for #req turns (default: 500). */
  reqFallback?: number;
  /** Deterministic fallback truncation length for #rpt turns (default: 800). */
  rptFallback?: number;
}

export interface ExtractVerifyStats {
  turns: number;
  fragmentsEmitted: number;
  fragmentsLocated: number;
  fragmentsDropped: number;
  fallbackTurns: number;
  fullCopyTurns: number;
  /**
   * Content-free cut map: per 1-based turn index, the exact [start, end] UTF-16
   * source spans copied into the verified body.
   */
  cutMap: Record<number, Array<[number, number]>>;
}

export function flattenTurnText(s: string): string {
  return s.replace(/[\r\n\t]+/g, " ").replace(/\s+/g, " ").trim();
}

function quoteValue(value: string): string {
  return `"${value.replace(/\\/g, "\\\\").replace(/"/g, '\\"')}"`;
}

function unquoteValue(raw: string): string {
  return raw.replace(/\\"/g, '"').replace(/\\\\/g, "\\");
}

function buildLowerMap(source: string): { lower: string; origOffset: number[] } {
  let lower = "";
  const origOffset: number[] = [];
  for (let i = 0; i < source.length; i++) {
    const ch = source[i]!;
    const lc = ch.toLowerCase();
    lower += lc;
    for (let k = 0; k < lc.length; k++) {
      origOffset.push(i);
    }
  }
  origOffset.push(source.length);
  return { lower, origOffset };
}

/**
 * Verify and repair an extractive PAIRL body against 1-based flattened source turns.
 * Records marked `mode=cond` and turns absent from `sources` pass through unchanged.
 */
export function verifyExtractBody(
  body: string,
  sources: Map<number, string> | Readonly<Record<number, string>>,
  options?: ExtractVerifyOptions,
): { body: string; stats: ExtractVerifyStats } {
  const fullCopyMax = options?.fullCopyMax ?? FULL_COPY_MAX;
  const reqFallback = options?.reqFallback ?? EXTRACT_REQ_FALLBACK;
  const rptFallback = options?.rptFallback ?? EXTRACT_RPT_FALLBACK;

  const getSource = (turn: number): string | undefined =>
    sources instanceof Map ? sources.get(turn) : sources[turn];

  const stats: ExtractVerifyStats = {
    turns: 0,
    fragmentsEmitted: 0,
    fragmentsLocated: 0,
    fragmentsDropped: 0,
    fallbackTurns: 0,
    fullCopyTurns: 0,
    cutMap: {},
  };

  let turnIndex = 0;
  const out: string[] = [];

  for (const line of body.split("\n")) {
    const marker = line.trim().match(/^#[uas](\d+)$|^#msg\s+m(\d+)\s/);
    if (marker) {
      turnIndex = Number(marker[1] ?? marker[2]);
      out.push(line);
      continue;
    }

    const rec = line.trim().match(/^#(req|rpt)\s+content="((?:[^"\\]|\\.)*)"\s*(.*)$/);
    const rawSource = rec ? getSource(turnIndex) : undefined;
    if (!rec || rawSource === undefined || /\bmode=cond\b/.test(rec[3] ?? "")) {
      out.push(line);
      continue;
    }

    const source = flattenTurnText(rawSource);
    stats.turns++;
    const [, type, rawContent, trailer] = rec;
    const tail = trailer ? ` ${trailer.trim()}` : "";

    if (source.length <= fullCopyMax) {
      stats.fullCopyTurns++;
      stats.cutMap[turnIndex] = [[0, source.length]];
      out.push(`#${type} content=${quoteValue(source)}${tail}`);
      continue;
    }

    const { lower: sourceLower, origOffset } = buildLowerMap(source);
    const fragments = unquoteValue(rawContent!)
      .split(/\s*\[\.\.\.\]\s*/)
      .map(flattenTurnText)
      .filter((f) => f.length > 0);
    stats.fragmentsEmitted += fragments.length;

    const located: Array<{ start: number; end: number }> = [];
    let cursor = 0;
    for (const frag of fragments) {
      const needle = frag.toLowerCase();
      let idx = sourceLower.indexOf(needle, cursor);
      if (idx === -1 && cursor > 0) {
        idx = sourceLower.indexOf(needle);
      }
      if (idx === -1) {
        stats.fragmentsDropped++;
        continue;
      }
      stats.fragmentsLocated++;
      const endLower = idx + needle.length;
      located.push({ start: origOffset[idx]!, end: origOffset[endLower]! });
      cursor = endLower;
    }

    if (located.length === 0) {
      stats.fallbackTurns++;
      const budget = type === "req" ? reqFallback : rptFallback;
      const end = Math.min(budget, source.length);
      stats.cutMap[turnIndex] = [[0, end]];
      out.push(`#${type} content=${quoteValue(source.slice(0, end))}${tail}`);
      continue;
    }

    located.sort((a, b) => a.start - b.start);
    const merged: Array<{ start: number; end: number }> = [];
    for (const span of located) {
      const last = merged[merged.length - 1];
      if (last && span.start <= last.end) last.end = Math.max(last.end, span.end);
      else merged.push({ ...span });
    }
    stats.cutMap[turnIndex] = merged.map((s) => [s.start, s.end]);
    const content = merged.map((s) => source.slice(s.start, s.end)).join(ELISION);
    out.push(`#${type} content=${quoteValue(content)}${tail}`);
  }

  return { body: out.join("\n"), stats };
}

/**
 * Deterministically reconstruct quoted turn texts offline from flattened source
 * turns and a content-free `cutMap`.
 */
export function reconstructFromCutMap(
  sources: Map<number, string> | Readonly<Record<number, string>>,
  cutMap: Readonly<Record<number, ReadonlyArray<readonly [number, number]>>>,
): Record<number, string> {
  const getSource = (turn: number): string | undefined =>
    sources instanceof Map ? sources.get(turn) : sources[turn];
  const out: Record<number, string> = {};
  for (const [k, spans] of Object.entries(cutMap)) {
    const turn = Number(k);
    const raw = getSource(turn);
    if (raw === undefined) continue;
    const flatSrc = flattenTurnText(raw);
    out[turn] = spans.map(([start, end]) => flatSrc.slice(start, end)).join(ELISION);
  }
  return out;
}
