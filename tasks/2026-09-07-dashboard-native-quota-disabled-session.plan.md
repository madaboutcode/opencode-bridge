# Implementation Plan: Disable Session View After Weekly Expiry

## Purpose

Make the quota band reflect account usability when a successful snapshot shows
that the weekly entitlement is unavailable. A normal 5h value must not suggest
that the account can be used when its weekly entitlement has ended or is not
reported.

## File Tree

```text
crates/dashboard/src/mosaic/quota_band.rs
crates/dashboard/src/mosaic/quota_band_tests.rs
tasks/2026-09-06-dashboard-native-quota.requirements.md
tasks/2026-09-06-dashboard-native-quota/decisions.md
```

## Data Model

No model or scheduler field is added. The renderer derives account-level
weekly availability from the existing successful-snapshot marker and weekly
window:

- No successful snapshot: existing NoDataYet behavior takes precedence.
- Successful snapshot with no weekly window: weekly entitlement unavailable.
- Successful snapshot with a weekly reset at or before `now`: weekly
  entitlement ended.
- Provider-reported weekly `rate-limited` status or 100% usage: weekly
  entitlement is over quota regardless of reset timestamp.
- Successful snapshot with a future weekly reset or no weekly reset: weekly
  entitlement is not over quota by this rule unless the provider reports
  rate-limiting or the window is full.

## Orchestration

1. Resolve the weekly window independently of the selected display mode.
2. Apply NoDataYet precedence.
3. In weekly mode, preserve `n/a` for missing and `ended` for past reset.
4. In session mode, when weekly availability is unavailable or ended, render a
  crossed-out 5h bar with red `quota over` and suppress the session percent/countdown.
5. Keep row-state glyphs, stale dimming, fixed columns, and narrow-width
   degradation independent of this window-level cue.

## Boundaries

### IN SCOPE

- Mark the session display as over quota when the weekly entitlement is
  unavailable after a successful snapshot.
- Preserve the existing weekly `n/a` and `ended` cues.
- Add renderer and mapper tests for missing, ended, available, rate-limited,
  full, and NoDataYet cases.
- Preserve provider-reported rate-limit status in the shared quota-window model.
- Update the native-quota behavior records.

### OUT OF SCOPE

- No provider-specific `opencode-go` rendering branch.
- No new `RowState`, scheduler transition, or request behavior change.
- No change to actual request scheduling or credential refresh behavior.

### MUST NOT CHANGE

- A session with a valid weekly window continues to show its own percent and
  countdown.
- NoDataYet remains blank rather than claiming an over-quota entitlement.
- Weekly-mode `n/a` and `ended` wording remains unchanged.

### MUST FOLLOW

- Use a red crossed-out bar and `quota over` in session mode so the visual cannot be
  read as available capacity.
- Keep the status field fixed-width and preserve both account-column starts.
- Keep the derivation provider-neutral.

## Pre-Decisions

### Decision: Scope of disabling

Options: OpenCode Go only; every account with an unavailable weekly window;
introduce a provider capability flag.

Choice: every account with an unavailable weekly window, derived in the
provider-neutral renderer.

Rationale: the observable guarantee is account usability, not provider name.
Hardcoding OpenCode Go would violate the quota band's provider-neutral
boundary, while a capability model is unnecessary until a provider reports a
different entitlement contract.

### Decision: Session-mode wording

Options: reuse `ended`; use `n/a`; show a red crossed-out bar with `quota over`.

Choice: a red crossed-out bar with `quota over`.

Rationale: `ended` describes the weekly period and `n/a` describes missing
weekly data. A red crossed-out bar plus `quota over` directly answers why the
otherwise-valid 5h view is not usable.

## Testing Strategy

- Feature test: a successful snapshot with an ended weekly window renders a
  crossed-out 5h bar, `quota over`, and no session percent.
- Test a missing or rate-limited weekly window produces the same over-quota session
  display.
- Test a future weekly reset leaves the session percent/countdown unchanged.
- Test NoDataYet suppresses `quota over` and keeps the existing blank status.
- Run the complete dashboard test suite and compile/lint checks.

## Verification Checkpoints

| After step | Verify | Fail action |
|---|---|---|
| Renderer change | Targeted quota-band tests | Fix status precedence/layout before broader checks |
| Behavior records | Diff check and scenario review | Correct wording to match observable behavior |
| Full change | `cargo test -p dashboard` | Fix regressions before completion |

## Acceptance Criteria

- [ ] Ended weekly entitlement disables the 5h display.
- [ ] Missing weekly entitlement disables the 5h display after success.
- [ ] Weekly mode still distinguishes `n/a` and `ended`.
- [ ] NoDataYet remains distinct and blank.
- [ ] Normal available accounts retain current session rendering.
- [ ] Fixed-width grid and narrow layout remain intact.
- [ ] Tests, check, and clippy pass.

## Task Breakdown

### Task 1: Update renderer and tests

- **What:** Add the account-level weekly availability check to session-mode
  rendering and cover the new behavior.
- **Files:** `crates/dashboard/src/mosaic/quota_band.rs`,
  `crates/dashboard/src/mosaic/quota_band_tests.rs`
- **Depends on:** none
- **Agent:** current session
- **Verify:** targeted tests and full dashboard tests

### Task 2: Update behavior records

- **What:** Add the session-disable rule and its scenarios to the requirements
  and append the decision record.
- **Files:** `tasks/2026-09-06-dashboard-native-quota.requirements.md`,
  `tasks/2026-09-06-dashboard-native-quota/decisions.md`
- **Depends on:** Task 1
- **Agent:** current session
- **Verify:** `git diff --check` and implementation/spec consistency review
