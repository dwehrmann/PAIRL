/** PAIRL v1.6 reference library: parse, serialize, validate, canonicalize, render, V15, §12a/§12b, audit. */

export { SPEC_VERSION, messageId } from "./model.js";
export type { Message, PairlRecord, ColumnarBlock, Field } from "./model.js";
export { parse, parseBody, splitFields } from "./parser.js";
export { validate, validateBody, isValidRef, isSlocRef } from "./validate.js";
export type { Result, ValidateBodyOptions } from "./validate.js";
export { canonicalize, serializeRecord, computeHash, hashRef } from "./canonical.js";
export { render } from "./render.js";
export {
  EXTRACT_REQ_FALLBACK,
  EXTRACT_RPT_FALLBACK,
  FULL_COPY_MAX,
  flattenTurnText,
  verifyExtractBody,
  reconstructFromCutMap,
} from "./extract-verify.js";
export type { ExtractVerifyOptions, ExtractVerifyStats } from "./extract-verify.js";
export {
  INTENT_REGISTRY,
  PARAM_KEY_NAME,
  PARAM_VALUE_MEANING,
  PER_BODY_LEGEND_HEADER,
  HISTORY_ITEM,
  HISTORY_ITEM_DEF,
  selectConstructs,
  buildOpaqueLegend,
  renderLegendItems,
  legendFromItems,
  buildLegendAddendum,
  validateLegend,
} from "./legend.js";
export type { DetectedConstructs } from "./legend.js";
export {
  createSessionState,
  appendSessionChunk,
  verifyPrefixStability,
} from "./session.js";
export type { SessionState, SessionAppendResult } from "./session.js";
export { sha256Hex, verifyAuditProof } from "./audit.js";
export type { PairlAuditProof, AuditVerifyOptions, AuditVerifyResult } from "./audit.js";
export {
  materializeContextRegister,
  verifyContextRegister,
} from "./context-register.js";
export type { ContextRegisterView } from "./context-register.js";

import { parse } from "./parser.js";
import { canonicalize } from "./canonical.js";
import type { Message } from "./model.js";

/** Decode PAIRL text into a Message AST. */
export function decode(text: string): Message {
  return parse(text);
}

/** Encode a Message AST back to canonical PAIRL text (columnar expanded). */
export function encode(msg: Message): string {
  return canonicalize(msg, false);
}
