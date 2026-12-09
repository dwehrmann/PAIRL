#!/usr/bin/env node
/**
 * CLI: pairl <validate|render|hash|canon|state|verify-audit> [options] <file>
 */

import { readFileSync } from "node:fs";
import {
  canonicalize,
  computeHash,
  materializeContextRegister,
  parse,
  render,
  validate,
  verifyAuditProof,
  verifyContextRegister,
  type PairlAuditProof,
} from "./index.js";

function usage(): number {
  console.log(
    "usage:\n" +
      "  pairl <validate|render|hash|canon|state> [--strict] <file.pairl>\n" +
      "  pairl verify-audit <proof.json> [--input <file>] [--wire <file>] [--sources <file>] [--body <file>] [--json]",
  );
  return 2;
}

function parseTurnSources(raw: unknown): Map<number, string> {
  const out = new Map<number, string>();
  if (Array.isArray(raw)) {
    let turn = 0;
    for (const item of raw) {
      if (typeof item === "string" && item.trim()) {
        turn++;
        out.set(turn, item);
      } else if (item && typeof item === "object" && typeof (item as Record<string, unknown>).content === "string") {
        const content = (item as Record<string, unknown>).content as string;
        if (content.trim()) {
          turn++;
          out.set(turn, content);
        }
      }
    }
    return out;
  }
  if (raw && typeof raw === "object") {
    for (const [k, v] of Object.entries(raw as Record<string, unknown>)) {
      out.set(Number(k), String(v));
    }
    return out;
  }
  throw new Error("sources JSON must be a {turn: text} object or message list");
}

function cmdVerifyAudit(args: string[]): number {
  if (args.length === 0) return usage();
  let proofPath: string | undefined;
  let inputPath: string | undefined;
  let wirePath: string | undefined;
  let sourcesPath: string | undefined;
  let bodyPath: string | undefined;
  let asJson = false;

  for (let i = 0; i < args.length; ) {
    const a = args[i]!;
    if (a === "--json") {
      asJson = true;
      i++;
    } else if (a === "--input" || a === "--wire" || a === "--sources" || a === "--body") {
      const val = args[i + 1];
      if (!val) return usage();
      if (a === "--input") inputPath = val;
      else if (a === "--wire") wirePath = val;
      else if (a === "--sources") sourcesPath = val;
      else bodyPath = val;
      i += 2;
    } else if (!a.startsWith("-") && !proofPath) {
      proofPath = a;
      i++;
    } else {
      return usage();
    }
  }
  if (!proofPath) return usage();

  let proof: PairlAuditProof;
  let inputBody: string | undefined;
  let wireBody: string | undefined;
  let turnSources: Map<number, string> | undefined;
  let verifiedPairlBody: string | undefined;
  try {
    proof = JSON.parse(readFileSync(proofPath, "utf8")) as PairlAuditProof;
    if (inputPath) inputBody = readFileSync(inputPath, "utf8");
    if (wirePath) wireBody = readFileSync(wirePath, "utf8");
    if (sourcesPath) turnSources = parseTurnSources(JSON.parse(readFileSync(sourcesPath, "utf8")));
    if (bodyPath) verifiedPairlBody = readFileSync(bodyPath, "utf8");
  } catch (err) {
    console.error(`error: ${(err as Error).message}`);
    return 2;
  }

  const res = verifyAuditProof(proof, {
    inputBody,
    wireBody,
    turnSources,
    verifiedPairlBody,
  });

  if (asJson) {
    console.log(JSON.stringify(res, null, 2));
  } else {
    for (const [k, ok] of Object.entries(res.checks)) {
      if (ok !== undefined) console.log(`  ${ok ? "✓" : "✗"} ${k}`);
    }
    for (const e of res.errors) console.log(`  ✗ ${e}`);
    console.log(`${res.valid ? "✓ AUDIT PASSED" : "✗ AUDIT FAILED"} — ${proofPath}`);
  }
  return res.valid ? 0 : 1;
}

export function runCli(argv: string[]): number {
  const args = argv.slice(2);
  if (args.length < 2) return usage();
  const cmd = args[0]!;
  if (cmd === "verify-audit") return cmdVerifyAudit(args.slice(1));

  const strict = args.includes("--strict");
  const file = args.slice(1).find((a) => !a.startsWith("-"));
  if (!file) return usage();

  let text: string;
  try {
    text = readFileSync(file, "utf8");
  } catch (err) {
    console.error(`error: ${(err as Error).message}`);
    return 2;
  }

  if (cmd === "state") {
    const v16 = verifyContextRegister(text, strict);
    const view = materializeContextRegister(text);
    if (view.currentStateView) console.log(view.currentStateView);
    for (const e of v16.errors) console.error(`  ✗ ${e}`);
    for (const w of v16.warnings) console.error(`  ⚠ ${w}`);
    return v16.valid ? 0 : 1;
  }

  const msg = parse(text);
  if (cmd === "validate") {
    const res = validate(msg, strict);
    for (const e of res.errors) console.log(`  ✗ ${e}`);
    for (const w of res.warnings) console.log(`  ⚠ ${w}`);
    console.log(`${res.valid ? "✓ PASSED" : "✗ FAILED"} — ${file}`);
    return res.valid ? 0 : 1;
  }
  if (cmd === "render") {
    process.stdout.write(render(msg));
    return 0;
  }
  if (cmd === "hash") {
    console.log(`ref:hash:sha256:${computeHash(msg)}`);
    return 0;
  }
  if (cmd === "canon") {
    process.stdout.write(canonicalize(msg, !strict));
    return 0;
  }
  return usage();
}

const isMain = process.argv[1]?.endsWith("cli.js") || process.argv[1]?.endsWith("cli.ts");
if (isMain) {
  process.exitCode = runCli(process.argv);
}
