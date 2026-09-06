# Implementation Plan: Dashboard-Native Quota M2

## 1. Purpose

Complete the native quota cutover. The dashboard will construct the three
in-scope providers, perform startup discovery, drive them through T05's
scheduler, and pass the scheduler's `Vec<AccountQuota>` watch snapshot to the
existing render layer. The obsolete OpenQuota SQLite reader and its dependency,
tests, and example will be removed in the same cutover.

## 2. File Tree

```text
crates/dashboard/src/main.rs                         (update startup wiring)
crates/dashboard/src/quota/mod.rs                   (replace old poller with registry startup)
crates/dashboard/src/shell/app.rs                   (consume native watch snapshot)
crates/dashboard/src/lib.rs                         (update quota module documentation)
crates/dashboard/Cargo.toml                         (remove rusqlite)
crates/dashboard/src/quota/{store.rs,store_tests.rs,mod_tests.rs} (delete)
crates/dashboard/examples/quota_dump.rs             (delete)
```

The render layer remains unchanged: it already consumes `Vec<AccountQuota>`.
The provider and scheduler modules remain unchanged unless compilation exposes
an integration-only contract mismatch.

## 3. Data Models

The existing T01/T05/T06 types remain the integration contract:

```rust
watch::Receiver<Vec<AccountQuota>>

pub async fn spawn_native_poller() -> watch::Receiver<Vec<AccountQuota>>
```

The registry contains exactly these providers, each behind the existing trait
object boundary:

```rust
Arc<dyn Provider + Send + Sync>
```

- `ClaudeProvider::default()` with provider id `claude`
- `CodexProvider::default()` with provider id `codex`
- `OpenCodeGoProvider::default()` with provider id `opencode-go`

No new quota model or provider API is introduced in M2.

## 4. Orchestration

`quota::spawn_native_poller()`:

1. Construct the three concrete providers and place them in the scheduler's
   provider registry.
2. Run `Scheduler::discover_all(Utc::now()).await` once at startup. A provider
   discovery error is isolated by the scheduler and does not prevent other
   providers from producing rows.
3. Pass the discovered states to `Scheduler::spawn` and return its
   `watch::Receiver<Vec<AccountQuota>>`.

`main`:

1. Start the native quota poller on the existing Tokio runtime before entering
   the synchronous shell loop.
2. Pass the receiver to `shell::run`.
3. Do not resolve `$DASHBOARD_OPENQUOTA_DB`, open SQLite, or start the removed
   cache poller.

`App`:

1. Store the native receiver instead of the old `ProviderQuota` receiver.
2. On every frame, borrow and clone the latest `Vec<AccountQuota>` snapshot.
3. Pass that snapshot directly to `mosaic::draw`; an absent receiver in unit
   tests continues to mean an empty quota band.

## 5. Boundaries

### IN SCOPE

- Register Claude, Codex-via-opencode, and OpenCode Go.
- Wire startup discovery and the scheduler watch channel into the shell.
- Make the render layer display the latest scheduler snapshot.
- Remove the OpenQuota SQLite reader, old quota types, old poller tests, and
  obsolete evidence example.
- Remove `rusqlite` from the dashboard crate if no remaining source uses it.
- Run whole-workspace tests and the required live runtime smoke check.

### OUT OF SCOPE

- No changes to provider HTTP, credential parsing, scheduler state transitions,
  or quota-band rendering rules.
- No mid-session full account rescan; startup-only discovery remains the design.
- No edit to `docs/specs/dashboard/interactions.md`; its R8 correction remains
  the tracked writing-specs deferral.
- No committed golden render updates during this milestone.

### MUST NOT CHANGE

- The `Provider`, `AccountQuota`, `RowState`, and `Scheduler` contracts.
- The provider-specific modules or their credential-store read-only behavior.
- The `mosaic::draw` quota-band interface and existing render semantics.
- The existing dashboard adapter and terminal lifecycle.

### MUST FOLLOW

- Keep provider construction at the registry boundary; `scheduler.rs` must
  remain provider-neutral.
- Keep credential discovery on `spawn_blocking` through the existing scheduler
  path and keep HTTP polling asynchronous.
- Keep per-account state and provider-failure isolation unchanged.
- Treat a missing or unreadable provider store as that provider producing no
  rows, not as a process-wide startup failure.
- Preserve the runtime smoke requirement: green tests alone do not close M2.

## 6. Pre-Decisions

### Decision: Registry location

Options: construct providers in `main.rs`; construct them in `quota::mod.rs`;
introduce a new registry module.

Choice: `quota::mod.rs` owns `spawn_native_poller()` and the provider list.

Rationale: provider construction is quota integration infrastructure, while
`main.rs` should only start the subsystem and pass its public channel onward.
This keeps the shell and binary unaware of concrete provider types and keeps a
future provider addition to one registry line.

### Decision: Receiver optionality in the shell

Options: require a receiver in `App::new`; make `shell::run` require one;
retain an optional receiver for unit-test construction.

Choice: retain `Option<watch::Receiver<Vec<AccountQuota>>>` inside `App` and
accept the native receiver at the `shell::run` boundary.

Rationale: production always supplies the receiver, while existing render and
shell unit tests can remain focused and construct `App::new()` without a Tokio
channel. No old `ProviderQuota` type remains in this option.

### Decision: Startup discovery failure

Options: fail dashboard startup; omit only the failing provider; publish a
synthetic failure row.

Choice: omit the failing provider's rows.

Rationale: `Scheduler::discover_all` already implements the design's provider
failure isolation. A synthetic row would require inventing an account identity
and state not supplied by discovery.

## 7. Testing Strategy

- **FEATURE TEST:** add an app-level test that publishes a fixture
  `AccountQuota` through a native `watch::Receiver`, renders one frame, and
  asserts the account label and quota-band content appear in the terminal
  buffer. This fails if the receiver is not wired into `mosaic::draw`.
- Keep the existing scheduler and provider unit suites unchanged and run them
  through `cargo test -p dashboard`.
- Run `cargo check --all-targets` and `cargo clippy --all-targets -- -D warnings`.
- Run the workspace command required by the plan: `cargo test --all`.
- Verify removal mechanically with searches for `ProviderQuota`,
  `default_db_path`, `spawn_poller`, `read_all`, `rusqlite`, and
  `quota_dump` under the dashboard crate; only native scheduler references
  may remain.
- Run the dashboard against this machine's actual local credential stores and
  verify visible real account rows for Claude, OpenCode Go, and the available
  OpenAI accounts. Record the command, account labels observed, and any
  provider legitimately absent because its store has no account.

## 8. Verification Checkpoints

| After step | Verify by | Fail action |
|---|---|---|
| Registry and native startup helper | `cargo check -p dashboard` | Fix provider trait-object or startup wiring before shell changes |
| Shell receiver integration | Feature test plus `cargo test -p dashboard` | Fix snapshot ownership/render path before deleting old code |
| Old reader removal | Dashboard-wide searches and `cargo check --all-targets` | Remove remaining imports, tests, examples, or dependency edges |
| Full cutover | `cargo test --all` and clippy | Fix root cause; do not proceed to runtime check on a broken build |
| Runtime behavior | Live dashboard run with real rows | Investigate startup, credentials, scheduler, or rendering before M2 sign-off |

## 9. Migration Notes

### Code migration

- The dashboard stops supporting `DASHBOARD_OPENQUOTA_DB` and the OpenQuota
  cache schema as a data source.
- Existing in-process users of `dashboard::quota::ProviderQuota` are limited
  to the dashboard shell and obsolete example; remove those references in the
  same change rather than maintaining a compatibility bridge.

### Data migration

- None. The removed SQLite cache is external runtime input, not dashboard-owned
  persisted data.

### Rollback

- The pre-M2 commit `c15a7e9` remains the rollback point. Do not preserve the
  old reader in the new implementation as a fallback path; that would conceal
  an integration failure and violate the native-quota cutover boundary.

## 10. Acceptance Criteria

- [ ] The runtime registry contains Claude, Codex-via-opencode, and OpenCode Go.
- [ ] Startup discovery runs once and the scheduler publishes
  `Vec<AccountQuota>` on a watch channel.
- [ ] The shell receives that channel and the quota band renders its latest
  rows instead of an unconditional empty vector.
- [ ] The old `quota/{mod,store}.rs` reader implementation is gone, along with
  its tests, example, exports, and unused `rusqlite` dependency.
- [ ] Provider-neutral scheduler and render modules contain no concrete
  provider wiring.
- [ ] The feature verification test proves a receiver snapshot reaches the
  rendered band.
- [ ] `cargo check --all-targets`, clippy, and `cargo test --all` pass.
- [ ] The live dashboard smoke check shows real rows for this machine's
  discovered accounts, with any absent provider explained by its local store.
- [ ] No `renders/*.txt` files are committed.

## 11. Task Breakdown

### Task 1: Register native providers and start scheduler

- **What:** Add `spawn_native_poller()` in `quota/mod.rs`, construct the three
  providers, run startup discovery, and start `Scheduler::spawn`. Replace the
  old `main.rs` OpenQuota poller startup with this native receiver.
- **Files:** `crates/dashboard/src/quota/mod.rs`, `crates/dashboard/src/main.rs`
- **Depends on:** none
- **Agent:** luna-high
- **Verify:** `cargo check -p dashboard`

### Task 2: Feed native snapshots into the app

- **What:** Replace the old receiver and `ProviderQuota` plumbing in `shell`;
  render the latest native snapshot, and add the feature verification test.
- **Files:** `crates/dashboard/src/shell/app.rs`,
  `crates/dashboard/src/shell/app_tests.rs`
- **Depends on:** Task 1
- **Agent:** luna-high
- **Verify:** feature test and `cargo test -p dashboard`

### Task 3: Remove the OpenQuota cache path

- **What:** Delete the old store module and its tests/example, remove exports,
  stale module documentation, and the now-unused `rusqlite` dependency.
- **Files:** `crates/dashboard/src/quota/store.rs`,
  `crates/dashboard/src/quota/store_tests.rs`,
  `crates/dashboard/src/quota/mod_tests.rs`,
  `crates/dashboard/examples/quota_dump.rs`,
  `crates/dashboard/Cargo.toml`, `crates/dashboard/src/lib.rs`
- **Depends on:** Task 2
- **Agent:** luna-high
- **Verify:** dashboard-wide removal searches and `cargo check --all-targets`

### Task 4: Close M2 verification

- **What:** Run the full workspace test/check/clippy gates and perform the
  required live dashboard smoke check against real local accounts. Record the
  observed evidence in the M2 gate report before committing.
- **Files:** `tasks/2026-09-07-dashboard-native-quota-m2-gate.md`
- **Depends on:** Task 3
- **Agent:** luna-high
- **Verify:** all acceptance criteria and the live-row smoke check pass

## Dependency Graph

```text
Task 1 -> Task 2 -> Task 3 -> Task 4
```
