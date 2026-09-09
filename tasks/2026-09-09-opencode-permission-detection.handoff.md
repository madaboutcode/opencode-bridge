# opencode permission-prompt detection (agentgrid) — Handoff

> Living document — Section 1 is current truth (rewrite each session), Section 2 is
> append-only history. Maintained via the session-continuity skill.

## Section 1: Current State

### Orientation
Make agentgrid's opencode adapter surface a genuinely-pending opencode
"Permission required" TUI gate as `NeedsYou(Permission)` instead of plain `Running`
(the incident in Ajeesh's screenshots: session `external-secret-materialization`
sat at opencode's own permission prompt while the tile read `running 1m`).
**Status: implementation complete, lead-reviewed, both review findings closed by a
finisher agent, full gate re-run green (build / 609+71+20 tests / clippy `-D
warnings` / fmt) — verified again during this handoff.** Nothing is committed yet.
**Next action: stage and commit the diff** (9 modified + 3 untracked files below),
then send the advisor-2 cycle-close report.

### Map — read in this order
| Priority | File / section | What to look for |
|----------|----------------|------------------|
| Read closely | `/Users/ajeesh/projects/madaboutcode/opencode-mcp/tasks/2026-09-09-opencode-permission-detection.design.md` | Owns the whole design — problem model (§1), `PermissionLane` contracts (§7, incl. generation-fencing + the N-bound failure model), assumptions-with-fallbacks (§8), validation scenarios incl. the sweep-discovery case (§9), pre-existing reject→Idle gap flagged for Ajeesh (§10). Revision note (§0) records the withheld verdict's 5 findings — all closed. |
| Read closely | `crates/dashboard/src/opencode/mapper_permission.rs` + `mapper_permission_tests.rs` (untracked, new) | The `PermissionLane` implementation. Constants chosen: `MAX_PENDING_PERMISSIONS_PER_SESSION = 256`, `PERMISSION_RECONCILE_FAILURE_BOUND = 3`. |
| Read closely | `git diff` on `crates/dashboard/src/opencode/mapper.rs` (+359) and `opencode/mod.rs` (+110) | seq-gate early-return guards now emit `log_dropped_frame(guard, kind)`; dispatch + sweep/reconcile wiring; named allowlist check ordering. |
| Skim | `git diff` on `crates/opencode-client/src/opencode.rs` (`get_permissions`, +123), `opencode-client/src/lib.rs`, `snapshot.rs` | New `GET /session/{id}/permission` client method; doc comment states exactly what was live-tested. |
| Skim | `git diff` on `crates/dashboard/src/logging/{DESIGN.md,mod.rs,mod_tests.rs}` | Adds the advisor's deferred second-pass items (`log_dropped_frame`, DESIGN.md "standing rule" paragraph) + `log_permission_decision`. |
| Reference | `crates/dashboard/src/logging/DESIGN.md` (committed `f923c48`) | The two-tier logging this feature builds on — Tier A keys-not-values, Tier B raw, rotation, failure handling, correlation. |
| Reference | `tasks/2026-09-07-dashboard-permission-attention.{requirements.md,handoff.md}` | Prior Claude-side permission work; its open question ("does opencode also surface…") is what this feature answers. |

### World-Facts & Tooling
- Isolated opencode2 server env var is **`OPENCODE_DB`** — `OPENCODE_DB=/tmp/…/scratch.db opencode2 serve --port N --hostname 127.0.0.1`. The design doc's suggested `OPENCODE_DATA_DIR` is **wrong**: with it the server opened the real shared `~/.local/share/opencode/opencode.db` (caught via `lsof` before any API call; killed, no writes).
- Scratch-server auth: HTTP basic, username `opencode`, password from the server's stderr line (`server password …`). Base path `/api`.
- `GET /api/session/{id}/permission` live-verified (3 cases): real gate-free session → 200 `{"data":[]}`; fabricated never-created id → 404 `{"_tag":"SessionNotFoundError",…}`; deleted session → 404 same tag. Never 404 for an empty list.
- opencode emits `permission.asked` / `permission.replied` SSE events but they are the only known events **without** a `durable.seq` envelope — `map_sse_fragment`'s seq-gate drops them before kind dispatch. Everything else carries `durable.seq`.
- Correlation rule (collision bug, caught live): always the gate's own `per_id`, **never** `source.id`. Reasoning lives in `mapper.rs::permission_correlation`'s doc.
- Dashboard gate: `cargo test -p dashboard -p opencode-client` → 609 dashboard lib tests + 20 integration + opencode-client suites (71 pass, 1 ignored). Plus `cargo build`, `cargo clippy -p dashboard -p opencode-client --all-targets -- -D warnings`, `cargo fmt --check`.
- Logging env vars: `DASHBOARD_LOG_DIR` (override; default `~/.local/state/agentgrid/`), `DASHBOARD_LOG_RAW=1` (Tier B). 10 MiB × 3 rotating files, sync writes, I/O failure silently disables the writer (never crashes the TUI).
- `claude/hook.rs` is compiled twice (once standalone via `#[path]` in `tests/claude_ingress.rs`) and must stay free of `crate::` deps — Claude raw-ingress logging lives in `claude/command.rs`.
- `event_id` correlation is end-to-end for opencode (single process) but **not** for Claude (hook helper process vs. long-running TUI process) — documented in `hook.rs`/`command.rs` doc comments, but NOT yet stated in `logging/DESIGN.md` (see Open Items).
- Advisor (Opus) replies arrive truncated with `[result truncated — ask the agent for the rest via SendMessage]`; SendMessage to request the tail; answers arrive in fragments. Message length limits bite — split long questions.
- `Agent(<type>)` spawns a **fresh, memoryless** agent. Long-lived teammates (advisor-2, permission-*-coders…) are reached with **SendMessage to their inbox**, never `Agent()`. (My one `Agent()` misuse spawned stray duplicate `advisor-2-2` — see Dead Ends.)
- Disk-full hazard: earlier the sandbox disk hit 98% / 366 MiB free and `cargo test` failed ENOSPC; `cargo clean -p dashboard` freed 9.3 GiB (rebuildable). Root `/` was ~7.4 GiB free at last check. Run `df -h /` before big builds.
- Live-repro harness that works: scratch `opencode2 serve` + `OPENCODE2_BIN` pointing at a fake `pair` shim + agentgrid under tmux with `DASHBOARD_LOG_DIR` into a scratch dir. (`tmux` is aliased to `direnv exec / tmux`; real binary `/opt/homebrew/bin/tmux`.)

### State & Provenance
- **Directive (T1, verbatim cargo):** two screenshots — agentgrid tile showing an opencode session at its "Permission required" prompt reading `running`, the ask being why the dashboard didn't flag it.
- **Directive (T34, verbatim):** "implement logging first - use an /advisor opus agent to discuss stuff and then proceed based on that - you are the /team-lead - use your team of agents - clerks and coders as needed". Everything after T34 ran on this authority; the two commits below were made without a further user reply (by-silence as team-lead).
- **Committed this session:** `f923c48` two-tier debug logging (`crates/dashboard/src/logging/`, DESIGN.md reviewed by advisor, live-repro-verified). `7fdedc5` claim-map reclaim fix — pre-existing unrelated WIP that was already dirty before this session; verified + committed separately to keep it out of the logging commit.
- **Scope sequencing (settled):** the logging task was *observe-only*; fixing the permission gap was always a separate follow-on, gated on knowing whether opencode's wire carried a permission signal. The repro's "absence" results were treated as a pass per the advisor's completion rule — but here the wire **did** carry the signal (`permission.asked`), dropped at the seq-gate.
- **Advisor gates (settled):** logging design approved only after a two-tier restructure + "completion = captures the incident". Permission design: first verdict **withheld** (5 findings, all closed at contract level — see design doc §0 revision note); second **"Approved to brief"** with 4 refinements folded into the doc before the coder brief (T213→T220).
- **Advisor second-pass items for logging** (deferred at commit time, T125/T127): (a) seq-gate drop record + DESIGN.md standing rule → **landed** in the current uncommitted diff (`log_dropped_frame` + DESIGN.md paragraph); (b) operator-facing DESIGN.md note on the Claude cross-process correlation gap → **still only in code comments** (Open Items).
- **Review closure (this run's last phase):** I reviewed the coder's diff directly, found two real items, the coder confirmed both, and a finisher agent closed them with live verification. All gates green; nothing committed.
- Governance in effect: advisor (Opus, `advisor-2`) holds design gates; I (team-lead, session name `opencode-mcp-fe [56f11d]`) hold implementation review + commit authority; coders/repro agents implement and self-verify. No cycle type beyond that.

### Judgment — Recommended Next Moves
1. **Commit the permission-detection diff now** — it's fully green (I re-ran the whole gate during this handoff). One `feat(dashboard): …` commit mirroring `f923c48`'s message style (what/why, incident reference, note the design doc), or a separate `docs:` commit for the design doc per the `a76d701` precedent. Stage exactly: the 9 modified files under `crates/dashboard/src/{logging,opencode,snapshot.rs}` + `crates/opencode-client/src/{lib,opencode}.rs`, and the 3 untracked (`mapper_permission.rs`, `mapper_permission_tests.rs`, `tasks/2026-09-09-opencode-permission-detection.design.md`). Nothing else is dirty.
2. **Send the advisor-2 cycle-close report after committing** — advisor's standing condition (T67): "Bring it back at cycle close and I'll review the design of what landed." Include the live correlation-collision catch, the verified sweep-discovery scenario (§9), and the constants chosen.
3. **Report to Ajeesh** with the flagged pre-existing items and let him prioritize (see Open Items) — don't silently fix any of them inside this feature.
4. **Small follow-up:** add the one-line Claude-correlation operator note to `logging/DESIGN.md` (advisor second-pass item (b)) — either in this commit or immediately after.

### Dead Ends & Corrections
- **`OPENCODE_DATA_DIR` is not the env var** (the design doc suggested it): the server still opened the real shared DB `~/.local/share/opencode/opencode.db` (proven by `lsof`). Correct var is `OPENCODE_DB`. Caught before any API call, killed, real DB never written.
- **`Agent()` to fetch an advisor's truncated answer** spawned a fresh memoryless agent (stray `advisor-2-2` that then had to be stood down). Correction: use SendMessage to the existing teammate session. (T45→T49→T55.)
- **Stale superseded rule in three doc sites**: `mapper_permission.rs`'s CONTRACT block (~L48), `PermissionGate` struct doc (~L86), and `on_asked` doc (~L177) all stated the old "`source.id` preferred, `per_id` fallback" rule while the code already did always-`per_id`. Finisher corrected all three to point at `permission_correlation`'s doc.
- **`get_permissions` doc claimed "verified live" when it was inferred** from the *reply* endpoint's 404 behavior (different endpoint, different failure mode). Finisher verified this endpoint directly (3 cases above) and rewrote the doc to exact tested facts; `apply_permission_reconcile`'s `SessionGone` handling kept as-is on the evidence.
- **Brief premise "no logging framework, just startup `eprintln!`s" was incomplete**: `opencode/mod.rs::log_category`, `claude/mod.rs::log_category`, `claude/listener.rs` already write to stderr from background error paths that fire during normal long-running TUI operation (reconcile-sweep / SSE-connect / listener failures). Pre-existing bug, found-not-fixed per scope discipline.
- **Early repro attempts failed**: MCP-bridge sessions dump blew past the token cap (78,617 chars on one line), and launching agentgrid under `script`/tmux gave `agentgrid: Device not configured (os error 6)`. The harness that worked is the scratch-server + `OPENCODE2_BIN` fake-`pair` shim + `DASHBOARD_LOG_DIR` one in World-Facts.

### Do-Not-Touch
- **Real shared opencode state** (`~/.local/share/opencode/opencode.db`) and the user's live agentgrid TUI (a real `agentgrid` process is running right now). Live repros only via the `OPENCODE_DB` scratch-server harness with a scratch `DASHBOARD_LOG_DIR`; kill the server and confirm with `lsof -i :<port>` / `ps` afterward.
- **`claude/hook.rs`'s `crate::`-free invariant** (double-compiled). No logging calls there — `command.rs` is the Claude ingress log site.
- **The three pre-existing stderr `log_category`/listener writes** — separate pre-existing bug, out of this feature's scope.
- **Don't "optimize" the sweep's permission-list fetch behind `is_running`** — design §8 assumption row: gated-session `SessionInfo.status` is not reliably distinguishable from `running`, so the fetch runs unconditionally per session by design.

### Open Items — triaged
**Blocks next phase (resolve first):**
1. None — committing is unblocked (prior milestones were committed on team-lead authority without a further user reply).
**Resolvable during the work:**
2. Advisor-2 cycle-close review of what landed (send after commit).
3. DESIGN.md operator note for the Claude cross-process correlation limitation (advisor second-pass item (b)).
4. Confirm the §10 implementation choices the coder made beyond the two constants (bound/pacing reuse, `PermissionLane` file layout) are all reflected — already true per review, just re-check if touching the diff.
**UNSPECIFIED (ask, don't guess):**
5. Whether Ajeesh wants a commit-then-report or review-first; whether the pre-existing reject→turn-error→`Idle` gap (design §10) and the stderr-writes bug get scoped as their own tasks — design §10 says "flagged for Ajeesh's own prioritization".

### Working Commands
```bash
# Full verification gate (dashboard + opencode-client) — all verified green this session
cargo build -p dashboard -p opencode-client
cargo test -p dashboard -p opencode-client        # 609 dashboard lib + 20 integration + client suites
cargo clippy -p dashboard -p opencode-client --all-targets -- -D warnings
cargo fmt --check

# Isolated opencode2 scratch server (NEVER without OPENCODE_DB — see Dead Ends)
OPENCODE_DB=/tmp/scratch-data/scratch.db opencode2 serve --port 45123 --hostname 127.0.0.1
# password on stderr ("server password …"); basic auth opencode:<pw>; base path /api
curl -u opencode:"$PW" http://127.0.0.1:45123/api/session/"$SID"/permission

# Disk-headroom check before large builds (sandbox hit 98% once this session)
df -h /
```

---

## Section 2: Session Log

### Session 1 — 2026-09-09 (05:40–09:09 UTC; ~287 turns, model claude-sonnet-5)

**Phase**: two-tier debug logging (closed, committed) → opencode permission-prompt detection (implementation complete, review-closed, **uncommitted**)

**Work done**:
- Diagnosed the incident from screenshots: real gap in the opencode adapter (no permission event handled at all), not a misclassification; a prior SSE event catalog had wrongly concluded opencode had no permission-gate event — never actually captured for a tool-permission gate.
- Built two-tier logging via advisor-gated cycle: advisor (Opus `advisor-2`) withheld first (opt-in-only would miss the next incident; needed always-on bounded keys-not-values tier + completion = reproduce the incident). `logging-coder` implemented; I independently reviewed the full diff and reran the gate. Committed `f923c48`.
- `logging-repro` agent live-tested against the real incident in scratch dirs: `permission.asked` is real and fires on gate open, but is dropped **before** kind dispatch — it (and `permission.replied`) are the only events lacking `durable.seq`, so the mapper's seq-gate discards them. Advisor ruled the capture a pass; deferred a short second pass (seq-gate drop record + DESIGN.md standing rule + Claude-correlation note) rather than expand scope.
- Committed `7fdedc5` separately: pre-existing WIP `naming/claim_map.rs` (session reclaims its own name across pause/resume) — verified against tests, kept out of the logging commit.
- Two investigation agents mapped the pipeline: `permission-wire-repro` (full wire shape of `permission.asked`/`replied`, gate lifecycle, reply/interrupt semantics, reconcile `GET /session/{id}/permission`) and `permission-pipeline-map` (Claude `PermissionRequest`/`Notification` hook path vs opencode adapter path vs core `HumanAttentionRequested/Resolved`).
- Ran the design through `software-design` skill (advisor's instruction — earlier ad hoc scoping had to be re-derived through the methodology). Wrote the design doc; advisor withheld (5 findings: reconcile/live-stream race, unbounded stuck-badge + 404 misclassification, set-cardinality vs per-gate correlation contradiction, unnamed lane coupling + retirement question, and an unverified claim the design catches the incident). Verified the missing fact against source → **sweep-discovery finding** (agentgrid admits an already-gated session via reconcile sweep with no live SSE needed — this became §9's first scenario). Closed all 5 at contract level; advisor approved with 4 refinements, all folded.
- `permission-detection-coder` (Sonnet) implemented it: `PermissionLane` (separate lane, `per_id`-correlated, generation-fenced reconcile), `get_permissions` client method, drop-frame + permission-decision logging, snapshot/badge wiring, ~1000 lines + tests. I reviewed the raw diff independently (found the `source.id`-vs-`per_id` CONTRACT staleness + unverified 404 claim), reran the gate.
- Coder confirmed both concerns real and handed off; finisher agent (`permission-detection-finisher`) closed both with a live isolated-server verification (3 permission-fetch cases + DELETE case; correct `OPENCODE_DB` var) and full-workspace green run. I re-verified the three corrected doc sites; final gate re-run (completed during this handoff): all green.

**Learned**:
- opencode permission events are the known non-`durable` SSE family → dropped by the seq-gate before kind dispatch (the root cause of the original incident).
- `GET /session/{id}/permission` semantics now verified directly; always-`per_id` correlation rule hard-won from a real collision bug.
- Advisor truncation handling, SendMessage-vs-Agent for teammates, `OPENCODE_DB` (not `OPENCODE_DATA_DIR`), the working live-repro harness, and the disk-full hazard — all in Section 1.

**Blockers surfaced**:
- None open. Sandbox disk pressure was worked around (`cargo clean -p dashboard`). The session ended with the final verification step interrupted; this handoff completed that gate (all green).

<!-- NEXT SESSION: Append below this line -->
