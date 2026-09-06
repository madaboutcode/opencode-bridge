# PLAN — dashboard-native-quota

**Source** — `tasks/2026-09-06-dashboard-native-quota.design.md` (advisor-approved).
Requirements: `tasks/2026-09-06-dashboard-native-quota.requirements.md` (RESOLVED).

**Precedence** — `decisions.md` supersedes the design doc where the two
conflict (e.g., the opencode `expires`-field finding supersedes §6/§7's JWT
`exp`-claim decode). Gate reviews run against design-as-amended by
`decisions.md`, not the design doc's original text alone — a reviewer citing
an amended clause as a divergence is a false finding.

**Boundaries (is)** — Three `Provider` implementations (Claude, Codex-via-opencode,
OpenCode Go) behind one trait; a per-account scheduler with independent cadence/backoff
and five `RowState` enum variants (Active/Paused/CredentialDead/Unusable/
EntitlementMissing) **plus `NoDataYet` as a derived display condition, not a sixth
enum variant** — `last_success_at.is_none()` while `state == Active`, per design §6's
own framing that it "isn't a scheduling condition, just the absence of a fetch so
far." Rendered distinctly from both stale-Active and all four failure glyphs (empty
bar, no glyph, no countdown). The render layer extended to consume `Vec<AccountQuota>` with a session/weekly toggle;
old `quota/{mod,store}.rs` (OpenQuota SQLite reader) removed. Done when: the crate
builds, unit tests from design §8 pass (fixture-based parse tests, backoff arithmetic),
and the dashboard run shows live rows for this machine's real accounts.

**Boundaries (is not)** — No Copilot/Cursor/OpenRouter provider (§5's "what would
change my mind" stays hypothetical). No `fable`/`monthly` window in the UI (deferred
per requirements doc, with its own trigger). No background full-account-rescan loop
(design §6, Scheduler "Account lifecycle" — startup-only discovery, stated decision).
No change to `docs/specs/dashboard/interactions.md` (design §9 — separate spec change
under `writing-specs`, not this run; owner and trigger logged in `deferred.md`, not
a silent drop).

**Project ground truth** — no `crates/dashboard/CLAUDE.md` or workspace-root
`CLAUDE.md` exists (checked directly), but Ajeesh's **global** `~/.claude/CLAUDE.md`
does apply to every agent in this run and carries one rule that touches this
feature: dashboard golden renders (`crates/dashboard/renders/*.txt`) are
gitignored dev artifacts, regenerated from live tile code
(`cargo run -p dashboard --example mosaic_dump`) and **not committed per-task** —
regeneration happens once, in the last commit before shipping, not revisioned
across every feature that touches tile rendering. Consequence for this run:
**no task's commit (T06 in particular, which edits `quota_band.rs`) includes
`renders/*.txt`.** If T06 regenerates renders to visually check its own work,
that's a local verification step, not part of its `owns` list or its gate
commit. Whether to snapshot updated goldens at all is a decision for whoever
ships this feature for real, outside this run's scope. Build/test ground
truth otherwise: the root `Makefile`'s `test` target (`cargo test --all`)
plus standard cargo conventions; per-task commands in this run are
`cargo check -p dashboard` / `cargo test -p dashboard`.

**Milestones**
- M1 — Foundation + providers + scheduler + render, each independently gated.
- M2 — Integration: registry wiring, old code removed, whole-crate build/test,
  **and a runtime smoke check (dashboard actually run, showing live rows for this
  machine's real accounts) — required, not "if feasible."** A feature whose whole
  point is a trustworthy at-a-glance display doesn't ship on green tests alone.
  Milestone review closes the run.

**Roles (run config)**
- advisor — `ask_opus` (opus), persistent agent named `advisor`.
- implementer — `coder` (sonnet-class coder agent) for every task.
- reviewer (load-bearing tasks only) — fresh `ask_opus` agent, independent of the
  implementer.
- runner (load-bearing tasks only) — the conductor (this session) reads the skill
  and drives the loop directly rather than spawning a separate runner agent — a
  deliberate lean deviation for a 6-task, single-user run; noted so it's a visible
  choice, not a silent shortcut. Bare tasks: conductor reads the artifact, no loop.

**Git policy** — run branch `feature/dashboard-native-quota` (already created,
baseline commit `371734d`). Conductor commits every task (reviewed and bare alike)
**only once its gate has passed** — no commit for a failed gate, a task mid-rework,
or an escalated finding still open; the branch history is a record of gated work,
not of attempts. Message `T##: <goal one-liner>`. No force-push, no rewrite of this
branch's history.

## Decomposition — M1

| id | task | gate | depends on |
|---|---|---|---|
| T01 | `quota/model.rs` + `quota/provider.rs` (types, trait, error enums) | reviewed (opus) — R5/R7 constructions are load-bearing for every task after it | none |
| T02 | `ClaudeProvider` | bare | T01 |
| T03 | shared opencode credential module + `OpenCodeGoProvider` | bare | T01 |
| T04 | `CodexProvider` | bare | T01, T03 (imports its credential source) |
| T05 | `scheduler.rs` (5-variant `RowState` + derived `NoDataYet`, backoff/stale arithmetic) | reviewed (opus) — the corrected arithmetic is the one place the design doc itself records a prior real bug | T01 |
| T06 | render layer extension (`mosaic/quota_band.rs`) — no `renders/*.txt` in its commit, see ground truth above | bare | T01 |

T02/T03/T05/T06 are independent of each other once T01 lands (fan-out); T04 waits on T03.
