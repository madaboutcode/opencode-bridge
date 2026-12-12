# Decisions — agentgrid-provider-oauth

## 2026-09-22 — Initial scoping posture

Considered / Chosen / Why / Limitations / Reversal — The run is a separate macOS-only CLI proof-of-login for Claude and OpenAI; it uses agentgrid-owned Keychain services with provider/account isolation, deterministic tests plus throwaway live smoke, and no dashboard API integration. This preserves the supplied scope while protecting long-lived credentials. Reversal: any new provider evidence or user-approved security posture change updates this entry before contracts are sealed.

## 2026-09-22 — Advisor calibration

Considered / Chosen / Why / Limitations / Reversal — Advisor recommended provider-specific callback/request evidence, hard Keychain failure, claims-only OpenAI identity labeling, deterministic tests plus redacted live smoke, atomic refresh, and strict provider/account isolation. These became the user-approved material posture below. Reversal: new provider evidence or user-approved posture amendment.

## 2026-09-22 — APPROVAL: user material posture

Considered / Chosen / Why / Limitations / Reversal — User approved: provider-specific documents (Claude `:54545/callback` + JSON token requests; OpenAI `:1455/auth/callback` + form encoding); hard failure when Keychain is unavailable; broad task-supplied Claude scopes; email as the Keychain account key; OpenAI `id_token` claims for identity labeling only with required claims/issuer/audience and no claimed signature verification; deterministic tests plus one redacted live smoke per provider. Email collision risk is accepted for this run, with duplicate detection/reporting and live evidence as the reversal trigger. Reversal: provider evidence demonstrates same-email distinct accounts, or user approves an amendment.

## 2026-09-22 — APPROVAL: advisor M0 scoping sign-off

Considered / Chosen / Why / Limitations / Reversal — Advisor signed off M0 after the user-approved delivery profile v2, source-ground-truth checkpoint, bookkeeper state acknowledgment, branch policy, task topology, milestones, acceptance coverage, and no-secret evidence requirements were recorded. Proceed to decomposition and architect contracts. Reversal: new evidence invalidates provider protocol, storage safety, or the supported workflow boundary.

## 2026-09-22 — APPROVAL: conductor team roster

Considered / Chosen / Why / Limitations / Reversal — User approved advisor `sol-medium`, architect `sol-high`, implementer `deepseek-flash`, reviewer `luna-high`, and bookkeeper `mimo`; `Main` remains conductor and does not write shipping implementation. Distinct architect, implementer, and reviewer roles preserve independent structural and implementation gates. Limitation: the advisor binding prioritizes cost-balanced judgment over the strongest available model. Reversal: the user changes a role binding, or a role repeatedly fails its gate duties.

## 2026-09-22 — APPROVAL: CLI UX and authorization URL output

Considered / Chosen / Why / Limitations / Reversal — User chose CLI-only account management and unrestricted live stdout delivery of the complete ephemeral authorization URL for `login-claude` and `login-openai`; the command also attempts to open the browser. This resolves the contradiction between usable URL delivery and the former ban on state/PKCE challenge output. The exception applies only to the complete URL on login stdout. Raw URLs remain prohibited from logs, errors, snapshots, fixtures, and durable evidence; tokens, authorization codes, and PKCE verifiers remain prohibited on every output channel. Limitation: redirected stdout can retain the URL and its ephemeral state/challenge values; the user accepted this larger capture surface. Reversal: a future security posture requires TTY-only or browser-only delivery.

## 2026-09-22 — APPROVAL: refresh verification boundary

Considered / Chosen / Why / Limitations / Reversal — User approved release-blocking controlled-clock deterministic proof for near-expiry refresh, rotated-token persistence, failed-refresh preservation, and re-login behavior. Live smoke must prove real login, Keychain service/account metadata, ordinary reload, and logout; it records real refresh only if a credential is naturally inside the five-minute threshold. This avoids multi-day waits and unsafe reading/rewriting of real Keychain password JSON. Limitation: release does not require a forced live refresh. Reversal: a safe provider-supported mechanism makes live refresh deterministic without exposing credential material.

## 2026-09-22 — APPROVAL: decomposition plan sign-off

Considered / Chosen / Why / Limitations / Reversal — Advisor granted PASS after confirming coherent profile v4 output and refresh policies, explicit A00/T01–T07 ownership and gates, parallel T02/T03/T04 topology after T01, defined non-macOS behavior, durable source authority, and sanitized evidence protocol. Architect contract authoring may begin; no implementation starts until each structural contract is sealed and has an advisor-authored Review Frame. Reversal: architect reconciliation exposes a source constraint that invalidates the plan.

## 2026-09-22 — APPROVAL: organic quota-path refresh

Considered / Chosen / Why / Limitations / Reversal — User rejected a standalone accounts/refresh command. Login/logout remain the OAuth management commands; normal agentgrid quota queries become the shipped credential consumer. Before a provider quota request, agentgrid loads the stored credential and refreshes it when inside the five-minute threshold, atomically persists a valid rotation, preserves the last good record on failure, and surfaces re-login required. This explicitly expands the run beyond the earlier no-quota-integration boundary; exact component ownership must be source-grounded before profile v5 and contract revision. Limitation: multi-account selection and provider-specific quota call ownership must follow existing quota architecture rather than be invented. Reversal: source evidence shows no safe quota integration boundary within this run, requiring a new user-approved decomposition.
