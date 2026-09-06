# Implementation Plan: Native Quota Display Cues

## Purpose

Make selected quota-window availability explicit without conflating it with
credential state. Weekly mode will distinguish no current weekly value from a
weekly period that has ended, and multi-account provider labels will retain the
provider identity alongside the account label.

## File Tree

```text
crates/dashboard/src/mosaic/quota_band.rs          (window status and labels)
crates/dashboard/src/mosaic/quota_band_tests.rs    (display scenarios)
tasks/2026-09-06-dashboard-native-quota.requirements.md (behavior contract)
tasks/2026-09-06-dashboard-native-quota/decisions.md    (decision record)
tasks/2026-09-07-dashboard-native-quota-display/spec-delta.md (change record)
```

## Data Model

No new scheduler `RowState` is introduced. Window availability is derived at
render time from the selected `QuotaWindow`, `resets_at`, `last_success_at`, and
the current `WindowMode`.

Display cases for the selected window:

- `last_success_at == None`: existing NoDataYet output, including blank status.
- No selected window after a successful snapshot: empty bar and `n/a`.
- Selected window with `resets_at <= now`: empty bar and `ended`.
- Selected window with a future or absent reset: existing percent/bar output and
  countdown behavior.

## Orchestration

1. Compute the display name for each account. A multi-account provider uses
   `{provider_id}/{label}`; the existing account-key fallback remains the data
   layer's responsibility.
2. Resolve the selected window for the current mode.
3. Apply NoDataYet precedence before window availability.
4. Render the fixed-width status field as blank, `n/a`, `ended`, or the normal
   countdown.
5. Keep account-state glyphs independent of window status.

## Boundaries

### IN SCOPE

- Weekly and session selected-window availability cues in the quota band.
- Provider-qualified labels for every multi-account provider.
- Unit/render tests for missing, ended, available, NoDataYet, paused, and narrow
  label cases.
- Update the native-quota requirements and decision records.

### OUT OF SCOPE

- No new `RowState` variant or scheduler transition.
- No provider-specific branch for Codex in the renderer.
- No change to API parsing or credential discovery.
- No change to the existing `Paused` credential-expiry glyph.

### MUST NOT CHANGE

- The fixed one-bar-per-account layout and weekly-mode marker.
- Existing NoDataYet semantics.
- Existing stale dimming and normal countdown behavior for available windows.

### MUST FOLLOW

- Preserve fixed field widths so adjacent account columns do not move.
- Use `n/a` for an omitted selected window and `ended` for a past reset; do not
  use `expired`, which is reserved conceptually for credential expiry.
- Retain the provider prefix when truncating a qualified account label.

## Pre-Decisions

### Decision: Window cue location

Options: add a new row glyph; replace the bar label; use the existing status/
countdown field.

Choice: use the existing status/countdown field.

Rationale: window availability is local to the selected window, not the whole
account. A new row glyph would incorrectly compete with `Paused`,
`CredentialDead`, `Unusable`, and `EntitlementMissing`.

### Decision: Missing versus ended text

Options: use one marker for both; show `n/a` for missing and `ended` for a past
reset; show `expired` for both.

Choice: `n/a` for missing and `ended` for a past reset.

Rationale: the two states carry different information, and `expired` could be
mistaken for the existing credential-expired/Paused state.

### Decision: Qualified label format

Options: provider plus space; provider plus colon; provider plus slash.

Choice: `{provider_id}/{account_label}`.

Rationale: the slash is compact, unambiguous, and preserves the provider name
when the account label is truncated.

## Testing Strategy

- Test an available selected window retains percent and countdown.
- Test a missing selected window renders an empty bar with `n/a` and no percent.
- Test a past reset renders an empty bar with `ended` and no percent.
- Test NoDataYet suppresses `n/a`/`ended` and retains the existing blank status.
- Test a paused account keeps its state glyph while showing window-local status.
- Test `codex/littleluck` and `codex/biztier` labels, including truncation that
  retains `codex/`.
- Run `cargo test -p dashboard`, `cargo check --all-targets`, and clippy.

## Acceptance Criteria

- [ ] Weekly mode visibly distinguishes available, omitted, and ended windows.
- [ ] NoDataYet remains distinct from an omitted or ended window.
- [ ] Account-state glyphs remain independent of window status.
- [ ] Multi-account labels include provider identity and account label/key.
- [ ] Existing fixed-width and normal rendering tests remain green.
- [ ] Native-quota requirements, decision record, and spec delta match the
  implemented behavior.

## Task Breakdown

### Task 1: Update behavior records

- **What:** Amend the native-quota requirements, append the decision, and add
  the cycle spec delta.
- **Files:** `tasks/2026-09-06-dashboard-native-quota.requirements.md`,
  `tasks/2026-09-06-dashboard-native-quota/decisions.md`,
  `tasks/2026-09-07-dashboard-native-quota-display/spec-delta.md`
- **Depends on:** none
- **Agent:** luna-high
- **Verify:** spec validation passes

### Task 2: Implement display behavior and tests

- **What:** Add window-local status rendering and provider-qualified labels,
  preserving fixed widths and NoDataYet precedence.
- **Files:** `crates/dashboard/src/mosaic/quota_band.rs`,
  `crates/dashboard/src/mosaic/quota_band_tests.rs`
- **Depends on:** Task 1
- **Agent:** luna-high
- **Verify:** targeted tests and `cargo test -p dashboard` pass
