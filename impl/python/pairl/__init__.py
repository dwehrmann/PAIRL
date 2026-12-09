"""PAIRL v1.6 reference implementation: parser, validator, canonicalizer, renderer, V15, §12a/§12b, audit."""

from .audit import AuditVerifyResult, sha256_hex, verify_audit_proof
from .canonical import canonicalize, compute_hash, hash_ref, serialize_record
from .context_register import (
    ContextRegisterView,
    materialize_context_register,
    verify_context_register,
)
from .core import (
    SPEC_VERSION,
    ColumnarBlock,
    Message,
    Record,
    parse,
    parse_body,
)
from .extract_verify import (
    EXTRACT_REQ_FALLBACK,
    EXTRACT_RPT_FALLBACK,
    FULL_COPY_MAX,
    ExtractVerifyStats,
    flatten_turn_text,
    reconstruct_from_cut_map,
    verify_extract_body,
)
from .legend import (
    HISTORY_ITEM,
    HISTORY_ITEM_DEF,
    INTENT_REGISTRY,
    PARAM_KEY_NAME,
    PARAM_VALUE_MEANING,
    PER_BODY_LEGEND_HEADER,
    DetectedConstructs,
    build_legend_addendum,
    build_opaque_legend,
    legend_from_items,
    render_legend_items,
    select_constructs,
    validate_legend,
)
from .render import render
from .session import (
    SessionAppendResult,
    SessionState,
    append_session_chunk,
    create_session_state,
    verify_prefix_stability,
)
from .validate import Result, validate, validate_body

__all__ = [
    "SPEC_VERSION",
    "Message",
    "Record",
    "ColumnarBlock",
    "parse",
    "parse_body",
    "validate",
    "validate_body",
    "Result",
    "canonicalize",
    "serialize_record",
    "compute_hash",
    "hash_ref",
    "render",
    "EXTRACT_REQ_FALLBACK",
    "EXTRACT_RPT_FALLBACK",
    "FULL_COPY_MAX",
    "ExtractVerifyStats",
    "flatten_turn_text",
    "verify_extract_body",
    "reconstruct_from_cut_map",
    "INTENT_REGISTRY",
    "PARAM_KEY_NAME",
    "PARAM_VALUE_MEANING",
    "PER_BODY_LEGEND_HEADER",
    "HISTORY_ITEM",
    "HISTORY_ITEM_DEF",
    "DetectedConstructs",
    "select_constructs",
    "build_opaque_legend",
    "render_legend_items",
    "legend_from_items",
    "build_legend_addendum",
    "validate_legend",
    "SessionState",
    "SessionAppendResult",
    "create_session_state",
    "append_session_chunk",
    "verify_prefix_stability",
    "AuditVerifyResult",
    "sha256_hex",
    "verify_audit_proof",
    "ContextRegisterView",
    "materialize_context_register",
    "verify_context_register",
]
