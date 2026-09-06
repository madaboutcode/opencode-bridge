# Bare-gate log — dashboard-native-quota

One line per bare-gated task: verdict, evidence checked, commit.

## T02 — ClaudeProvider

Verdict: pass. Contract acceptance criteria met (window classification by
name including `Other("sonnet")`/`Other("fable")`, 401/403→`TokenExpired`,
fixture tests for normal/missing-window/expiry-margin cases). R7 followed:
no serde `.to_string()`/`Display` in any error path; `DiscoverError` uses
T01's closed `StoreUnreadableReason`. Verified independently, not
self-report: reran `cargo check`/`cargo clippy --all-targets`/`cargo test`
myself in the worktree — clean, 395 lib tests passing (18 new). One
judgment call accepted: proactive `EXPIRY_MARGIN` comparison itself lives in
T05 (scheduler), not here — T02 exposes `Credential::expires_at()` correctly
parsed from ms-epoch, consistent with T01's actual type shape (no such field
exists on `DiscoveredAccount` for T02 to compare against). Commit `e77892f`.

## T03 — opencode shared credentials + OpenCodeGoProvider

Verdict: pass. Contract acceptance criteria met (merge precedence db-wins,
rolling/weekly/monthly independently optional, 401→CredentialDead,
403 EntitlementError→EntitlementMissing). The two highest-stakes checks
verified directly, not from the report: grepped `CredentialValue` — no
`refresh` field exists on the struct at all, confirmed by reading the type
declaration; grepped every `.to_string()`/`Display` call in the new files —
none touch a `serde_json::Error` or `rusqlite::Error`, `StoreUnreadable`
paths route through T01's `StoreUnreadableReason::from`. `Transport(String)`
from `reqwest::Error` present (same already-accepted pattern as T01/T02, not
a new leak). Verified independently: `cargo check`/`clippy --all-targets`
clean, 429 lib tests passing in the worktree before merge, 446 after
integration on the feature branch. Self-recovered from the worktree-base bug
(discarded an initial hand-copy workaround, did the merge properly once
flagged). Commit `5853142`, merged at `fe3f938`.
