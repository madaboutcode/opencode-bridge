# T07 — gate report

**Conformance:** yes — the reviewer's explicit verdict, verbatim: "T07 review complete: PASS. No release findings (High/Medium/Low) against sealed contract/profile." and, as a verdict separate from its findings, "implementation conforms; your 18/18 smoke + scoped cargo check evidence supports acceptance."

**Calibration:** delivery profile version 1 (approved 2026-09-22) · contract version 2 · Review Frame version 2 ("As of: contract version 2") — frame checked before coding: the contract declares contract version 2 and its Review Frame declares "As of: contract version 2", so they agree, and the profile the contract names (`delivery-profile.md`) is version 1.

**Passes:** 1. The reviewer was spawned before any code existed; its first reply was exactly `READY FOR REVIEW` and carried no finding. It read the contract, the profile, the cited source authority, the landed T03/T05/T06 modules, and the `code-quality` skill, then reviewed the settled artifact and closed with PASS. No second pass was needed, and the two-pass cap was never approached.

**Residuals:** none.

**Deferred:** none. `tasks/2026-09-21-agentgrid-omp-harness/deferred.md` is byte-identical to its pre-task state ("No findings deferred yet.") and is therefore not staged: no finding was credible-but-out-of-scale, so there is nothing to append, and the profile's deferral posture requires a concrete scenario, consequence, assumption, and promotion trigger before anything is recorded.

**Skipped:** none — nothing was raised below the depth line, because nothing was raised at all.

**Challenges / contested dispositions:** none. The reviewer raised no profile or Frame challenge and contested no classification.

## Reviewer identity and binding

| | |
|---|---|
| Reviewer | `T7Implementer.T07ReviewerLunaHigh` — registered agent `luna-high` (transcript `history://T7Implementer.T07ReviewerLunaHigh`) |
| Reviewer-reported route | the reviewer did not restate a model selector in its messages; the registered binding `luna-high` → `openai-codex/gpt-5.6-luna:xhigh` is the run config's reviewer route, confirmed by the implementer **before coding** at `~/.omp/agent/agents/luna-high.md` (`model: "@luna"`, `thinking-level: high`) resolved through `~/.omp/agent/config.yml`'s `modelRoles.luna: openai-codex/gpt-5.6-luna:xhigh`. The `xhigh` suffix is not separately exposed in-session — the same limitation the T03, T04, and T05 reports recorded for this same binding. No substitute reviewer was used and no route failure occurred. |
| Implementer | `T7Implementer` — `deepseek-flash`, a distinct agent instance from the reviewer; it never reviewed its own work |
| Lens | `code-quality`, read and applied by the reviewer before reviewing |
| Binding sources given | the contract file path and the delivery-profile path only — no re-inlined text, no suspected defects, no checklist, no leading questions |
| Workspace | `/Users/ajeesh/Library/Application Support/workspace-manager/79671c27-omp-t7`, branch `omp-t7`, base tip `5516986` |
| Spawn timing | spawned before any code existed; its first and only pre-handover output was `READY FOR REVIEW` |

Order of record, stated plainly: the reviewer was spawned before coding, as the loop requires, and it produced no verdict until handover. It was given scope (which files changed and what the feature does), not judgment, and it was told the frame governs disposition and budget only and may not suppress discovery.

## Frame check, before coding

- The contract declares **contract version 2**; its Review Frame declares **"As of: contract version 2"** — they match.
- The profile the contract names, `delivery-profile.md`, is **version 1** (approved 2026-09-22) and was read directly.
- The cited source authority was read: `PLAN.md` §§7–9, §11 T7, §12 G5, §§13–14, and `docs/specs/dashboard/omp.md` R18, R23–R24, together with the landed T03 (`omp/listener.rs`, `omp/wire.rs`, `omp/path.rs`), T04 (`omp/state.rs`), T05 (`omp/mod.rs`, `omp/mapper.rs`), and T06 (`health.rs`) code that T07 consumes.

## What was built

Two files, both owned by this contract, and nothing else.

`crates/dashboard/src/main.rs` — three hunks inside the runtime-wiring region only:

1. `start_omp_listener`, a sibling of the existing `start_claude_listener`, with the contract's exact skeleton signature `(rt, core_sink, reporter, handles) -> Result<(), ListenerError>`.
2. Its call in `main`, placed after the Claude listener block and before the OpenCode adapter is constructed.
3. An abort loop over the retained omp handles in the shutdown block, after the existing Claude abort loop and before `drop(rt)`.

`crates/dashboard/src/lib.rs` — `pub mod omp;` in module order (between `naming` and `opencode`) plus the module-map prose line describing `omp` as the opt-in omp relay adapter, harness-specific and physically separate, consuming only the shared adapter/snapshot boundary and the shared health channel. No re-export was added: the runtime reaches `dashboard::omp::OmpAdapter`/`dashboard::omp::listener::OmpListener` by path, which is all it needs.

Seven readings worth preserving, because a later reader must be able to audit them:

1. **Exactly one ingress pair, and no wrapper.** The function makes one `OmpAdapter::channel()` call — T05's bounded 32-slot `Sender<ReceivedRecord>`/receiver pair — and spawns `Box::new(adapter).run(core_sink)` with the *clone of the existing unbounded* core `SessionEvent` sender passed in by `main`. No second channel, no queue, no capacity, no bridge task, no sink adapter, and no bounded substitute for the core sink.
2. **`core_sink` is the shared sink, not a new one.** `main` passes `tx.clone()` from the one unbounded channel the OpenCode and Claude adapters also use; T07 adds no per-harness sink.
3. **Bound is reported only after a successful bind.** `OmpListener::bind()?` runs first, and `reporter.set_bound(true)` runs only on the `Ok` path; a failed bind returns the category and leaves both `omp_bound` and `omp_alive` false, which T06's `derive_omp` renders `Unavailable` (`omp-off`). The listener task itself reports aliveness for exactly as long as its accept loop runs.
4. **Startup order is structural, not incidental.** The call sits after pairing/health and after the Claude listener, and before the OpenCode adapter is constructed and before `json_stream::run`/`shell::run`.
5. **Degradation is category-only and omp-only.** The stderr line is a fixed prefix plus the error variant's name; `ListenerError`'s three variants carry no field, so no path, payload, or OS error text can be printed. The call site's comment cites `omp.md` R18/R23/R24 with a `FALLBACK-OK` marker, matching the Claude block's own convention one line above it.
6. **Both handles are retained and aborted before the runtime drops.** `handles.push(...)` twice, and the shutdown loop aborts both before `drop(rt)`, so the listener's `Drop` (T02's identity-checked socket cleanup) runs while the socket is still the one it bound. Abort is best-effort and cannot convert a normal exit into a failure; nothing fabricates `Gone` for an active session.
7. **Two `rt.enter()` scopes, both required.** `UnixListener::bind` registers the socket with the runtime, and both `run` calls `tokio::spawn`; each is entered for exactly the block that needs it, so the guard is gone before `rt` is dropped.

## Exact hunks

`main.rs` — the call site (the only new code in the startup region):

```rust
    // T07: bind the omp listener and start the omp adapter before either the
    // OpenCode adapter work or the shell/JSON run begins. A bind/path failure
    // disables only omp monitoring — the header reports `omp-off` — and every
    // other harness continues (FALLBACK-OK: `omp.md` R18/R23/R24 — the
    // listener's error enum carries no path, payload, or OS error text).
    let mut omp_handles: Vec<tokio::task::JoinHandle<()>> = Vec::new();
    if let Err(error) = start_omp_listener(&rt, tx.clone(), omp_reporter, &mut omp_handles) {
        eprintln!("agentgrid: omp listener unavailable ({:?})", error);
    }
```

`main.rs` — the function:

```rust
fn start_omp_listener(
    rt: &tokio::runtime::Runtime,
    core_sink: tokio::sync::mpsc::UnboundedSender<dashboard::SessionEvent>,
    reporter: dashboard::health::OmpReporter,
    handles: &mut Vec<tokio::task::JoinHandle<()>>,
) -> Result<(), dashboard::omp::listener::ListenerError> {
    let listener = {
        let _entered = rt.enter();
        dashboard::omp::listener::OmpListener::bind()?
    };
    reporter.set_bound(true);
    let (ingress_tx, omp_adapter) = dashboard::omp::OmpAdapter::channel();
    let _entered = rt.enter();
    handles.push(Box::new(omp_adapter).run(core_sink));
    handles.push(listener.run(ingress_tx, reporter));
    Ok(())
}
```

(Comments elided here for width; they are in the committed file and are quoted in reading 5 above.)

`main.rs` — the shutdown hunk, immediately after the existing Claude abort loop:

```rust
    for handle in omp_handles {
        handle.abort();
    }
```

`lib.rs`:

```rust
pub mod omp;
```

plus the module-map sentence: "`omp` (T05) is the opt-in omp relay adapter — also harness-specific, also physically separate, consuming only that same shared adapter/snapshot boundary and the shared health channel (`docs/specs/dashboard/omp.md`)."

T06's destructuring hunk at `main.rs:86-87` is untouched; it is consumed exactly as written, and the `unused variable: omp_reporter` warning T06 deliberately left standing is gone because this hunk now consumes the binding.

## Evidence

Throwaway only — no workspace-wide build, test, lint, or format was run, no committed test was added (T09 is the sole new-committed-test owner), and no T09 test module was stubbed.

| Command (scoped) | Result |
|---|---|
| `cargo check -p dashboard` (lib + bin) | green, **zero warnings** |
| `rustfmt --edition 2021 --check crates/dashboard/src/main.rs` | clean |
| `rustfmt --edition 2021 --check --config skip_children=true crates/dashboard/src/lib.rs` | clean |
| throwaway `/tmp/t07/drive.py` (outside the repo; never committed) driving the real `agentgrid --json` binary | **18/18 checks passed** |

### Runtime/socket proof (the contract's acceptance evidence)

The driver runs the **real built binary** (not a replica of the wiring) against a throwaway fake `opencode2` pairing script and a throwaway HTTP server, with `HOME` sandboxed and `AGENTGRID_OMP_SOCKET` pointed at a throwaway path. Three scenarios:

| Scenario | What it demonstrates |
|---|---|
| **A — healthy bind** | the socket appears at the wired path; a malformed line plus a real `session_hello` + `snapshot` checkpoint sent over the real socket reach the shared core sink and are emitted by the JSON stream; the ordering evidence below; SIGTERM exits 0 with a `shutdown` record and removes exactly the socket the listener bound |
| **B — `BindFailed`** (socket parent directory absent) | stderr is `agentgrid: omp listener unavailable (BindFailed)`, no socket is created, the process stays alive and the JSON stream keeps emitting, and SIGTERM still exits 0 |
| **C — `EndpointRefused`** (a regular file at the socket path) | stderr is `agentgrid: omp listener unavailable (EndpointRefused)`, the non-socket endpoint is left byte-identical (never deleted), and the process still exits 0 |

Startup-ordering evidence is taken by the fake server itself, not by the driver's polling, so it is deterministic:

| Check | Observation |
|---|---|
| omp binds **after** pairing/health | at the `/api/health` request the omp socket did not exist |
| omp binds **before** opencode adapter work | at the adapter's first southbound request (`/api/session?limit=500`) the omp socket did exist |

The end-to-end JSON evidence, verbatim from stdout:

```
{"schema_version":3,"type":"snapshot","sequence":1,..."sessions":[]...}
{"schema_version":3,"type":"snapshot","sequence":2,..."sessions":[{"id":"omp:relay-1","source":"omp","project_id":"536eb35d90ffd185",...}]...}
{"schema_version":3,"type":"shutdown","sequence":3,...}
```

with `EXIT 0`. Sequence 2 is the proof that the wiring carries real omp traffic across the whole chain — socket → listener → bounded ingress → adapter → shared unbounded core sink → `json_stream` — and that the omp session is a first-class session of the existing stream. The healthy-path stderr contained no omp line at all.

The adapter's own Tier A log corroborates the ingress path from the other side: `WARN receive_drop category="malformed json"` for the bad line, then `INFO state_transition session_key=SessionKey(0) event_kind="SessionCheckpointObserved" publication="Snapshot"` — a malformed client line is dropped category-only and the following valid records are still admitted and published.

Not claimed by this evidence: the bounded channel's 32-slot saturation behaviour and the per-record mapping rules are T03/T05's, already proven by their own gate reports; T07's contribution is the wiring, and what is proven here is that the wired chain works, degrades only omp, and cleans up.

### Inter-task run state (not a T07 defect, not fixed here)

`cargo check -p dashboard --all-targets` fails on the four `#[cfg(test)]` module hooks T05 deliberately declared in `omp/mod.rs`:

```
error[E0583]: file not found for module `mapper_tests`  (omp/mod.rs:89)
error[E0583]: file not found for module `path_tests`    (omp/mod.rs:91)
error[E0583]: file not found for module `state_tests`   (omp/mod.rs:93)
error[E0583]: file not found for module `wire_tests`    (omp/mod.rs:95)
```

Those files are T09's to create, so the `lib test` target cannot compile until T09 lands. This is a sequencing property of the run, not a regression from this hunk: the modules were declared by T05 and are unreachable from the crate root until `pub mod omp;` exists, which is exactly this task's one-line change. T07's boundaries forbid stubbing T09's files, so the state is recorded here for the conductor. The lib and bin targets — everything T12's build gate and the runtime need — compile clean, and no warning is emitted at all, including none from the T04 `on_disconnect`/`is_owner` seam T05 flagged as a `-D warnings` risk: the landed T04 v2 at the run tip (`5516986`, "T04: remove unreachable disconnect seam") removed that seam, so no uncalled `pub` method remains under the private `omp::state` module.

## Behavior and scope checks

- **Channel identity** — the ingress sender is T05's bounded `mpsc::Sender<ReceivedRecord>` at its own 32-slot capacity; the core sink remains the pre-existing unbounded `UnboundedSender<SessionEvent>`. Neither is replaced, wrapped, or described as saturation-capable.
- **Startup semantics** — logging init, the `claude-hook` special case, icon-mode resolution, runtime construction, pairing/health, and the Claude listener block are untouched; the OpenCode adapter's construction and the shell/JSON branch are untouched. The omp block sits between them.
- **Degradation** — a bind/path/start failure leaves omp `Unavailable` (`omp-off`) and changes nothing else; the throwaway proved the process continues and the JSON stream keeps emitting in both failure categories.
- **Shutdown** — both omp tasks are aborted before `drop(rt)`; the owned socket is removed and a non-owned endpoint is preserved; no `Gone` is fabricated; a normal exit stays a normal exit.
- **No configuration I/O** — nothing is read or written from any omp configuration; the only environment read is T02's own path resolution, which the listener owns.
- **T06 boundary** — `health.rs` is untouched and its destructuring hunk is consumed exactly as landed.
- **No unrelated refactor** — the `main.rs` change is the imports (none were needed), the handles/start call, the shutdown loop, and `start_omp_listener`; nothing else in the file moved.
- **No new tests, no stubs** — no test file, module, fixture, or dead-code suppression was added.

## Findings and dispositions

The reviewer returned an empty findings list on pass 1 together with an explicit conformance verdict: no High, Medium, or Low finding against the sealed contract and profile. Nothing was fixed, skipped, deferred, or rejected, and no classification was contested. Its own summary of the review:

> main.rs binds before adapter work, consumes distinct bounded ingress and shared unbounded sink, retains/aborts exactly both handles before runtime drop; bind failure leaves independent health unavailable and only category-only stderr; lib export/docs are in scope.

## Final verdict

**PASS.** One pass, clean: no defect above the depth line, no residual, no deferred or rejected finding, no profile or Frame challenge, no contested classification. The loop closed on pass 1, so no pass-2 verification was needed, and the reviewer is torn down with the task boundary.

## Commit

**Commit:** `T07: wire omp runtime` — **hash pending bookkeeper reconciliation.**

Staged files, exactly three and nothing else: `crates/dashboard/src/main.rs`, `crates/dashboard/src/lib.rs`, and this report. Never `git add -A`/`-u`. `deferred.md` is not in the commit because it did not change (no finding was deferred, so its text is still exact and an unchanged file is not part of a change). The workspace's pre-existing dirt — the modified `docs/specs/CLAUDE.md`, `docs/specs/README.md`, `PLAN.md`, `decisions.md`, the uncommitted deletions of `gates/T03-report.md` and `gates/T04A-report.md`, and the untracked OAuth/spike files — was left untouched and unstaged.

The report is committed as written and never edited afterwards, so it cannot name its own commit; the bookkeeper reconciles the hash. The report is mirrored byte-for-byte into the source run-dir `gates/` directory after the commit.

Throwaways never entered the repo: the driver, the fake pairing script, the fake server, the sandbox homes, and the copied binary all live under `/tmp/t07/`, and the built artifact stayed in the workspace's own `target/`.
