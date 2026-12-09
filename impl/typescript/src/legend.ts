/**
 * PAIRL v1.6 §12a Per-Body Legend builder & V13/V14 conformance validator.
 *
 * Scans a PAIRL body (excluding `>>> ... <<<` verbatim blocks) for constructs
 * in first-occurrence order so generated legends are grow-only (§12a.4) and
 * prefix-cache-friendly for maintained append-only sessions (§12b).
 */

import type { Result } from "./validate.js";

export const INTENT_REGISTRY: Readonly<Record<string, string>> = {
  // Core actions
  req: "request/task", qst: "question", ack: "acknowledge", pln: "plan/roadmap",
  nxt: "next action", sum: "summary", upd: "status update", fin: "completed/done",
  hld: "hold/pause", blk: "blocked/waiting",
  // Information & analysis
  ctx: "context/framing", fnd: "findings/results", evl: "evaluation/assessment",
  cmp: "comparison", lst: "list", def: "definition/clarify",
  // Stance & rhetoric
  jbl: "jubilation", wrn: "warning/risk", cal: "calm/defuse", cnt: "contrast/however",
  emf: "emphasis", agr: "agreement", dis: "disagreement", alt: "alternative",
  // Reporting & attribution
  rpt: "unconfirmed report", off: "official statement", inc: "incident/event", fog: "unclear",
  // Social
  apx: "apologize", thx: "thank", grt: "greet", cls: "close/goodbye",
  // Economic
  bid: "propose costs", ref: "refusal/decline",
};

export const PARAM_KEY_NAME: Readonly<Record<string, string>> = {
  s: "style", l: "length", m: "mood", a: "audience", u: "uncertainty", fmt: "format",
};

export const PARAM_VALUE_MEANING: Readonly<Record<string, Readonly<Record<string, string>>>> = {
  s: { f: "formal", c: "casual", t: "terse", p: "poetic", e: "elevated" },
  l: { "0": "ultra-short", "1": "short", "2": "normal", "3": "longer" },
  m: { "+": "positive", "-": "negative", "!": "urgent", "0": "neutral" },
  a: { i: "internal", c: "client", p: "public" },
  u: { lo: "low", md: "medium", hi: "high" },
  fmt: { par: "paragraphs", bul: "bullets", num: "numbered" },
};

const PARAM_KEY_ORDER = ["s", "l", "m", "a", "u", "fmt"] as const;

export const PER_BODY_LEGEND_HEADER =
  "[PAIRL v1.6] Compressed conversation history. Turn markers (#u1/#a2/#s3 or #msg id r=<speaker>) name the speaker. " +
  "#fact/#ref/#evid values are EXACT — don't paraphrase or invent. atom{params} = tone/structure only. " +
  "Codes used here:";

export const HISTORY_ITEM = "req/rpt";
export const HISTORY_ITEM_DEF =
  'req/rpt=#req(user)/#rpt(assistant) carry QUOTED source-turn text ("[...]"=omitted text; mode=cond=encoder summary)';

const INTENT_LINE = /^([a-z][a-z0-9.]{1,})\{([^}]*)\}/;

export interface DetectedConstructs {
  atoms: Set<string>;
  params: Map<string, Set<string>>;
  unknownAtom: boolean;
  /** Legend items (`req`, `req/rpt`, `s=f`, ...) in first-occurrence order (§12a.4). */
  order: string[];
}

/**
 * Scan a PAIRL body for constructs requiring legend entries (§12a.1).
 * Excludes verbatim blocks (`>>> ... <<<`).
 */
export function selectConstructs(pairlRaw: string): DetectedConstructs {
  const atoms = new Set<string>();
  const params = new Map<string, Set<string>>();
  const order: string[] = [];
  let unknownAtom = false;
  let inVerbatimBlock = false;

  for (const raw of pairlRaw.split("\n")) {
    const line = raw.trim();
    if (line === ">>>") { inVerbatimBlock = true; continue; }
    if (line === "<<<") { inVerbatimBlock = false; continue; }
    if (inVerbatimBlock) continue;

    if (line.startsWith("#req ") || line.startsWith("#rpt ")) {
      if (!atoms.has(HISTORY_ITEM)) order.push(HISTORY_ITEM);
      atoms.add(HISTORY_ITEM);
      continue;
    }
    if (!line || line.startsWith("#")) continue;
    const m = INTENT_LINE.exec(line);
    if (!m) continue;
    const atom = m[1]!;
    if (!atoms.has(atom)) order.push(atom);
    atoms.add(atom);
    if (!(atom in INTENT_REGISTRY)) unknownAtom = true;
    for (const part of m[2]!.split(",")) {
      const eq = part.indexOf("=");
      if (eq < 0) continue;
      const key = part.slice(0, eq).trim();
      const val = part.slice(eq + 1).trim();
      if (key in PARAM_KEY_NAME && val in (PARAM_VALUE_MEANING[key] ?? {})) {
        const vals = params.get(key) ?? params.set(key, new Set()).get(key)!;
        if (!vals.has(val)) order.push(`${key}=${val}`);
        vals.add(val);
      }
    }
  }

  return { atoms, params, unknownAtom, order };
}

/** Render legend definition items without header (for §12a.4 post-body addenda). */
export function renderLegendItems(order: readonly string[]): string {
  const defs: string[] = [];
  for (const item of order) {
    const eq = item.indexOf("=");
    if (eq > 0) {
      const key = item.slice(0, eq);
      const val = item.slice(eq + 1);
      const meaning = PARAM_VALUE_MEANING[key]?.[val];
      if (meaning && PARAM_KEY_NAME[key]) defs.push(`${key}=${PARAM_KEY_NAME[key]}(${val}=${meaning})`);
    } else if (item === HISTORY_ITEM) {
      defs.push(HISTORY_ITEM_DEF);
    } else if (item in INTENT_REGISTRY) {
      defs.push(`${item}=${INTENT_REGISTRY[item]}`);
    }
  }
  return defs.join(", ");
}

/** Compose a per-body legend from stored first-occurrence items (§12a.4 baseline). */
export function legendFromItems(order: readonly string[]): string {
  const list = renderLegendItems(order);
  return list ? `${PER_BODY_LEGEND_HEADER}\n${list}` : PER_BODY_LEGEND_HEADER;
}

/**
 * Build the minimal per-body legend in grow-only first-occurrence order (§12a.2 / §12a.4).
 */
export function buildOpaqueLegend(
  atoms: Set<string>,
  params: Map<string, Set<string>>,
  order?: readonly string[],
): string {
  const seq = order ?? [
    ...PARAM_KEY_ORDER.flatMap((k) => [...(params.get(k) ?? [])].sort().map((v) => `${k}=${v}`)),
    ...[...atoms].sort(),
  ];
  return legendFromItems(seq);
}

/**
 * Compute the post-body legend addendum (§12a.4) explaining only constructs
 * present in `body` that were not covered by `baselineItems`.
 */
export function buildLegendAddendum(baselineItems: readonly string[], body: string): string {
  const base = new Set(baselineItems);
  const { order } = selectConstructs(body);
  const added = order.filter((item) => !base.has(item));
  return renderLegendItems(added);
}

/**
 * Validate a delivered per-body legend against SPEC §12a rules V13 (completeness)
 * and V14 (prohibitive fidelity rules).
 */
export function validateLegend(body: string, legend: string, strict = false): Result {
  const errors: string[] = [];
  const warnings: string[] = [];
  const emit = (msg: string) => (strict ? errors : warnings).push(msg);

  const detected = selectConstructs(body);

  // V13 — Legend Completeness
  if (detected.unknownAtom) {
    emit("V13: body contains unknown intent atom not explainable by per-body legend (must fall back to full spec)");
  }
  for (const item of detected.order) {
    const expectedDef = renderLegendItems([item]);
    if (!expectedDef) continue;
    if (!legend.includes(expectedDef)) {
      emit(`V13: legend missing explanation for construct '${item}'`);
    }
  }

  // V14 — Prohibitive Fidelity Rules (§12a.2(7))
  const hasExact = /\bEXACT\b/i.test(legend);
  const hasProhibition = /(don't|do\s+not|never)\s+(paraphrase|invent)/i.test(legend) ||
    /(not\s+paraphrase|or\s+invent)/i.test(legend);
  if (!hasExact || !hasProhibition) {
    emit("V14: per-body legend must carry prohibitive fidelity rules (§12a.2(7))");
  }

  return { valid: errors.length === 0, errors, warnings };
}
