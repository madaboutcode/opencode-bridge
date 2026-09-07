# Dashboard permission-attention — Handoff

Task: make agentgrid surface a Claude session blocked at a permission prompt
("Access external directory …") as a visually distinct "needs you" tile.
Origin + raw ask: `tasks/2026-09-07-dashboard-permission-attention.requirements.md`
(read first). Branch: `feature/dashboard-native-quota`.

---

## Section 1 — Current State (as of 2026-09-07, rewrite each session)

### Where we are — CYCLE CLOSED

Committed as `6b8fd7e` on `feature/dashboard-native-quota` (21 files, +746/−191,
permission set only). Advisor cycle-close: APPROVED (all four holds addressed —
clippy clean, standalone test attribution proven, visual evidence cited,
hunk-level commit boundaries verified). Remaining uncommitted in the tree:
native-quota WIP and the opencode question-tool stream (with the reconcile
NeedsKind-migration already committed, the question-tool code now sits on top
of it and still compiles).

Two follow-ups that are NOW TRACKED but not done here:
- **layout.md R5.3 content-regime drift** — renderer collapses Question +
  plain needs-you into one "waiting" bucket vs spec tables describing distinct
  regimes. Disposition agreed with advisor: accept the simpler renderer, amend
  the spec tables — as a separate tracked task, NOT a permission-commit concern.
- **HEAD is not fmt-clean under the local rustfmt** (quota WIP carries the
  rustfmt modernization; HEAD predates it). Belongs to the quota stream.

Decision log additions (2026-09-07, later session):
- Visual spike: Ajeesh picked candidate 3 — red #f7768e + lock (U+F023, `!`
  plain fallback). Collision enforced by `palette_tests.rs`
  `status_permission_equals_no_identity_hue_or_status_accent_color`.
- Branch: separate commits on `feature/dashboard-native-quota` (chosen by
  Ajeesh); question-tool + quota WIP remain uncommitted.
- Phase 4 docs review: lead-approved with one wording fix (R5.6 scenario) +
  the permission-badge text note in layout.md parked with the drift.

---

Prior session status (superseded by CYCLE CLOSED above):
Investigation done, decisions made, **code implemented + lead-reviewed + all
tests green, but UNCOMMITTED**. Stopped mid-cycle because we went off Claude
quota. Outstanding: (a) Ajeesh's visual pick from the spike; (b) **lead review
of the Phase 4 docs/specs diff** — the docs agent COMPLETED (not incomplete),
but I had not reviewed its diff before quota hit; (c) one pre-existing spec
drift it flagged (see below). Then apply color, regenerate golden render,
advisor cycle-close, commit.

### The headline finding (why scope shrank)
The feature was **already built on the happy path**. When a Claude session sits
at the external-directory prompt, it fires BOTH hooks the adapter already maps:
- `PermissionRequest` — immediately (`tool_name:"Read"`, `tool_input`, `permission_mode:"default"`)
- `Notification {notification_type:"permission_prompt", message:"Claude needs your permission"}` — ~6s later

The real gap was **configuration** (the screenshot session wasn't hooked) plus
**no distinct visual** for permission vs. a generic needs-you. Advisor-approved
scope: config/docs (primary) + distinct permission tile + narrow clearing fix —
NOT a feature build.

### What's implemented (uncommitted, reviewed, green)
Vertical slice widening the needs-you sub-state so permission gets its own identity:
- `crates/dashboard/src/snapshot.rs` — `NeedsYou{question:bool}` → `NeedsYou{kind: NeedsKind}`, `enum NeedsKind {Nudge, Question, Permission}`.
- `crates/dashboard/src/claude/state.rs` — mapping: `PermissionRequest`→Permission (unconditional `final_assistant_text`); `Notification/permission_prompt`→Permission (fills text from `notification_message` **only if None**); `agent_needs_input`→Question; `idle_prompt`→Nudge; `Elicitation`→Question; `Stop`→Question|Nudge via existing `looks_like_question`.
- `crates/dashboard/src/mosaic/{view,block,palette}.rs` — `State::Permission`, `Bucket::Permission`, `STATUS_PERMISSION`, `permission_glyph()`, word "permission". **All visual values are DRAFT (grep `DRAFT pending visual spike`).**
- `crates/dashboard/src/mosaic/{layout,frame,mod}.rs` — compiler-forced exhaustiveness; Permission folded identically to Question/NeedsYou for count/weight/reflow/order (no new prioritization).
- Tests updated/added across `claude/state_tests.rs`, `mosaic/{view,block}_tests.rs`, `opencode/reconcile_tests.rs`, `shell/reclassify_tests.rs`, `tests/claude_adapter.rs`.
- Evidence (verified this session): `cargo build -p dashboard` clean; `cargo test -p dashboard` = 503 lib + 8 + 68 + 20 pass; clippy `-D warnings` clean; `cargo fmt --check` clean.

Mechanism detail lives in `crates/dashboard/src/claude/state.rs` module doc +
`crates/dashboard/src/claude/DESIGN.md` — read there, don't restate.

### UNSPECIFIED / open (must ask, don't guess)
- **Visual pick** — Ajeesh runs `sh tmp/permission-spike/show.sh` and picks a candidate: (1) red#f7768e+▲ (2) red+⚠ (3) red+lock (4) cyan#7dcfff+▲; glyph can be mixed. Until then `palette.rs` keeps the DRAFT (invalid) magenta.
- **Which branch to land on** — permission work is currently mixed into the working tree on `feature/dashboard-native-quota`, which also has UNRELATED in-progress quota changes (see `git status`). Decide before commit whether to split onto its own branch. Not decided.
- **Pre-existing spec drift (NOT ours — surface to advisor at close, don't fix silently)**: `layout.md` R5.3's compact/extended per-state content-regime tables describe distinct Question / plain-NeedsYou / Idle block orders, but the current renderer (`mosaic/block.rs`, rewritten under `tasks/2026-09-06-dashboard-ux-redesign.design.md`) already collapses Question and plain-NeedsYou into one "waiting" look. This predates the permission split. Reconciling it (update spec to match the simpler renderer, or vice-versa) is a real design decision — the Phase 4 agent correctly left it alone. Flag it to the advisor so it isn't "discovered" as our regression during the cycle-close spec-sync check.

### Next moves (opinion — disagree with evidence, don't inherit silently)
1. **Lead-review the Phase 4 docs diff** — it's done but unreviewed. `git diff -- docs/specs/dashboard/ crates/dashboard/src/claude/DESIGN.md crates/dashboard/src/claude/state.rs`. The agent edited slightly beyond the named R-numbers (R5.2/R5.4 word fixes; a 2nd stale DESIGN.md ref) — all honestly flagged; verify. It ran its own writing-specs rubric pass (claude.md/visuals.md clean; layout.md had 2 findings it fixed + 1 pre-existing length finding). Exact glyph/color left `[REVIEW: OPEN]` per plan.
2. When Ajeesh picks: set `STATUS_PERMISSION` (a hue NOT in `IDENTITY_HUES` and not the running/needs-you/accent colors) + `permission_glyph()` in `palette.rs`; **add a unit test asserting `STATUS_PERMISSION` ≠ every identity hue and every status/accent color** (advisor: "enforce the constraint, not just avoid this one collision").
3. Regenerate golden renders: `cargo run -p dashboard --example mosaic_dump` (renders are gitignored/regenerated, commit last).
4. Advisor **cycle-close** review (respawn it — see decision log), then commit.

### Advisor cycle-close checklist (it will verify these)
- Specs + CONTRACT blocks in sync (NeedsKind, Permission sub-state, R13/R14).
- DESIGN.md "Notification subtypes deliberately not mapped" line resolved (it was STALE — code maps them).
- Known limitation documented with its exact trigger (below).
- Color collision resolved in code (not just planned).

---

## Section 2 — Session Log (append-only)

### 2026-09-07 — investigation → implementation (this session)

**Verified world-facts (evidence clause matters):**
- Interactive Claude session at the external-dir prompt fires `PermissionRequest` (t0) AND `Notification/permission_prompt` (t0+6s), then `PostToolUse` after answering — captured via pty in `tmp/permission-capture/events-interactive-full.jsonl`; screen showed "Do you want to proceed? 1. Yes  2. Yes, allow reading from /etc…".
- Headless `claude -p` does NOT fire the permission hooks — only `PreToolUse`, then the model asks in prose. So a headless-negative on PermissionRequest is ambiguous; the interactive pty test is required. (scenarios S1–S3, `tmp/permission-capture/events-s*.jsonl`.)
- Nested `claude` inherits `CLAUDE_CODE_CHILD_SESSION`; **strip all `CLAUDE_CODE_*` env** to get a genuine standalone session (diag showed "Transcript saving is off — inherited CLAUDE_CODE_CHILD_SESSION marker").
- pty driving an Ink TUI: must **continuously drain** the pty (`read_nonblocking`) or it stalls; use a **positive control** — `PreToolUse` must appear or the drive failed (an empty log ≠ "nothing fires").
- The model (Haiku) refuses to Read a file named `secret.txt` outside the project → moralizes instead of calling the tool. Use `/etc/hosts` + a directive prompt to force the tool call.
- No trust dialog in a fresh scratch dir (booted straight to `❯`).
- `claude` v2.1.260 at `/Users/ajeesh/.local/bin/claude`.
- `PermissionRequest`/`PermissionDenied` are REAL Claude Code hook events (per code.claude.com/docs hooks-guide); `Notification` uses a `matcher` for sub-type (`permission_prompt` = prompt waited ~6s). Project-local `.claude/settings.json` hooks are honored.
- TestBackend golden renders are **colorless** — color choices need a real terminal, hence the ANSI spike.

**Negative knowledge / do-not:**
- Do NOT touch Ajeesh's real `~/.claude/settings.json` — this whole task was born from a mistaken settings edit that got reverted. The capture kit uses a scratch-local settings file only.
- DRAFT `STATUS_PERMISSION = #ff79c6` is byte-identical to `IDENTITY_HUES[3]` (magenta) — must NOT be the final color (violates dashboard/CLAUDE.md "identity colors must not overlap urgency colors").
- `claude/DESIGN.md` bullet "Notification's many sub-types are deliberately not mapped…" is STALE — the code maps idle_prompt/permission_prompt/agent_needs_input. Phase 4 agent is fixing it.
- Headless capture as a way to test permission behavior = dead end.

**Decisions & provenance:**
- Scope: config/docs + distinct permission tile + narrow clearing fix (advisor-approved scoping gate). Firmness: explicit.
- Ajeesh (verbatim intent): permission gets **"its own distinct look"** (distinct glyph+color+word); tile detail **"minimal is fine, just not blank"** (terse `allow: X` OK; fix blank Notification body). Also: **"behave like team-lead - delegate."**
- Text-write directionality (advisor design-gate fix): `PermissionRequest` writes text UNCONDITIONALLY, `Notification` only-if-None → order-independent when both fire. Implemented + 2 order-independence tests.
- Core enum widening chosen over a second bool (a `question&&permission` state would be unreasoned). Advisor approved; migration kept strictly mechanical.
- Phase 2b clearing fix ESCALATED, not forced: `Stop` already clears a notification-driven permission state when it fires (tested). **Known limitation:** a notification-driven permission `NeedsYou` carries no `tool_use_id`; if the user REJECTS/aborts and NO subsequent event fires at all, the permission badge persists until the next `UserPromptSubmit`/tool event/`Stop` — this is the deliberately-deferred adapter-side staleness domain (claude.md R17), not a bug in the mapping.

**Advisor decision log (RESPAWN with this — the agent does not survive the session).**
Respawn per `~/.claude/skills/advisor/SKILL.md`: name `advisor`, model Opus, prompt = read `~/.claude/skills/advisor/references/persona.md` + run brief + this log.
- Scoping gate: APPROVED — config/docs primary, verify tile rendering FIRST, narrow clearing fix conditional on simplicity; false-positive stuck badge is worse than a false negative.
- Design gate: APPROVED w/ 4 conditions — (1) text-write directionality [done], (2) verify DESIGN.md discrepancy before impl [done: code maps it, doc stale], (3) enum migration strictly mechanical [done], (4) clearing fix if simple else document [documented].
- Implementation gate: APPROVED — read the diff, verified enum/directionality/render-threading/exhaustiveness; order-independence tests prove the timing isn't a bet.
- Visual spike: Ajeesh's aesthetic call; advisor's only constraint = no color-space overlap. Advisor re-engages at cycle close (checklist in Section 1).

**Delegations this session:** coder built the code slice (reviewed); clerk verified the spike (found + I fixed the lock-glyph byte); coder `afd5c255db0ae94f5` doing Phase 4 docs/specs — **status unknown at quota cutoff, verify its output.** Phase 4 brief covered: hook-wiring instructions (claude.md ~R11, the primary deliverable), attention model (visuals.md R6.7), content regime/priority (layout.md R5.3/R5.6), R13/R14 notification_message consumption, fix stale DESIGN.md bullet, document the known limitation, CONTRACT sync. Rules: no behavior/code change, no R-number renumber, no commit.

**Artifacts (session-private, tmp/ is gitignored):**
- `tmp/permission-capture/` — capture kit: `hook-log.sh`, `scratch-project/.claude/settings.json`, `interactive_capture.py` (pty driver), `events-*.jsonl` logs, `RUN.md`.
- `tmp/permission-spike/show.sh` — the 4-candidate ANSI renderer.

Bootstrap the next session with:
```
/mad:bootstrap /Users/ajeesh/projects/madaboutcode/opencode-mcp/tasks/2026-09-07-dashboard-permission-attention.handoff.md
```
