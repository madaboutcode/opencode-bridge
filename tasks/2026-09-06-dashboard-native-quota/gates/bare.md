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

## T06 — render layer extension

Verdict: pass. Consumes `Vec<AccountQuota>` via `windows.get(&WindowKind::Session/Weekly)`,
`w` toggles a single bar (not two — corrected the old always-show-both layout per
design §1/§6), four fixed-position glyphs for Paused/CredentialDead/Unusable/
EntitlementMissing, `last_success_at.is_none()` suppresses stale-dimming/
countdown/percent in every `RowState`. Found and fixed a real pre-existing bug
along the way: `"opencode-go"` is exactly `NAME_WIDTH` (11) chars and rendered
with no gap before the window label — widened to 12, added a regression test.
No `renders/*.txt` staged (confirmed via `git status --ignored`), per the
golden-render policy. Verified independently: `cargo check --all-targets`/
`clippy -- -D warnings` clean, 460 lib tests after merging the full integrated
tree (T02/T03/T05 all present). One accepted transitional decision, in scope
for M2 already: `shell/app.rs`'s `quota_rx` still reads the old poller;
`render()` gets an explicit empty `Vec<AccountQuota>` (documented inline) until
M2 wires T05's scheduler channel — matches PLAN.md's M2 scope ("registry
wiring"), not a new gap. Self-recovered from the worktree-base bug (created
`feature/dashboard-native-quota-t06` off the correct tip itself). Commit
`6bab657`, merged at `6388660`.

## T04 — CodexProvider

Verdict: pass. `classify_slot` (mapper.rs) matches the duration-not-slot rule
exactly, verified by reading it directly: recognized duration (18000/604800)
→ Session/Weekly by name; present-but-unrecognized duration →
`Other(Duration(seconds))`; slot position used only when the duration field
is genuinely absent (`None` branch, last in the match). `discover()` filters
T03's shared credential module to `KIND_OPENAI`, no duplication. No
serde/sqlite `Display` leak — grepped every `.to_string()` in the new files,
all are `reqwest::Error`/string literals/test fixtures, none touch a
`serde_json::Error`/`rusqlite::Error`. Verified independently: `cargo check
--all-targets`/`clippy -- -D warnings` clean, 479 lib tests after
integrating onto the full M1 tree. Self-recovered from the worktree-base bug
(fast-forward merge, no manual copying — the fourth agent to hit and fix
this correctly). Commit `40d5f16`, merged at `6e7e649`. **M1 complete.**
