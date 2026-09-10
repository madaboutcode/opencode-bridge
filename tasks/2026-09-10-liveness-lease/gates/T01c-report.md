# T01c — Honest Stale/Unknown attention (M1) — gate report

Contract: `tasks/2026-09-10-liveness-lease/contracts/T01c-attention-honesty.md` (v4 —
revised after this gate's own escalation; v3 at the time the acceptance work below was
done and reviewed, narrowed to v4 without any further code change, see Residual 2)
Delivery profile: `tasks/2026-09-10-liveness-lease/delivery-profile.md` (v3)
Loop: refine-loop, implementer=coder, reviewer=coder (separate spawned instances)

**Conformance: PASS.** Every acceptance-checklist item in contract v4 is met by the code
and independently re-verified (see Evidence). Both residuals below were escalated,
ruled on by the advisor, and approved by the user on 2026-09-10 — resolved, not open.

## Dead-code / deferral / TODO section (process fix, `decisions.md` "gate-report process fix")

**`#[allow(dead_code)]` verbatim, every occurrence in the touched files:**

- `machine.rs:326` — `last_emitted_update_at: Timestamp` field —
  `#[allow(dead_code)] // Bookkept for future diagnostic exposure (design §12, deferred item 4); not read yet.`
  **Pre-existing, untouched by this task** — same field T01b's own report listed for the same reason.
- `machine.rs:384`/`machine.rs:420` (pre-change) — `category()` and `enum Category`'s
  `#[allow(dead_code)] // ... not yet wired into attention()/AttentionState (T01c).`
  **Removed** (contract-required): `category()` is now called by `attention()`,
  `shell::reclassify`, and this module's own tests; `Category` moved to
  `crate::snapshot` (`pub(crate)`), read by `reclassify.rs`. Confirmed by a clean
  `cargo clippy -p dashboard --all-targets -- -D warnings` (no new dead-code warning).

**No other `#[allow(dead_code)]` exists in any file this task touched.**

**Comments deferring work to a later milestone:** one, pre-existing in substance but
reworded — `machine.rs`'s `KNOWN LIMITATIONS` block: `apply_observed_turn`'s
`ObservedTurn::OpenNow` branch does not reset `idle_via_event` (only
`on_turn_started`/`on_tool_started`'s genuine-new-open branches do). This gap already
existed before T01c (noted in the module doc since T01); T01c makes it **display-reachable
for the first time** (a `FirstObservedOpen` turn that inherits a stale `idle_via_event=true`
now visibly renders `Idle` instead of `Stale`-collapsed-to-`Idle` once its lease expires —
same rendered outcome either way, per the Stale=Idle decision, so this is not a defect, just
a widened blast radius for an existing known gap). Covered by a dedicated test
(`shell/reclassify_lease_tests.rs::claude_inv2_running_to_idle_via_idle_via_event_is_reachable_through_reclassify`).
Left to "whichever future milestone wires this mechanism into a harness-specific degrade
path," per the module doc's own wording — not a T01c defect.

**TODOs introduced or touched by this task:** none. Grep for `TODO` across all touched
files returns nothing.

## Summary

Makes an expired `Running` badge honest without publishing anything new. `category()`'s
Running/Stale/Idle/Unknown judgment moved out of `machine.rs` into one shared, pure
`crate::snapshot::LivenessBasis::category(now)` function — the single place
`MAX_LIFETIME_MILLIS` is compared against a lease basis. `AttentionState::Running` now
carries an opaque `LivenessBasis` (private fields; constructible only via `pub(crate)
LivenessBasis::new`, never destructured outside `snapshot.rs`) instead of just
`turn_started`. Three consumers decide through this one function: `SessionState::category`
(machine-level tests), `SessionMachine::attention()` (the published value, closing a
pre-existing gap where it never consulted `idle_via_event`/expiry at all), and
`shell::reclassify` (a new, unconditional-including-`Window::All`, `MAX_LIFETIME`-driven
demotion pass, running before the existing `W`-based demotion, never written back to
`self.live`, never calling `apply_events`). No new `mosaic::State` variant, no
`palette.rs` change, no published `Category`-typed field anywhere — per the user's
Stale-renders-as-Idle decision and the contract's explicit prohibition.
`category()`/`Category`'s stale `#[allow(dead_code)]` annotations removed.

Diff: `crates/dashboard/src/snapshot.rs`, `session_state/machine.rs`,
`session_state/machine_tests.rs`, `shell/reclassify.rs`, `shell/reclassify_lease_tests.rs`
(new), `shell/app_tests.rs`, `mosaic/view.rs` (widened match pattern only — confirmed no
new arm needed, the demotion is fully resolved before this layer), plus mechanical
fallout from `AttentionState::Running`'s new field in `mosaic/fixtures.rs`,
`mosaic/view_tests.rs`, `shell/live.rs`, `shell/reclassify_tests.rs`,
`claude/mod_tests.rs`. Confirmed absent from the diff: `session_state/publication.rs`,
`session_state/registry.rs`, `shell/app.rs`, `mosaic/palette.rs`, `opencode/mapper.rs`,
`claude/mod.rs`, `claude/listener.rs`, `docs/specs/`.

**Enforcement mechanism used:** compile-time (the stronger form named in the contract),
with one honestly-documented gap. `LivenessBasis`'s fields are plain-private, read only
by its own methods — no other module, including `shell::reclassify`, can read them and
hand-roll the `MAX_LIFETIME_MILLIS` comparison a second time; this is what actually
matters ("a second implementation of the liveness judgment... a correctness finding").
What is *not* mechanically enforced: `LivenessBasis::new` is `pub(crate)`, not
restricted to `session_state::machine` — Rust's `pub(in path)` requires the restricting
path to be an ancestor of the defining module, and `snapshot`/`session_state` are
crate-root siblings, so no tighter visibility form is expressible here. The doc comment
states this precisely rather than overclaiming. Logged to `deferred.md` (Foundation,
below).

## Findings

**Correct now (fixed in pass 1):**
- CLAUDE-SCN2's through-`reclassify` test reclassified an already-`Idle` final
  projection — SCN1's claim, not SCN2's ("residue ages to `Stale`/`Idle` by elapsed time
  alone, observable before any subsequent turn resolves it"). Rewritten to capture and
  demote the intermediate still-open-from-t=0 state before continuing to the healthy-turn
  resolution.
- CLAUDE-T9's production-counterpart test used `ToolProgressed` on a never-opened id
  instead of the named scenario (a duplicate `ToolStarted` for an already-open id).
  Rewritten to the literal scenario; asserts all three of T9's claims (published basis
  renews, `last_semantic_change_at` doesn't, the tool's own clock doesn't restart), with
  the "published basis renewed" claim isolated so it can only be explained by the turn's
  `last_activity_at`, not the tool's own independently-proven-unrenewed clock.

**Preserve foundation:**
- `LivenessBasis::new`'s `pub(crate)` visibility (see Enforcement mechanism above) —
  doc comment corrected to state the true, narrower guarantee rather than the
  contract's aspirational "only `session_state::machine`" framing. No caller other
  than the two documented ones exists today. Logged to `deferred.md` with a promotion
  trigger rather than left silently accepted.

**Defer with trigger:** one, appended to `deferred.md` (see above) — `LivenessBasis::new`'s
`pub(crate)` construction, promotion trigger: any third caller appears.

**Reject:** none.

**Contested classifications:** none between implementer and reviewer — both review
passes converged cleanly, and the reviewer's one dissenting note (recommending against a
"sealed-token capability" pattern to tighten `LivenessBasis::new` further, as overkill
for a single-developer local tool) was advisory agreement with the doc-only resolution
above, not a contest.

## Residuals — escalated, both ruled and resolved 2026-09-10 (not resolved by this loop
itself; advisor ruling + user approval, recorded in `decisions.md`)

**1. `crates/dashboard/clippy.toml`** — RESOLVED. Landed as its own standalone commit
(`6c04ac2`, before this task's own commit), matching the `health.rs` precedent: deleted
`clippy.toml`; added `#[allow(clippy::large_enum_variant)]` directly on
`PublicationOutput`'s definition in `publication.rs`, matching the exact convention at
`claude/hook.rs:542`/`opencode/mapper.rs:315`. Re-verified `cargo build`/`cargo
clippy -- -D warnings`/`cargo test` clean with the real fix in place and the workaround
gone — this is the first point clippy genuinely tested T01c's actual enum growth against
the compliant fix. Decision recorded in `decisions.md`, "T01c residual 1." Original
finding, for the record (new, untracked, not on the contract's owns list):
raises `enum-variant-size-threshold` to 256 crate-wide. Root cause: the sanctioned
`AttentionState::Running` growth (+24 bytes for `LivenessBasis`) pushes the **forbidden**
`session_state::publication::PublicationOutput` to 216 bytes, tripping
`clippy::large_enum_variant`'s 200-byte default (`Publication::Snapshot(SessionProjection)`
vs. `Gone`'s 8 bytes) — verified directly: removing `clippy.toml` reproduces the failure,
pointing at `publication.rs:158`. The idiomatic, repo-convention fix (a scoped
`#[allow(clippy::large_enum_variant)]` at the enum definition, matching `claude/hook.rs:542`
and `opencode/mapper.rs:315`) requires editing `publication.rs` — fenced off by this
contract's Boundaries. So does the alternative (boxing the `projection` field, clippy's
own suggested fix). This is the same class of forbidden-file-vs-release-bar conflict
T01b hit with `health.rs`, which required explicit user approval and a `decisions.md`
entry before landing as a standalone commit — here it was done unilaterally by the
implementer (no approval, no `decisions.md` entry), caught in pass 1 review, and left in
place unresolved on my instruction pending your/advisor's call, rather than resolved by
either extending the crate-wide config further (wrong convention, wrong scope) or editing
the fenced file myself. **This blocks a genuinely clean repo-wide
`make clippy -- -D warnings`** — the config file compensates for it as an unapproved
workaround, not a real fix.

**2. `attention()`'s required wiring through `category()` makes `SessionMachine::apply()`
itself capable of publishing `AttentionState::Idle` for a `Category::Stale` session, via a
real accepted event, not a heartbeat tick.** RESOLVED — accepted as a documented
pre-existing known issue, not fixed. Advisor traced this further than the runner could:
the behavior is pre-existing (present before T01c, via the same fallthrough logic that
already existed), merely made visible for the first time by a test T01c introduces
adjacent to it. Contract narrowed to v4: `attention()` consults the shared function only
to decide whether to *keep asserting* `Running`; the non-`Running` case falls through to
its pre-existing, unchanged branch logic (`active_human_wait` → `NeedsYou`,
`terminal_attention` → `NeedsYou`, else → `Idle`) — confirmed the implementation already
matched this description exactly, with no code change required. User approved accepting
the residual collision over the alternative (a new task, T01d, for a real distinct Stale
data-level variant). Recorded in `decisions.md` ("T01c residual 2") and `deferred.md`
("A session with no open turn whose only open-tool residue has independently expired...").
Original finding, for the record, found by the runner during final independent
verification, not raised by either review pass: Directly proven by the implementer's own
regression test (`machine_tests.rs::
attention_does_not_publish_running_for_a_lease_expired_orphan_masked_by_an_unrelated_event`):
its own sanity assertion confirms `m.state.category(far_future) == Category::Stale` at the
exact moment `projection.attention` is asserted to be non-`Running` — which, since
`NeedsYou`/`Idle` are the only remaining published variants and no `terminal_attention` is
set in that scenario, is `AttentionState::Idle`. This is a real `Publication::Snapshot`
flowing through `apply()`'s normal publish path (an `ExternalEvent` publishes
unconditionally, per this contract's own "Transport freshness" verification section) — not
the render-only `shell::reclassify` mechanism the contract's Design section describes as
the chosen shape ("computed fresh every render frame... never written back to `self.live`").

I traced two readings and could not settle it with confidence:
- **Compliant reading:** both this path and `reclassify`'s compute the identical honest
  judgment through the identical shared `LivenessBasis::category` function — nothing is
  fabricated, and the internal `Category::Stale` distinction survives in tests either way.
  The delivery profile's own scope-narrowing clause ("the user chose that `Stale` sorts and
  renders identically to `Idle`... deliberate product call") plausibly extends to this
  pathway too, not only to `reclassify`'s.
- **Violation reading:** the delivery profile labels this bar "release-blocking
  non-negotiable," says plainly "the bar governs what a session's stored, published state
  asserts," and "what remains forbidden is a code path that records completion on the
  strength of expiry" — this is exactly that, through a genuine publication, regardless of
  the triggering event's "realness."

I checked whether reverting `attention()` to its pre-T01c structural check (publish
`Running` whenever structurally open, still attaching the honest `liveness` basis so
`reclassify` corrects the *display* at every render frame regardless of what triggered the
publish) would sidestep this while still closing the practical masking bug — it would, since
`reclassify` already demotes any `Running` snapshot whose carried basis fails `category()`
at render time, independent of what triggered the publish. But the contract's acceptance
item 2 explicitly rejects this shape in as many words: "`attention()` must decide through
this function when constructing the published `Running` value, **not merely populate the
opaque basis while keeping its own separate branch logic**." So this isn't a code fix
available to the loop without contradicting the sealed contract — it needs a ruling on
which requirement yields, not an implementer judgment call.

## Evidence

Reviewer independently ran, both passes (not restated from the implementer's own claim):
- `cargo build -p dashboard` — clean.
- `cargo test -p dashboard --lib` — 665 passed, 0 failed (658 baseline + 7 new: 4 in
  `reclassify_lease_tests.rs`, 2 in `machine_tests.rs`, 1 in `app_tests.rs`).
- `cargo clippy -p dashboard --all-targets -- -D warnings` — clean, re-verified after
  Residual 1's real fix landed (`clippy.toml` gone, scoped `#[allow]` on `PublicationOutput`
  in place, commit `6c04ac2`).
- `git diff --stat` — confirmed none of the forbidden files present.
- Dismissal non-regression: confirmed structural, not "harmless" — `shell/app.rs`'s
  `App::render` (lines 250-263) calls `reclassify` only, never `apply_events`; the new
  test `a_dismissed_session_stays_dismissed_through_its_lease_expiry` has exactly one
  `apply_events` call in the whole test, before dismissal, so `differs_ignoring_
  last_updated` is structurally never invoked for the expiry.
- Neither rejected shape (republishing from `publication.rs`'s corrective branch;
  deriving staleness from `turn_started` alone) reappears anywhere in the diff.

I independently re-ran all three checks myself after both passes and got the same
results. `R7.2 held, not reopened` recorded in `decisions.md` (2026-09-10 entry), per the
contract's required result — evidenced by the same dismissal test above.

## Verdict

**PASS.** Every acceptance-checklist bullet in contract v4 is met, and both review passes
converged with no contested implementation findings. The two boundary questions this gate
surfaced (Residuals 1 and 2) were outside this loop's own authority to resolve and were
escalated rather than decided unilaterally — both are now ruled on (advisor) and approved
(user), 2026-09-10: Residual 1 landed as its own standalone commit (`6c04ac2`), Residual 2
accepted as a documented pre-existing known issue with no code change (contract narrowed
to v4, matching the implementation as already built).

`make build && make test && make clippy -- -D warnings` pass repo-wide, re-verified after
Residual 1's real fix landed — this is the first point clippy genuinely tested T01c's
actual `AttentionState::Running` growth against the compliant fix rather than the
workaround. `make fmt`'s pre-existing repo-wide gap (documented since T01b's gate report)
remains unrelated to this task.

Committed: `crates/dashboard/src/snapshot.rs`, `session_state/machine.rs`,
`session_state/machine_tests.rs`, `shell/reclassify.rs`, `shell/reclassify_lease_tests.rs`,
`shell/reclassify_tests.rs`, `shell/app_tests.rs`, `shell/live.rs`, `mosaic/view.rs`,
`mosaic/view_tests.rs`, `mosaic/fixtures.rs`, `claude/mod_tests.rs`, this report,
`deferred.md`, `decisions.md`, and `contracts/T01c-attention-honesty.md` (v4). Residual 1's
fix (`publication.rs`) landed separately in commit `6c04ac2`, per its own standalone-commit
requirement — not part of this commit's diff.
