# T05 — scheduler

**Contract version** — 1

**Context** — goal: per-account fetch/backoff/pause state machine, driving
every discovered account's timer · who uses it: the render layer consumes its
`Vec<AccountQuota>` output · scale: 5 accounts today, cheap to add more ·
criticality: high — design doc itself records a prior real arithmetic bug in
an earlier draft of this exact logic (backoff-vs-stale-threshold interaction).

**Delivery profile** — `../delivery-profile.md` version 1 · task override: none.

**Boundaries** — owns: `crates/dashboard/src/quota/scheduler.rs` (new). May
depend on the `Provider` trait (T01) generically — must not import any
concrete provider type (`ClaudeProvider`, etc.); provider registration is
T-integration's job (M2), not this task's. Must not touch `provider.rs`,
`model.rs`, `mosaic/quota_band.rs`.

**Conventions** — `cargo check -p dashboard` / `cargo test -p dashboard` must
pass. Runs on tokio; SQLite reads (inside whatever a `Provider::discover`
does) go through `spawn_blocking` — the scheduler's job is just to call
`discover`/`fetch`/`parse` async-safely, not to know what's inside them.

**Skills to read and apply** — `writing-unit-tests` (this task's arithmetic
needs property/unit tests, not just a fixture-parse test), `code-quality`.

**Acceptance — done when** — one independent `AccountFetchState` per
`(provider_id, account_key)`; named constants exactly as design §6 states
(`POLL_INTERVAL`=5min, `RETRY_BASE_DELAY`=30s, `BACKOFF_CEILING`=8min,
`STALE_THRESHOLD`=10min, `EXPIRY_MARGIN`=5min,
`ENTITLEMENT_RECHECK_INTERVAL`=30min); retry ladder
`min(RETRY_BASE_DELAY * 2^(n-1), BACKOFF_CEILING)`, resets on success; a unit
test proves a row cannot go stale before the 4th consecutive failure (design
§6's stated property — 5.5/6.5/8.5/12.5 min elapsed for k=1..4, all but the
last under 10 min); proactive expiry re-read happens every tick from the
credential source directly (not once at startup) — a test proves a
mid-session credential refresh un-pauses the account without waiting for the
next `discover()`-cadence tick; `TokenExpired`/proactive-margin → `Paused`,
re-discovery-cadence recheck, resumes on a differing credential;
`CredentialDead` → same discover()-only recheck mechanism as `Paused` but its
own distinct state; `Unusable` accounts never call `fetch()`; `EntitlementMissing`
gets its own state and its own `ENTITLEMENT_RECHECK_INTERVAL`-cadence real
`fetch()` retry (not the discover()-only mechanism), returns to `Active` on
first success; `ParseError` counts as `FetchError::Failed` for backoff
purposes; staleness computed from `last_success_at` independent of `Paused`
(both can be true at once); `last_success_at = None` while `state == Active` is
`NoDataYet` — a **derived display condition, not a sixth `RowState` enum
variant** (design §6: "it isn't a scheduling condition, just the absence of
a fetch so far"). `RowState` stays five variants
(Active/Paused/CredentialDead/Unusable/EntitlementMissing); `NoDataYet` is
computed from `last_success_at` at read time, same as staleness, and must be
distinguishable from both stale-Active and all four failure glyphs by
whatever consumes `AccountQuota` (T06's job to render it, not this task's).

**Cross-state consequence (advisor) — `last_success_at == None` is reachable
in non-Active states too, not just Active.** A Claude token already expired
at startup pauses the account before any fetch ever succeeds (`Paused` with
`last_success_at == None`); an `Unusable` credential never fetches at all, so
it has no successful fetch for its entire life. Whatever this task exposes
for staleness/countdown must not treat `None` as "infinitely old" in any
state — that dims a plain `Active` row during its first poll at startup, the
same "misrendered as stale" failure design §6 forbids, arriving through
arithmetic instead of the state enum. One line, checked in every state:
**staleness and countdown both require `last_success_at.is_some()`; when
`None`, this task reports neither** (T06 renders that as no dimming, no
countdown — see T06's contract). Full account-discovery (finding a brand-new
account) runs at startup only — no background full-rescan.

**Gate** — report-only (refine-loop, lean form — conductor reads reviewer
findings + diff directly, no separate runner agent).

**Dependencies** — T01.

## Review Frame

**As of** — contract version 1

**Context** — This is the one place the design doc's own history shows a real
bug (an earlier draft asserted `BACKOFF_CEILING < STALE_THRESHOLD` was
sufficient; it wasn't — the fix is the retry-ladder-from-last-attempt
arithmetic now in the contract's acceptance line).

**Expectations** — Verify the stale-after-4-failures arithmetic against the
actual constants in code, don't just trust a comment restating design §6's
numbers. Verify the five states are mutually exclusive in the type (not five
booleans that can go inconsistent) and that `EntitlementMissing`'s recheck
path is genuinely distinct from `Paused`/`CredentialDead`'s.

**Depth** — Skip tokio-runtime-choice bikeshedding (async reqwest vs. blocking
is already settled in design §6 EXPECTS). Skip judging whether 5 named
constants should be configurable at runtime — out of scope per design §7.
