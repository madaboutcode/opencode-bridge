# dashboard (`agentgrid` binary)

TUI (`agentgrid` binary) watching coding-agent sessions across projects.
Design spec: `docs/specs/dashboard/` (start at `overview.md`).
Module map: `src/lib.rs` module doc. Claude adapter design:
`src/claude/DESIGN.md`.

> Naming change: the binary was `dashboard`, now `agentgrid`. Crate/lib name
> (`dashboard::…`) and `DASHBOARD_*` env vars (`DASHBOARD_ICONS`,
> `DASHBOARD_CLAUDE_SOCKET`) are unchanged for compat. Pre-rename
> specs/tasks say `dashboard` and mean this binary.

## Commands

- Build: `cargo build -p dashboard`
- Run: `agentgrid` (needs `opencode2 service start`; pairs via `opencode_client::pair` before touching the terminal)
- Icons: `--icons=plain` / `DASHBOARD_ICONS=plain` for non-Nerd-Font terminals
- Quota: `DASHBOARD_DISABLE_QUOTA=claude,codex` (or `all`) skips native quota provider polling on the TUI path — avoids `ClaudeProvider`'s macOS Keychain prompt hanging in CI/tests
- JSON stream failure injection: `DASHBOARD_JSON_INJECT_FAILURE=channel-closed` forces `agentgrid --json`'s R9 unrecoverable-runtime-failure path (adapter event channel disconnect) on the next turn — test-only, no effect when unset
- Claude hook mode: first arg `claude-hook` runs the short-lived hook helper, not the TUI

## Conventions

- Harness-agnostic core: `adapter` / `snapshot` / `project_identity` / `naming` / `mosaic` / `shell` never touch harness wire format. `opencode` / `claude` / `quota` are harness-specific and physically separate.
- `CONTRACT` + `GUARANTEES` / `EXPECTS` doc blocks atop each module, synced to `DESIGN.md` and spec R-numbers.
- Adapters push whole-state `SessionEvent::Snapshot` upserts (or `Gone`); core keeps latest per `SessionId` (harness + native id). No incremental events.
- `mosaic/palette.rs` owns every color and glyph — don't hardcode elsewhere.
- Needs-you vs blocked: harness-reported fact, never the `looks_like_question` text heuristic where a real signal exists.

## Design & Documentation

- Before multi-component features, read `src/claude/DESIGN.md` (Claude side) and the relevant `docs/specs/dashboard/*.md`.
- Keep `CONTRACT` blocks and `DESIGN.md` in sync with the spec when behavior changes.
- Visual/implementation choices go through a spike with real-ANSI renders in the user's terminal — not text mockups.

## Testing

- `tests/` files carry their own `CONTRACT` headers (e.g. `claude_adapter.rs`, `claude_runtime.rs`) — new adapter behavior needs a test there.
- Test contracts: every `GUARANTEE`, `EXPECTS` violation, and failure behavior gets a test.
- Staleness rule: no session may go silently stale — push-only adapters rely on time-since-last-snapshot, not a reconcile sweep.

## Constraints

- TUI lifecycle: alternate screen + raw mode + hidden cursor with Drop/panic restore; `poll(250ms)` + `KeyEventKind::Press` only.
- Project color on one small element only (never whole card/border); identity colors must not overlap urgency colors.
- Below `40×12` viewport: centered `terminal too small` panel, never slivers.
- `HarnessKind` is an open string newtype, not an enum — new harnesses need no core-type change.

## Verification

- `cargo test -p dashboard && cargo clippy -p dashboard --all-targets -- -D warnings && cargo fmt --check`
- If spec behavior changes, update `docs/specs/dashboard/` in the same change.
