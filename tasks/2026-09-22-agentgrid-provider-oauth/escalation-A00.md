# Escalation A00 — unreachable shipped load/refresh workflow

- Escalated: A00 (contract authoring and sealing) — A00 report NOT ACCEPTED after two passes; no contracts sealed.
- Raised by: Main (conductor) at escalation-open, 2026-09-22; structural review by `architect.contract-reviewer` (P1, NOT ACCEPTED).
- Why disputed: profile v4 requires a reachable shipped later load/refresh workflow; the shipped CLI grammar has no caller that reaches the load/refresh seam (details below).
- Blocking: sealing of contracts T01–T06a and the advisor Review Frames; all implementation tasks T01–T07 depend on A00; the run is held in escalation.
- Path to resolution: user decision recorded (see "Decision — 2026-09-22"); conductor source-grounds the existing quota path, amends profile/decomposition, and returns affected contracts to the architect and independent review; escalation closes when contracts are re-sealed.
- Deadline or escalation target: none specified.

## Decision — 2026-09-22

User approved organic credential load and near-expiry refresh in the existing quota-query path and rejected standalone maintenance commands (durable: decisions.md "APPROVAL: organic quota-path refresh"; run log APPROVAL row). Before a provider quota request, agentgrid loads the stored credential and refreshes when inside the five-minute threshold; this explicitly expands the run beyond the earlier no-quota-integration boundary. Exact component ownership must be source-grounded before profile v5 and contract revision. Escalation remains open pending the profile/decomposition amendment and contract re-submission.

---

## Files and calibration

- Area: CLI orchestration and credential lifecycle reachability.
- Delivery profile: version 4.
- Contracts: T01–T06a version 1; no Review Frames authored or contracts sealed.
- Gate report: `gates/A00-report.md`.
- Structural review: two passes by distinct `luna-high` reviewer `architect.contract-reviewer`.

## Residual finding

The profile requires later credential loading and expiry-aware refresh. The approved shipped CLI exposes only `login-claude`, `login-openai`, and `logout <claude|openai> [account-email]`; TUI/normal startup modes must remain unchanged. The draft T05 library seam can load and refresh, and login can immediately reload after save, but no later user action calls that seam. Therefore the implementation cannot provide a reachable shipped refresh lifecycle without inventing a command or adding forbidden startup/TUI side effects.

## Views

- Reviewer: P1, NOT ACCEPTED. A shipped caller must be named or the delivery profile must explicitly narrow load/refresh to deterministic library proof and remove ordinary later-load evidence.
- Architect: agrees; stopped after two passes and left every contract unsealed.
- Conductor: the finding is valid and release-relevant. Narrowing refresh to an unreachable library seam would contradict the mission's "later load/refresh" lifecycle and produce dead product behavior. Refresh during logout is semantically wrong; refresh during unrelated normal startup contaminates existing modes. The least surprising correction is a read-only CLI command, preferably `agentgrid accounts <claude|openai>`, which enumerates provider accounts, refreshes credentials inside the threshold, atomically stores valid rotations, and prints only identity/plan/org plus re-login status. It keeps UX CLI-only and gives T06b an ordinary-load path.

## Evidence and consequence

- Scenario: user logs in, later runs agentgrid after the access token becomes stale. With the current three commands, no action loads the credential for use or triggers refresh.
- Likelihood: certain; the call graph has no reachable caller.
- Consequence: the promised expiry-aware lifecycle is not shipped. Stored credentials age silently; deterministic tests would prove only unreachable library behavior.
- Recoverability: high before implementation via a small profile/grammar amendment; expensive after sealing because T05, T06a, T06b, CLI tests, help/error behavior, and Review Frames would all need revision.
- Security: an accounts command must preserve the no-secret output boundary and failed-refresh preservation; it must not display tokens or Keychain password data.
- Non-deferrable relevance: incomplete supported workflow, not an optional hardening concern.

## Why the loop did not converge

The source skeleton is no longer the problem. The approved product boundary simultaneously requires a behavior and forbids every invocation point that could reach it. Further contract edits cannot resolve an authority contradiction. Advisor disposition and, if classified as a profile challenge, user approval are required.

## Requested adjudication

Choose one:

1. **Profile challenge — add CLI caller (conductor recommendation):** add `agentgrid accounts <claude|openai>` as the only later load/refresh entry point; amend profile/PLAN/authority and issue updated T05/T06a/T06b contract requirements.
2. **Profile challenge — narrow lifecycle:** retain only login/logout commands; make load/refresh library behavior deterministic-test-only and remove shipped later-load/live ordinary-load claims.
3. **Alternative named CLI grammar:** preserve the reachable lifecycle under another explicit command with equivalent behavior.

Outcome: none of the three as proposed — the user chose organic integration into the existing quota-query path (see "Decision — 2026-09-22").
