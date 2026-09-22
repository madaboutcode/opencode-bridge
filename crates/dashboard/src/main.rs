//! `agentgrid`'s binary entry point (T12 — replaces T08's placeholder).
//! Pairs with the local opencode2 server the same way the existing MCP
//! bridge does (`opencode_client::pair`, paired via the local password
//! file, no MCP process required — `overview.md` R1.2), starts the
//! opencode adapter (T09), and hands its event channel to the interactive
//! shell (T12, `dashboard::shell::run`), which owns the terminal from that
//! point on.
//!
//! T02 (`tasks/2026-09-18-agentgrid-json-state-stream/contracts/
//! T02-json-cli-wiring-and-first-snapshot.md`): `--json` routes to
//! `dashboard::json_stream::run` instead, through the exact same pairing/
//! adapter setup below — no separate discovery mechanism (R50).

use std::process::ExitCode;

use dashboard::{HarnessAdapter, OpencodeAdapter};

/// Icon mode: `--icons=plain` (or env `DASHBOARD_ICONS=plain`) opts out of
/// Nerd Font glyphs for terminals without a patched font. Nerd Font is the
/// default — most terminal setups that run a dashboard like this already
/// carry one (tmux/starship/lazygit users overwhelmingly do), and the
/// plain fallback exists for the terminals that don't rather than the
/// other way around. A CLI flag beats trying to auto-detect font support:
/// there's no reliable terminal-side signal for "this font is patched,"
/// so guessing would silently show tofu boxes instead of failing loud.
fn resolve_icon_mode() -> dashboard::mosaic::palette::IconMode {
    use dashboard::mosaic::palette::IconMode;
    let from_flag = std::env::args().any(|a| a == "--icons=plain" || a == "--no-nerd-font");
    let from_env = std::env::var("DASHBOARD_ICONS")
        .map(|v| v.eq_ignore_ascii_case("plain"))
        .unwrap_or(false);
    if from_flag || from_env {
        IconMode::Plain
    } else {
        IconMode::Nerd
    }
}

fn main() -> ExitCode {
    // Logging (`logging/DESIGN.md`) initializes before anything else,
    // including the `claude-hook` dispatch below: the Claude raw-ingress
    // point (`claude::hook::parse_hook_input`) runs inside that short-lived
    // helper process, which returns before ever reaching the TUI-startup
    // spot further down — initializing there only would leave the Claude
    // source's Tier A/B logging unreachable.
    dashboard::logging::init();

    // T04: the exact first argument `claude-hook` selects the hook helper
    // before icon-mode resolution, OpenCode pairing, or any TUI startup.
    // The helper runs in its own short-lived runtime (claude.md R11/R16).
    if is_claude_hook_command() {
        return dashboard::claude::command::ClaudeHookCommand::run();
    }

    dashboard::mosaic::palette::set_icon_mode(resolve_icon_mode());

    let rt = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("agentgrid: failed to start async runtime: {e}");
            return ExitCode::FAILURE;
        }
    };

    // Pairing/health-check happens before the terminal is ever touched, so
    // a connection failure prints a plain error to a plain terminal instead
    // of failing behind an already-entered alternate screen.
    let client = match rt.block_on(connect()) {
        Ok(client) => client,
        Err(e) => {
            // T06 (R8): `--json` writes one `ErrorRecord` to stdout instead
            // of this stderr-only message — the TUI path below (no
            // `--json`) is completely unchanged (R50).
            if is_json_command() {
                return write_startup_error_and_exit(&e);
            }
            eprintln!("agentgrid: {e}");
            return ExitCode::FAILURE;
        }
    };

    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    let (opencode_reporter, claude_reporter, omp_reporter, health_rx) =
        dashboard::health::health_channel();

    // T04: bind the Claude listener and start the Claude adapter before
    // either the Claude or OpenCode adapter work begins. A bind/path failure
    // disables only Claude monitoring; the OpenCode dashboard continues
    // unchanged (FALLBACK-OK: claude.md R16 — listener unavailable is a
    // harmless, category-only outcome).
    let mut claude_handles: Vec<tokio::task::JoinHandle<()>> = Vec::new();
    if let Err(error) = start_claude_listener(&rt, tx.clone(), claude_reporter, &mut claude_handles)
    {
        eprintln!(
            "agentgrid: claude listener unavailable ({})",
            error.as_str()
        );
    }

    // T1's shared reporter constructor hands the same health channel to the
    // adapter; the adapter owns the receiving side of its observations.
    let adapter = Box::new(OpencodeAdapter::with_health_reporter(
        client,
        opencode_reporter,
    ));
    // `HarnessAdapter::run` spawns its own background tasks via an internal
    // `tokio::spawn`, which needs an active runtime context on this thread
    // even though `main` isn't `async` itself. `rt.enter()` provides that
    // for just this call, scoped to this block so the guard (which borrows
    // `rt`) is gone before `rt` itself is dropped further down.
    let _adapter_handle = {
        let _entered = rt.enter();
        adapter.run(tx)
    };

    // `--json` (T02) routes to the json_stream sink instead of the TUI,
    // through the identical setup above — pairing, Claude listener,
    // opencode adapter — so this is the same real-adapter proof the TUI
    // path gets, not a second discovery mechanism (R50).
    let result = if is_json_command() {
        rt.block_on(dashboard::json_stream::run(
            rx,
            health_rx,
            env!("CARGO_PKG_VERSION"),
        ))
    } else {
        // Native quota integration performs one startup discovery pass and
        // then starts the provider-neutral scheduler; `quota_refresh_tx` is
        // the shell's handle for the manual `r` refresh key
        // (`docs/specs/dashboard/interactions.md` R8.2). Only reached on
        // the TUI path (T02): quota is a physically separate feature
        // `json_stream`'s DTOs never surface (R31 excludes token/quota
        // details), not part of the pairing/adapter setup R50 requires
        // reuse of — and its Claude provider's macOS Keychain read blocks
        // indefinitely without a tty to answer an access prompt on, a
        // real, pre-existing condition (see this task's gate report)
        // `--json`'s non-interactive contract must never hit.
        let (quota_rx, quota_refresh_tx) = rt.block_on(dashboard::quota::spawn_native_poller());
        // Blocking, not async: the shell owns this thread with a classic
        // poll/tick terminal loop while the adapter's own tasks keep
        // running on the runtime's other worker threads (`shell::app`'s
        // own doc comment explains why).
        dashboard::shell::run(rx, quota_rx, quota_refresh_tx, health_rx)
    };

    // T04: stop the Claude listener and adapter tasks before the runtime
    // drops so their socket cleanup and shutdown are deterministic
    // (claude.md R16).
    for handle in claude_handles {
        handle.abort();
    }

    // The dashboard is exiting either way; tear the adapter's background
    // tasks down with the runtime rather than leaving them orphaned.
    drop(rt);

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("agentgrid: {e}");
            ExitCode::FAILURE
        }
    }
}

/// T04: the hook helper selects on the exact first argument only
/// (`claude.md` R11).
fn is_claude_hook_command() -> bool {
    std::env::args().nth(1).as_deref() == Some(dashboard::claude::command::HOOK_COMMAND)
}

/// T02: `--json` anywhere in argv selects `json_stream::run` over the TUI,
/// same style as `--icons=plain`/`--no-nerd-font` above (`resolve_icon_mode`)
/// rather than `is_claude_hook_command`'s exact-first-arg match — `--json`
/// is a mode flag alongside icon flags, not a distinct subcommand.
fn is_json_command() -> bool {
    std::env::args().any(|a| a == "--json")
}

/// T04: bind the Claude user-scoped listener and start both Claude tasks
/// (adapter + listener) before the OpenCode adapter, then return the bind
/// category on failure — the OpenCode dashboard continues either way.
fn start_claude_listener(
    rt: &tokio::runtime::Runtime,
    sink: tokio::sync::mpsc::UnboundedSender<dashboard::SessionEvent>,
    reporter: dashboard::health::ClaudeReporter,
    handles: &mut Vec<tokio::task::JoinHandle<()>>,
) -> Result<(), dashboard::claude::listener::ListenerError> {
    // Tokio's UnixListener::bind registers the socket with the runtime, so
    // enter the runtime before binding during synchronous main startup.
    let listener = {
        let _entered = rt.enter();
        dashboard::claude::listener::ClaudeListener::bind()?
    };
    reporter.set_bound(true);
    let (claude_tx, claude_adapter) = dashboard::claude::ClaudeAdapter::channel();
    // Both `run` calls spawn background tasks, which needs an active runtime
    // context on this thread; `rt.enter()` provides it for this block.
    let _entered = rt.enter();
    // The adapter task pushes provider-neutral events onto the shared sink —
    // the same channel the OpenCode adapter uses, consumed by the shell.
    handles.push(Box::new(claude_adapter).run(sink));
    handles.push(listener.run_with_health(claude_tx, reporter));
    Ok(())
}

/// T06 (R8, R13, R45, R49): writes one `error` record to stdout, flushed,
/// then returns `ExitCode::FAILURE` — reached only from the `--json`
/// startup/pairing-failure branch above; the TUI path's stderr-only
/// `eprintln!` in that same `match` arm is untouched (R50). `sequence` is
/// always `1` here: this fires before `json_stream::run` is ever called, so
/// no snapshot has been emitted yet on this process's stdout.
fn write_startup_error_and_exit(error: &dyn std::fmt::Display) -> ExitCode {
    let record = dashboard::json_stream::dto::build_error(
        1,
        env!("CARGO_PKG_VERSION"),
        error.to_string(),
        dashboard::snapshot::Timestamp::now(),
    );
    let stdout = std::io::stdout();
    let mut handle = stdout.lock();
    let write_result = serde_json::to_writer(&mut handle, &record)
        .map_err(std::io::Error::other)
        .and_then(|()| {
            use std::io::Write;
            handle.write_all(b"\n")?;
            handle.flush()
        });
    if let Err(write_err) = write_result {
        eprintln!("agentgrid: failed to write startup error record: {write_err}");
    }
    ExitCode::FAILURE
}

async fn connect() -> Result<opencode_client::Client, Box<dyn std::error::Error + Send + Sync>> {
    let bin = opencode_client::resolve_bin();
    let creds = opencode_client::pair(&bin).await?;
    let client = opencode_client::Client::new(bin, creds);
    client.health().await.map_err(|e| {
        format!("GET /api/health failed: {e} — is `opencode2 service start` running?")
    })?;
    Ok(client)
}
