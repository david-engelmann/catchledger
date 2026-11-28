//! Catchledger builds conservative per-check scorecards and evidence
//! packs from local CI workflow history and Git history.
//!
//! Workflow run exports and Git history inputs parse through `ingest`,
//! optional planted-defect catch tables normalize through `canary`,
//! and optional LLM token usage and pricing compute through `token`.
//! The `ledger` module attributes check catches conservatively across
//! commit windows, computes exact arbitrary-precision decimal runtime
//! cost, assembles deterministic `catchledger-pack/1` packs,
//! and validates ledgers and packs against independent truth. The
//! `report` and `render` modules emit canonical JSON and Markdown
//! scorecards.

pub mod bigint;
pub mod canary;
pub mod dates;
pub mod decimal;
pub mod digest;
pub mod errors;
pub mod ingest;
pub mod jsonvalue;
pub mod ledger;
pub mod models;
pub mod reader;
pub mod render;
pub mod report;
pub mod token;

pub use canary::{normalize_canary_document, validate_canary_document};
pub use dates::{format_timestamp, parse_timestamp};
pub use digest::{canonical_json_sha256, sha256_bytes};
pub use errors::{CatchledgerError, PackValidationError};
pub use ingest::{
    ci_repo_label, parse_ci_document, parse_git_log, read_git_history_from_clone, GIT_TIME_LIMIT,
};
pub use jsonvalue::JsonValue;
pub use ledger::{
    build_evidence_packs, build_ledger, validate_evidence_pack, validate_evidence_packs,
    validate_ledger, LedgerInputs, LEDGER_FORMAT, PACK_FORMAT,
};
pub use models::{CommitChange, CommitRecord, RunRecord};
pub use reader::read_json_document;
pub use render::render_json;
pub use report::{build_report, render_markdown, validate_report};
pub use token::{
    build_token_figures, read_token_price, read_token_usage, token_cost_document,
    validate_token_cost, TokenFigures, TokenUsage,
};
