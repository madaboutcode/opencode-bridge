# Spec Delta — Native Quota Display Cues

## MODIFIED
- **R8** (`tasks/2026-09-06-dashboard-native-quota.requirements.md`): multi-account labels change from an unqualified label or numbered provider name to `{provider_id}/{label}`; the full qualified labels fit at the normal 150-column layout, and only constrained labels truncate while retaining the provider prefix; single-account providers continue to show the provider name, and the account-key fallback remains available.
  reason: `tasks/2026-09-06-dashboard-native-quota/decisions.md`, 2026-09-07 native quota display cues decision; provider identity must remain visible when accounts are shown together.
- **R10** (`tasks/2026-09-06-dashboard-native-quota.requirements.md`): the selected window now has explicit missing and ended display states while future and absent-reset windows retain normal rendering.
  reason: `tasks/2026-09-06-dashboard-native-quota/decisions.md`, 2026-09-07 native quota display cues decision; an empty bar alone cannot distinguish unavailable usage from a completed period.

## ADDED
- **R10.3** (`tasks/2026-09-06-dashboard-native-quota.requirements.md`): after a successful snapshot, a missing selected window displays `n/a` and a selected window with `resets_at <= now` displays `ended`, both with empty bars and no percent; NoDataYet keeps the existing blank status.
  reason: the display amendment's consumer-facing distinction between absent data, an ended window, and no successful snapshot.
