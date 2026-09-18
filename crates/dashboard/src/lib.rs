//! Library surface for the dashboard crate. `docs/specs/dashboard/
//! overview.md` is the design; T09 (this crate's first real task) builds
//! the `HarnessAdapter` boundary, the core session/project model, and the
//! opencode adapter — everything under `adapter`/`snapshot`/
//! `project_identity` is harness-agnostic; everything under `opencode` is
//! not and stays physically separate (`code-quality`'s encapsulation
//! rule). `claude` (T03) is the opt-in Claude hook adapter — also harness-
//! specific, also physically separate, consuming only the shared
//! adapter/snapshot boundary. `naming` (T10) is the session/project
//! nickname claim-map (`visuals.md` R6.8) — also harness-agnostic, pure
//! logic, consuming only `snapshot`'s types. `mosaic` (T11) is the
//! layout/render pipeline — also harness-agnostic, consuming only
//! `snapshot`'s and `naming`'s public types. `shell` (T12) is the main
//! event loop, terminal lifecycle, and keyboard-interaction layer — it
//! wires the above together via their public interfaces only; `main.rs`
//! is a thin binary entry point on top of `shell::run`. `quota` owns the
//! native provider registry and scheduler-backed quota snapshots —
//! harness-agnostic and physically separate from `claude`/`opencode`.
//! `logging` is the two-tier debug/observability log
//! (`logging/DESIGN.md`) — file-only, never stdout/stderr, consumed by
//! `main.rs` at startup and by ingress/mapper/state-machine call sites in
//! `opencode`, `claude`, and `session_state`. `json_stream` is the
//! `agentgrid --json` public wire contract (`tasks/2026-09-18-agentgrid-
//! json-state-stream.requirements.md` R6) — its own dedicated DTO types and
//! the pure mapping function that builds them from `snapshot`/`mosaic`/
//! `health`'s already-classified state; harness-agnostic, consuming only
//! those modules' public surfaces.

pub mod adapter;
mod adapter_identity;
pub mod claude;
pub mod health;
pub mod json_stream;
pub mod logging;
pub mod mosaic;
pub mod naming;
pub mod opencode;
pub mod project_identity;
pub mod quota;
pub mod session_state;
pub mod shell;
pub mod snapshot;
mod text;

pub use adapter::{HarnessAdapter, SessionEvent};
pub use claude::ClaudeAdapter;
pub use mosaic::{draw as draw_mosaic, DrawReport as MosaicDrawReport};
pub use naming::{CategoryAssignment, LiveSession, NamingClaimMap, SessionNickname};
pub use opencode::OpencodeAdapter;
pub use snapshot::{AttentionState, HarnessKind, ProjectId, SessionId, SessionSnapshot, Timestamp};
