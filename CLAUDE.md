# opencode-mcp

Cargo workspace (resolver 2) with 3 crates. `SPEC.md` is the bridge's
functional spec; `docs/specs/dashboard/` is the dashboard's design spec.

## Project Map

| Path | What |
|------|------|
| `crates/opencode-client/` | Shared lib: opencode2 auth/pairing, session HTTP calls, raw SSE primitive. No TUI, no MCP deps |
| `crates/opencode-bridge/` | MCP stdio server binary (`opencode-bridge`) — drives opencode2, async callbacks to Claude Code |
| `crates/dashboard/` | Ratatui TUI binary (`agentgrid`) — watches sessions across projects/harnesses |

> History: the TUI binary was renamed `dashboard` → `agentgrid`. The crate,
> lib name (`dashboard::…`), and `DASHBOARD_*` env vars are unchanged for
> compat. Pre-rename docs (`docs/specs/`, `tasks/`) say `dashboard` and mean
> this binary.
| `docs/specs/` | Dashboard specs — see `docs/specs/CLAUDE.md` (read before writing specs) |
| `tasks/` | Plans, requirements, handoffs (working notes, not spec) |

## Commands

- Build: `make build` (or `cargo build --workspace`)
- Release + install: `make install` (to `~/.local/bin/`, override with `PREFIX=`)
- Test: `make test` (or `cargo test --all`)
- Lint: `make clippy` (`cargo clippy --all-targets -- -D warnings`)
- Format: `make fmt` / `make fmt-fix`
- MSRV: Rust 1.75. CI runs on SemVer tag push only (`vMAJOR.MINOR.PATCH`) + manual dispatch.

## Shared Conventions

- Lean deps: no MCP SDK (hand-rolled JSON-RPC), single `Box<dyn Error+Send+Sync>` alias, no error-handling crate.
- Spec R-numbers are stable identifiers — cite them in code comments, never renumber.
- Specs describe consumer-observable behavior, never internals.

## Domain Language

- **Harness**: A coding-agent tool the dashboard can watch (opencode, Claude Code). _Avoid_: backend, provider (means LLM provider here), integration
- **HarnessAdapter**: The boundary each harness implements — watches its harness its own way, emits session snapshots. _Avoid_: driver, plugin
- **SessionSnapshot**: One session's whole current state (upsert, not event). Adapters push snapshots; core keeps latest per session.
- **AttentionState**: A session's urgency badge — `Running` / `Blocked` / `NeedsYou` / `Idle`. Driven by harness-reported fact, not prose-guessing.
- **Project identity**: Canonical git toplevel of the session's working dir, else the canonicalized dir itself.
- **Origin**: Label identifying which client session launched bridge work (`cc-bridge:<origin>`). A label, never a capability — rediscovered sessions never auto-notify.

## Design & Documentation

- Before implementing any feature touching multiple components, check for a `DESIGN.md` next to the code and follow its decomposition.
- Keep module `CONTRACT` blocks (`GUARANTEES`/`EXPECTS`) in sync with the relevant `DESIGN.md` and spec R-numbers.
- When conventions or constraints change, update `CONTRACT` blocks and specs too.

## Testing

- Pure unit tests run via `cargo test`; live southbound/smoke tests are manual (see `SPEC.md` §6).
- Test contracts: every `GUARANTEE`, `EXPECTS` violation, and failure behavior gets a test.
- Don't stats-pad — new features need new tests exercising the new code path.

## Constraints

- Don't add disk state to the bridge (server is source of truth; registry is in-memory).
- All logs → stderr. stdout is the MCP protocol channel — one stray byte corrupts it.
- Core never sees raw harness wire format — all interpretation lives in the adapter.
- Don't add deps without justification (affects all crates).

## Verification

- `make build && make test && make clippy && make fmt` must pass.
- If spec behavior changes, update `SPEC.md` / `docs/specs/` in the same change.
