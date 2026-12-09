import { describe, expect, it } from "vitest";
import {
  appendSessionChunk,
  buildLegendAddendum,
  buildOpaqueLegend,
  createSessionState,
  legendFromItems,
  materializeContextRegister,
  reconstructFromCutMap,
  renderLegendItems,
  selectConstructs,
  sha256Hex,
  validateBody,
  validateLegend,
  verifyAuditProof,
  verifyContextRegister,
  verifyExtractBody,
  verifyPrefixStability,
} from "../src/index.js";

const PAD =
  " Additionally, there are many further considerations that make this turn comfortably exceed the full-copy threshold for testing purposes, padding padding padding padding padding padding.";

describe("V15 verifyExtractBody + cutMap", () => {
  it("verifies, merges overlaps, re-copies verbatim bytes, and produces an offline-reconstructible cutMap", () => {
    const src1 = `API latency spiked to 800ms P99 after the Redis upgrade and connection pool exhaustion started at 14:32 UTC.${PAD}`;
    const src2 = "Yes, roll back Redis to 7.0.";
    const sources = new Map<number, string>([[1, src1], [2, src2]]);
    const raw = [
      "#u1",
      '#req content="connection pool exhaustion started at 14:32 utc [...] api latency spiked to 800ms p99 [...] invented phrase" @rid=q1',
      "#a2",
      '#rpt content="roll back" @rid=q2',
    ].join("\n");

    const { body, stats } = verifyExtractBody(raw, sources);
    expect(stats.turns).toBe(2);
    expect(stats.fragmentsLocated).toBe(2);
    expect(stats.fragmentsDropped).toBe(1);
    expect(stats.fullCopyTurns).toBe(1);
    expect(body).toContain("API latency spiked to 800ms P99 [...] connection pool exhaustion started at 14:32 UTC");
    expect(body).not.toContain("invented phrase");
    expect(body).toContain('content="Yes, roll back Redis to 7.0."');

    const reconstructed = reconstructFromCutMap(sources, stats.cutMap);
    expect(reconstructed[1]).toBe("API latency spiked to 800ms P99 [...] connection pool exhaustion started at 14:32 UTC");
    expect(reconstructed[2]).toBe(src2);
  });

  it("handles Unicode case-folding safely and skips mode=cond", () => {
    const src = `İstanbul deployment failed with error E_POOL_LIMIT after 4096 connections.${PAD}`;
    const raw = [
      "#u1",
      '#req content="error e_pool_limit after 4096 connections" @rid=q1',
      "#a2",
      '#rpt content="authored summary" mode=cond @rid=q2',
    ].join("\n");
    const { body, stats } = verifyExtractBody(raw, { 1: src, 2: PAD + PAD });
    expect(body).toContain('content="error E_POOL_LIMIT after 4096 connections"');
    expect(body).toContain('content="authored summary" mode=cond @rid=q2');
    expect(stats.turns).toBe(1);
  });
});

describe("§12a per-body legend & V13/V14 validation", () => {
  const body = [
    "#u1",
    'req{t=outage,s=t,l=1} @rid=a1',
    '#req content="API latency spiked" @rid=q1',
    "#a2",
    'wrn{t=risk,m=!} @rid=a2',
    '#rpt content="Pool limit 4096" @rid=q2',
  ].join("\n");

  it("builds a grow-only legend in first-occurrence order and passes V13/V14 strict", () => {
    const c = selectConstructs(body);
    expect(c.unknownAtom).toBe(false);
    expect(c.order).toEqual(["req", "s=t", "l=1", "req/rpt", "wrn", "m=!"]);
    const legend = buildOpaqueLegend(c.atoms, c.params, c.order);
    const res = validateLegend(body, legend, true);
    expect(res.valid).toBe(true);
    expect(res.errors).toHaveLength(0);
  });

  it("flags incomplete legend (V13) and permissive fidelity rules (V14) in strict mode", () => {
    const partial = legendFromItems(["req", "s=t"]);
    const r13 = validateLegend(body, partial, true);
    expect(r13.valid).toBe(false);
    expect(r13.errors.some((e) => e.includes("V13"))).toBe(true);

    const weak = "Codes: req=request/task, s=style(t=terse), l=length(1=short), " + renderLegendItems(["req/rpt", "wrn", "m=!"]);
    const r14 = validateLegend(body, weak, true);
    expect(r14.valid).toBe(false);
    expect(r14.errors.some((e) => e.includes("V14"))).toBe(true);
  });

  it("computes post-body legend addendum for newly introduced constructs only", () => {
    const addendum = buildLegendAddendum(["req", "s=t", "l=1", "req/rpt"], body);
    expect(addendum).toContain("wrn=warning/risk");
    expect(addendum).toContain("m=mood(!=urgent)");
    expect(addendum).not.toContain("req=request/task");
  });
});

describe("§12b append-only session maintenance", () => {
  it("freezes baseline legend, emits delta addendum, preserves prefix, and blocks duplicate RIDs", () => {
    const s0 = createSessionState();
    const c1 = appendSessionChunk(s0, '#u1\n#req content="hello" @rid=q1');
    expect(c1.ok).toBe(true);
    expect(c1.legendAddendum).toBe("");

    const c2 = appendSessionChunk(c1.state, '#a2\nwrn{t=risk,m=!} @rid=a2\n#rpt content="careful" @rid=q2');
    expect(c2.ok).toBe(true);
    expect(c2.legend).toBe(c1.legend); // byte-identical frozen baseline!
    expect(c2.legendAddendum).toContain("wrn=warning/risk");
    expect(verifyPrefixStability(c1.body, c2.body)).toBe(true);

    const dup = appendSessionChunk(c2.state, '#u3\n#req content="again" @rid=q1');
    expect(dup.ok).toBe(false);
    expect(dup.errors.some((e) => e.includes("V6"))).toBe(true);
  });
});

describe("validateBody", () => {
  it("validates body-only payloads including verbatim >>> <<< blocks and enforces V1/V6/V9/V12", () => {
    const okBody = "#u1\n#call tool=Read file=\"a.ts\" @rid=c1\n>>>\nfree text here\n<<<\n#ret call=c1 status=ok @rid=r1";
    expect(validateBody(okBody).valid).toBe(true);
    expect(validateBody("").errors[0]).toBe("empty body");
    expect(validateBody("req{t=test,count=5} @rid=a1", { enforceV1: true }).valid).toBe(false);
    expect(validateBody("not a valid pairl line").valid).toBe(false);
  });
});

describe("pairl.audit.v1 offline verifier", () => {
  it("verifies input/wire hashes and V15 cut_map reconstruction end-to-end", () => {
    const inputBody = JSON.stringify({ model: "claude", messages: [{ role: "user", content: "hello" }] });
    const src1 = `Database migration from PG 12 to PG 16 requires pg_stat_statements extension verification.${PAD}`;
    const sources = new Map<number, string>([[1, src1]]);
    const { body, stats } = verifyExtractBody(
      '#u1\n#req content="Database migration from PG 12 to PG 16 [...] pg_stat_statements extension verification" @rid=q1',
      sources,
    );
    const wireBody = JSON.stringify({ model: "claude", messages: [{ role: "user", content: body }] });

    const proof = {
      schema: "pairl.audit.v1" as const,
      request_id: "req_123",
      input_body_sha256: sha256Hex(inputBody),
      wire_body_sha256: sha256Hex(wireBody),
      cut_map: stats.cutMap,
    };

    const ok = verifyAuditProof(proof, {
      inputBody,
      wireBody,
      turnSources: sources,
      verifiedPairlBody: body,
    });
    expect(ok.valid).toBe(true);
    expect(ok.checks).toEqual({
      schema: true,
      inputHash: true,
      wireHash: true,
      cutMapBounds: true,
      cutMapMatchesBody: true,
    });

    const tampered = verifyAuditProof(proof, { inputBody: inputBody + "x" });
    expect(tampered.valid).toBe(false);
    expect(tampered.checks.inputHash).toBe(false);
  });
});

describe("K1 Context Register (@src / @sup / V16) — R5 revision chains", () => {
  const revisionBody = [
    "#u1",
    '#req content="Initial budget is 120000 EUR, deadline 2026-11-15, owner Max." @rid=q1',
    '#fact budget="120000 EUR" @rid=f1 @src=q1',
    "#fact deadline=2026-11-15 @rid=f2 @src=q1",
    "#fact owner=Max @rid=f3 @src=q1",
    "#a2",
    '#rpt content="Revised budget to 145000 EUR and moved deadline to 2026-11-30." @rid=q2',
    '#fact budget="145000 EUR" @rid=f4 @src=q2 @sup=f1',
    "#fact deadline=2026-11-30 @rid=f5 @src=q2 @sup=f2",
    "#u3",
    '#req content="Final budget approved at 150000 EUR." @rid=q3',
    '#fact budget="150000 EUR" @rid=f6 @src=q3 @sup=f4',
  ].join("\n");

  it("materializes only active (non-superseded) facts for the volatile tail while passing V16 strict", () => {
    const v16 = verifyContextRegister(revisionBody, true);
    expect(v16.valid, `errors=${JSON.stringify(v16.errors)}`).toBe(true);

    const view = materializeContextRegister(revisionBody);
    expect(view.active.map((r) => r.rid)).toEqual(["f3", "f5", "f6"]);
    expect(view.superseded.map((r) => r.rid)).toEqual(["f1", "f2", "f4"]);
    expect(view.currentStateView).toContain("[PAIRL Current State]");
    expect(view.currentStateView).toContain('budget="150000 EUR"');
    expect(view.currentStateView).toContain("deadline=2026-11-30");
    expect(view.currentStateView).toContain("owner=Max");
    expect(view.currentStateView).not.toContain("120000 EUR");
    expect(view.currentStateView).not.toContain("145000 EUR");
  });

  it("flags ungrounded fact values, dangling @src, and self-supersession under V16", () => {
    const hallucinated = [
      "#u1",
      '#req content="Budget is 120000 EUR." @rid=q1',
      '#fact budget="999999 EUR" @rid=f1 @src=q1',
    ].join("\n");
    const r1 = verifyContextRegister(hallucinated, true);
    expect(r1.valid).toBe(false);
    expect(r1.errors.some((e) => e.includes("V16") && e.includes("not verbatim"))).toBe(true);

    const badRefs = [
      "#u1",
      '#fact a=1 @rid=f1 @src=q99 @sup=f1',
    ].join("\n");
    const r2 = verifyContextRegister(badRefs, true);
    expect(r2.valid).toBe(false);
    expect(r2.errors.some((e) => e.includes("@src=q99"))).toBe(true);
    expect(r2.errors.some((e) => e.includes("self-supersession"))).toBe(true);
  });
});
