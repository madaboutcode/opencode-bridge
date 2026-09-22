# T02 — Socket resolution and endpoint safety

**Contract version** — 1

**Context** — goal: provide the single user-scoped omp socket resolution and safe prepare/cleanup seam · who uses it: T3 listener · scale: one endpoint per agentgrid process · criticality: filesystem safety and harness isolation are non-deferrable

**Source authority** — `PLAN.md` §§3, 6–9, 11 T2, 12 G2, 13–14; `spec-delta.md` recovery-checkpoint amendment; `docs/specs/dashboard/omp.md` R19, R23.

**Production reference** — mirror resolution at `crates/dashboard/src/claude/hook.rs:1251` and identity-checked endpoint ownership at `crates/dashboard/src/claude/listener.rs:114-215,287-303`, applying the T2/T3 split, revision `00dc226048ca2f072f10b3dcf1fe49edb2fa7aed`.

**Delivery profile** — `tasks/2026-09-21-agentgrid-omp-harness/delivery-profile.md` version 1

**Boundaries** — owns: new `crates/dashboard/src/omp/path.rs` · must not touch: listener/wire/state/mapper/mod, main/lib, Claude path code, specs, or tests

**Conventions** — category-only errors contain no paths/payloads/OS text; `symlink_metadata` must not follow final symlinks; no new dependency; module CONTRACT/GUARANTEES/EXPECTS/FAILURE/DOES NOT block cites R19/R23.

**Skills to read and apply** — `code-quality`

**Gate** — report-only (refine-loop)

**Dependencies** — T00

## File tree

```text
crates/dashboard/src/omp/path.rs
```

## Skeleton

```rust
use std::env;
use std::fs::{self, Metadata};
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::path::{Path, PathBuf};

pub const SOCKET_ENV_VAR: &str = "AGENTGRID_OMP_SOCKET";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndpointError { NoUserScopedPath, ExistingNonSocket, BindPreparationFailed }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SocketIdentity { /* device + inode, opaque fields */ }

pub fn omp_socket_path() -> Option<PathBuf>;
pub fn prepare_endpoint(path: &Path) -> Result<(), EndpointError>;
pub fn socket_identity(metadata: &Metadata) -> SocketIdentity;
pub fn current_socket_identity(path: &Path) -> Option<SocketIdentity>;
pub fn cleanup_owned_endpoint(path: &Path, identity: SocketIdentity);
```

If listener ownership requires a narrower visibility, use `pub(crate)` for identity helpers while retaining the exact seam and semantics.

## Behavioral contract

- **`omp_socket_path`** — return first non-empty explicit env path; else non-empty XDG runtime directory joined with `dashboard-omp.sock`; else non-empty HOME joined with `.local/state/dashboard/omp.sock`; else `None`. Never consult Claude variables or invent `/tmp`.
- **`prepare_endpoint`** — missing path succeeds; existing Unix socket may be removed only after identity is captured and rechecked immediately before removal; regular file, directory, symlink, or any non-socket is refused and never deleted. Parent creation, if required by the caller contract, is user-scoped and errors category-only; do not loosen final-component checks.
- **identity helpers** — identity is device+inode of an actual socket from non-following metadata. A missing, replaced, non-socket, or uninspectable path never compares owned.
- **`cleanup_owned_endpoint`** — best-effort remove only when current final component is still a socket with exact captured identity; otherwise do nothing. Never propagate cleanup failure or expose path/OS details.

## Expected failures

No user path → `NoUserScopedPath`/off; non-socket/symlink target → `ExistingNonSocket`; metadata/removal/prepare race → category-only refusal. All failures preserve the endpoint and do not affect other harnesses.

## Must not

- Do not bind, accept, read, decode, spawn, or report health; T3/T7 own those behaviors.
- Do not delete a path based only on name or stale metadata.
- Do not add `/tmp`, shared fallback, symlink following, retries, logging of dynamic values, committed tests, or changes outside `path.rs`.

## Acceptance evidence

Throwaway inspection/scenario table covers env/XDG/HOME/off precedence plus missing path, stale owned socket, regular file, symlink, and identity-swap cleanup. Evidence claims path/structure only, not a full listener test. No project-wide command.

## One-task commit instruction

After its G2-part review passes, commit only `path.rs` in the single T02 commit; remove throwaways.

## Review Frame

**As of:** contract version 1

**Context:** User-scoped endpoint resolution and filesystem-safety boundary.

**Expectations:** Confirm precedence, no implicit shared fallback, non-following final-component checks, device/inode ownership, non-socket refusal, identity-checked cleanup, and category-only failures.

**Depth:** Deep safety review because an endpoint race or mistaken deletion is explicitly non-deferrable.

## Implementation gate criteria

- Exact API seam and identity check.
- No listener responsibility or unsafe fallback.
- R19/R23 failure behavior complete.
