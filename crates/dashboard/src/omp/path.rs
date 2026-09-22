//! The omp endpoint seam — T02 (`tasks/2026-09-21-agentgrid-omp-harness/
//! contracts/T02-socket-path.md`).
//!
//! Owns exactly two things: the single user-scoped omp socket resolution
//! ([`omp_socket_path`], R19) and the filesystem-safety boundary around an
//! endpoint a listener is about to bind ([`prepare_endpoint`],
//! [`cleanup_owned_endpoint`], R23). The resolution mirrors the Claude rule
//! (`crates/dashboard/src/claude/hook.rs`) exactly, minus every Claude
//! variable: `AGENTGRID_OMP_SOCKET` → `$XDG_RUNTIME_DIR/dashboard-omp.sock` →
//! `$HOME/.local/state/dashboard/omp.sock` → off. The prepare/remove safety is
//! the identity-checked one from `crates/dashboard/src/claude/listener.rs`,
//! lifted into its own seam so the T03 listener only calls it.
//!
//! CONTRACT: omp endpoint resolution and safety
//! (`tasks/2026-09-21-agentgrid-omp-harness/contracts/T02-socket-path.md`;
//! `docs/specs/dashboard/omp.md` R19, R23)
//!
//! GUARANTEES:
//!   - Resolves the socket in R19 precedence order and returns `None` (omp
//!     off) when no user-scoped path exists. It never reads a Claude variable
//!     and never invents a shared or `/tmp` fallback: a `/tmp` path is used
//!     only when it arrives explicitly through [`SOCKET_ENV_VAR`].
//!   - [`prepare_endpoint`] leaves a missing path clear, and replaces an
//!     existing Unix socket only after capturing its device/inode identity and
//!     re-checking that exact identity, still socket-typed, immediately before
//!     removal. A regular file, directory, symlink, or any other non-socket is
//!     refused and never deleted; the final component is never followed.
//!   - Identity is device + inode via non-following metadata. A missing,
//!     replaced, non-socket, or uninspectable path never compares owned, so
//!     [`cleanup_owned_endpoint`] removes only the endpoint it was handed.
//!   - Every failure is category-only ([`EndpointError`] carries no path, no
//!     payload, and no OS text), and no failure path deletes, replaces, or
//!     otherwise affects anything outside the single endpoint.
//!
//! EXPECTS:
//!   - The caller to bind the resolved path itself and to hold the identity it
//!     captured after binding; this module neither binds, accepts, reads, nor
//!     reports health (T03/T07 own those).
//!   - The caller to treat `None` from [`omp_socket_path`] as omp-off, not as
//!     a prompt to guess a path.
//!
//! FAILURE BEHAVIOR:
//!   - No user-scoped path resolves → `None` / [`EndpointError::NoUserScopedPath`].
//!   - Existing non-socket, or a path that changed out from underneath the
//!     identity check → [`EndpointError::ExistingNonSocket`]; the path is
//!     preserved untouched.
//!   - Uninspectable path or failed stale-socket removal →
//!     [`EndpointError::BindPreparationFailed`]; the endpoint is preserved.
//!   - [`cleanup_owned_endpoint`] propagates nothing: a failed or skipped
//!     removal is silent and category-only by contract.
//!
//! DOES NOT:
//!   - Bind, listen, accept, read, decode, spawn, or report health.
//!   - Delete a path on name or stale metadata, follow a final symlink, retry,
//!     or create parent directories.

use std::env;
use std::fs::{self, Metadata};
use std::io::ErrorKind;
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::path::{Path, PathBuf};

/// Explicit endpoint override. When set (and non-empty) it wins outright —
/// the only supported way to place the omp socket outside a user-scoped
/// directory (R19).
pub const SOCKET_ENV_VAR: &str = "AGENTGRID_OMP_SOCKET";

/// Socket file name used under the per-user runtime directory (R19).
const SOCKET_FILE_NAME: &str = "dashboard-omp.sock";

/// Per-user home-state path for the socket, relative to `HOME` (R19).
const HOME_STATE_SOCKET_RELATIVE_PATH: &str = ".local/state/dashboard/omp.sock";

/// Per-user runtime directory variable (R19).
const XDG_RUNTIME_DIR_ENV_VAR: &str = "XDG_RUNTIME_DIR";

/// Per-user home variable (R19).
const HOME_ENV_VAR: &str = "HOME";

/// Why an endpoint could not be prepared for binding. Category-only: never
/// carries a path, a payload, or OS error text (T02 contract §Conventions).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndpointError {
    /// No user-scoped socket path could be established
    /// ([`omp_socket_path`] returned `None`), so omp monitoring is off.
    NoUserScopedPath,
    /// The path exists but its final component is not a Unix socket (regular
    /// file, directory, symlink, or other); it was refused and is never
    /// deleted.
    ExistingNonSocket,
    /// The path's state could not be established, or the stale socket could
    /// not be removed — a metadata/removal race. The endpoint is left exactly
    /// as it was; only omp preparation is affected.
    BindPreparationFailed,
}

/// Device + inode of a Unix socket. Fields are private so the pair is opaque
/// outside this module; identity equality is the whole comparison the seam
/// offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SocketIdentity {
    device: u64,
    inode: u64,
}

/// The user-scoped omp socket path, in R19 precedence order. `None` means omp
/// monitoring is off — there is deliberately no shared, system-wide fallback,
/// and `/tmp` is never synthesized (compare `claude_socket_path`).
///
/// 1. `AGENTGRID_OMP_SOCKET` — explicit override.
/// 2. `$XDG_RUNTIME_DIR/dashboard-omp.sock` — per-user runtime directory.
/// 3. `$HOME/.local/state/dashboard/omp.sock` — per-user home state.
pub fn omp_socket_path() -> Option<PathBuf> {
    if let Some(explicit) = env::var_os(SOCKET_ENV_VAR) {
        let explicit = PathBuf::from(explicit);
        if !explicit.as_os_str().is_empty() {
            return Some(explicit);
        }
    }
    if let Some(runtime_dir) = env::var_os(XDG_RUNTIME_DIR_ENV_VAR) {
        let runtime_dir = PathBuf::from(runtime_dir);
        if !runtime_dir.as_os_str().is_empty() {
            return Some(runtime_dir.join(SOCKET_FILE_NAME));
        }
    }
    if let Some(home) = env::var_os(HOME_ENV_VAR) {
        let home = PathBuf::from(home);
        if !home.as_os_str().is_empty() {
            return Some(home.join(HOME_STATE_SOCKET_RELATIVE_PATH));
        }
    }
    None
}

/// Clear `path` for a fresh bind, deleting only a stale Unix socket this seam
/// is allowed to replace (R23).
///
/// A missing path is already clear. An existing socket is removed only when
/// its identity is captured and re-checked immediately before removal — unlink
/// plus re-bind is not atomic, so a path swapped underneath is refused rather
/// than deleted. Anything that is not a socket at the final component (regular
/// file, directory, symlink, ...) is refused and preserved. Parent
/// directories are never created here.
pub fn prepare_endpoint(path: &Path) -> Result<(), EndpointError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_socket() => {
            let identity = socket_identity(&metadata);
            match fs::symlink_metadata(path) {
                Ok(current)
                    if current.file_type().is_socket()
                        && socket_identity(&current) == identity =>
                {
                    // FALLBACK-OK: T02 contract §prepare_endpoint — a failed
                    // stale-socket removal is a category-only refusal; the
                    // endpoint stays as it is and the OS error is not exposed.
                    fs::remove_file(path).map_err(|_| EndpointError::BindPreparationFailed)
                }
                // FALLBACK-OK: T02 contract §prepare_endpoint — the stale
                // socket vanished before removal, so the endpoint is already
                // clear and preparation succeeded.
                Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
                // The final component is still there but is no longer the
                // socket whose identity was captured: refuse, delete nothing.
                Ok(_) => Err(EndpointError::ExistingNonSocket),
                // Uninspectable on re-check: ownership cannot be established.
                Err(_) => Err(EndpointError::BindPreparationFailed),
            }
        }
        // Refuse, never delete: only a socket is ever replaceable here.
        Ok(_) => Err(EndpointError::ExistingNonSocket),
        // FALLBACK-OK: T02 contract §prepare_endpoint — a missing path is
        // already clear, so there is nothing to remove.
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        // Uninspectable: the endpoint state is unknown, so preparation refuses
        // rather than reporting a path safe to bind.
        Err(_) => Err(EndpointError::BindPreparationFailed),
    }
}

/// Identity of the socket described by non-following metadata: device + inode.
/// Only meaningful for socket metadata — callers compare identities obtained
/// through [`current_socket_identity`] or from the metadata of a socket they
/// bound themselves.
pub fn socket_identity(metadata: &Metadata) -> SocketIdentity {
    SocketIdentity {
        device: metadata.dev(),
        inode: metadata.ino(),
    }
}

/// Identity of the socket currently at `path`, or `None` when the path is
/// missing, is not a socket, or cannot be inspected. The final component is
/// never followed, so a symlink never compares as the socket it points at.
pub fn current_socket_identity(path: &Path) -> Option<SocketIdentity> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_socket() => Some(socket_identity(&metadata)),
        // FALLBACK-OK: T02 contract §identity helpers — a missing, replaced,
        // non-socket, or uninspectable path never compares owned, so the
        // question "is this my socket?" is answered by no identity at all.
        _ => None,
    }
}

/// Best-effort removal of an endpoint this caller still owns: the file is
/// removed only while its final component is still a socket with exactly
/// `identity`. A path replaced by a regular file, a symlink, or a different
/// socket is left alone. Never propagates a failure and never exposes the path
/// or OS text (T02 contract §cleanup_owned_endpoint, R23).
pub fn cleanup_owned_endpoint(path: &Path, identity: SocketIdentity) {
    let still_owned = matches!(
        fs::symlink_metadata(path),
        Ok(metadata)
            if metadata.file_type().is_socket() && socket_identity(&metadata) == identity
    );
    if still_owned {
        // FALLBACK-OK: T02 contract §cleanup_owned_endpoint — cleanup is
        // best-effort and category-only, so a failed removal ends here.
        let _ = fs::remove_file(path);
    }
}
