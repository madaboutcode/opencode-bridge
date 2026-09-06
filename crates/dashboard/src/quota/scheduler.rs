//! Per-account fetch/backoff/pause state machine — the scheduler design
//! `tasks/2026-09-06-dashboard-native-quota.design.md` §6 describes. Owns
//! one [`AccountFetchState`] per `(provider_id, account_key)` and drives it
//! forward by calling [`Provider::discover`]/[`Provider::fetch`]/
//! [`Provider::parse`] against the trait generically — this file never
//! imports a concrete provider type (`ClaudeProvider` etc.); that wiring is
//! a later task's job.
//!
//! Two layers, deliberately kept separate:
//! - [`AccountFetchState`] is a **pure** state machine: every method takes
//!   `now` as an argument and does no I/O, so the arithmetic this design
//!   doc's own history shows a real bug in (the retry-ladder-vs-staleness
//!   interaction) is fully unit-testable without a fake clock or a runtime.
//! - [`tick`] is the thin async shim around it: it calls `discover()`
//!   (inside `spawn_blocking`, since it's file/keychain I/O) and
//!   `fetch()`/`parse()`, and feeds the result into the pure state
//!   machine. This is the only part of this file that touches tokio.

use std::collections::HashMap;
use std::sync::Arc;

use chrono::{DateTime, Duration as ChronoDuration, Utc};
use tokio::sync::watch;

use crate::quota::model::{Account, AccountQuota, QuotaWindow, RowState, WindowKind};
use crate::quota::provider::{
    CredentialState, DiscoverError, DiscoveredAccount, FailureCause, FetchError, Provider,
};

#[cfg(test)]
#[path = "scheduler_tests.rs"]
mod tests;

// ---- Named constants (design §6) — never a literal at a call site below. ----

/// Steady-state cadence for a healthy `Active` account, and the fixed
/// recheck cadence for `Paused`/`CredentialDead`/`Unusable`'s
/// `discover()`-only recheck loop.
pub const POLL_INTERVAL: ChronoDuration = ChronoDuration::minutes(5);
/// The first retry delay after one failed fetch; see [`retry_delay`].
pub const RETRY_BASE_DELAY: ChronoDuration = ChronoDuration::seconds(30);
/// The retry ladder's ceiling; see [`retry_delay`].
pub const BACKOFF_CEILING: ChronoDuration = ChronoDuration::minutes(8);
/// How old `last_success_at` must be before a row reads as stale. Owned by
/// the render layer's display rule (R13) — this file only has to make sure
/// its own arithmetic can't push a healthy row past it before real
/// sustained failure (see `retry_delay`'s doc comment and this module's
/// `cannot_go_stale_before_fourth_consecutive_failure` test).
pub const STALE_THRESHOLD: ChronoDuration = ChronoDuration::minutes(10);
/// A credential expiring within this margin of `now` is treated the same
/// as already expired — see [`AccountFetchState::apply_active_tick_discovery`].
pub const EXPIRY_MARGIN: ChronoDuration = ChronoDuration::minutes(5);
/// Recheck cadence for `EntitlementMissing`'s real `fetch()` retry —
/// deliberately far slower than `POLL_INTERVAL`, since these calls are
/// expected to keep failing until Ajeesh acts outside the tool.
pub const ENTITLEMENT_RECHECK_INTERVAL: ChronoDuration = ChronoDuration::minutes(30);

/// `next_delay = min(RETRY_BASE_DELAY * 2^(n-1), BACKOFF_CEILING)` — design
/// §6's corrected retry ladder, given `n` = `consecutive_failures` (must be
/// `>= 1`; the caller only reaches for this after recording a failure).
/// Values for `n` = 1..6: 30s, 1m, 2m, 4m, 8m, 8m, ... — an earlier draft
/// of this design asserted `BACKOFF_CEILING < STALE_THRESHOLD` alone made a
/// row's staleness policy-proof; that's false (staleness is measured from
/// `last_success_at`, backoff from the *last attempt*), and this ladder
/// starting well below `POLL_INTERVAL` is the actual fix — see this
/// module's `cannot_go_stale_before_fourth_consecutive_failure` test for
/// the corrected property it buys.
pub fn retry_delay(consecutive_failures: u32) -> ChronoDuration {
    assert!(
        consecutive_failures >= 1,
        "retry_delay is only defined for consecutive_failures >= 1, got 0"
    );
    // Cap the shift well below where `1i64 << shift` could overflow;
    // `BACKOFF_CEILING` is reached at n=5, so anything past ~40 is already
    // deep past the ceiling and only exists to avoid UB on a pathological
    // input.
    let shift = (consecutive_failures - 1).min(40);
    let scaled = RETRY_BASE_DELAY.num_seconds().saturating_mul(1i64 << shift);
    ChronoDuration::seconds(scaled.min(BACKOFF_CEILING.num_seconds()))
}

/// One `(provider_id, account_key)`'s independent cadence/backoff/pause
/// state (design §6, R12.1: never a shared bucket across accounts, even
/// two under the same provider). Every state-changing method takes `now`
/// explicitly and performs no I/O and no clock reads — the async shim
/// ([`tick`]) is what supplies `now` and the results of `discover()`/
/// `fetch()`/`parse()`.
#[derive(Debug, Clone)]
pub struct AccountFetchState {
    pub account: Account,
    state: RowState,
    /// When `state` was last entered — the reference point for
    /// `discover()`-only and `EntitlementMissing` recheck cadences (their
    /// own `RowState` variants only carry a display-oriented `since` for
    /// `Paused`/`CredentialDead`/`EntitlementMissing`; `Unusable` carries
    /// none, so this field is what makes the recheck-due computation
    /// uniform across all four non-`Active` states).
    entered_state_at: DateTime<Utc>,
    consecutive_failures: u32,
    /// The last time this account was actually acted on for any reason —
    /// a fetch attempt, a proactive-expiry check, or a discover()-only
    /// recheck. `None` only until the very first tick.
    last_attempt_at: Option<DateTime<Utc>>,
    last_success_at: Option<DateTime<Utc>>,
    windows: HashMap<WindowKind, QuotaWindow>,
    /// The most recent credential known for this account — refreshed on
    /// every `discover()` re-read (proactive check or recheck) and passed
    /// to `Provider::fetch`.
    discovered: DiscoveredAccount,
}

impl AccountFetchState {
    /// Builds the initial state for a just-discovered account. Checks the
    /// proactive-expiry condition immediately: a credential already
    /// expired (or inside `EXPIRY_MARGIN`) at startup pauses the account
    /// before any fetch ever runs — `Paused` with `last_success_at ==
    /// None` (the cross-state consequence the contract calls out: `None`
    /// is reachable outside `Active` too, and must never be read as
    /// "infinitely old" in any state).
    pub fn new(account: Account, discovered: DiscoveredAccount, now: DateTime<Utc>) -> Self {
        let state = Self::state_for_fresh_credential(&discovered, now);
        Self {
            account,
            state,
            entered_state_at: now,
            consecutive_failures: 0,
            last_attempt_at: None,
            last_success_at: None,
            windows: HashMap::new(),
            discovered,
        }
    }

    fn state_for_fresh_credential(discovered: &DiscoveredAccount, now: DateTime<Utc>) -> RowState {
        match &discovered.credential {
            CredentialState::Unusable(reason) => RowState::Unusable(*reason),
            CredentialState::Usable(cred) => {
                let expired_or_near_margin = cred
                    .expires_at()
                    .is_some_and(|exp| exp <= now + EXPIRY_MARGIN);
                if expired_or_near_margin {
                    RowState::Paused { since: now }
                } else {
                    RowState::Active
                }
            }
        }
    }

    pub fn state(&self) -> &RowState {
        &self.state
    }

    pub fn last_success_at(&self) -> Option<DateTime<Utc>> {
        self.last_success_at
    }

    pub fn discovered_account(&self) -> &DiscoveredAccount {
        &self.discovered
    }

    fn transition_to(&mut self, new_state: RowState, now: DateTime<Utc>) {
        self.state = new_state;
        self.entered_state_at = now;
    }

    /// When this account's next scheduler action (a fetch, a proactive
    /// expiry check, or a discover()-only recheck) is due.
    pub fn next_due_at(&self) -> DateTime<Utc> {
        match &self.state {
            RowState::Active if self.consecutive_failures > 0 => {
                let last = self
                    .last_attempt_at
                    .expect("consecutive_failures > 0 implies at least one attempt happened");
                last + retry_delay(self.consecutive_failures)
            }
            RowState::Active => match self.last_attempt_at.or(self.last_success_at) {
                Some(t) => t + POLL_INTERVAL,
                // Never attempted: a brand-new account's first fetch runs
                // immediately rather than waiting a full POLL_INTERVAL,
                // same precedent as this crate's existing OpenQuota poller
                // (`quota/mod.rs::spawn_poller`)'s "first read happens
                // immediately" rule.
                None => DateTime::<Utc>::MIN_UTC,
            },
            RowState::EntitlementMissing { .. } => {
                self.last_attempt_at.unwrap_or(self.entered_state_at) + ENTITLEMENT_RECHECK_INTERVAL
            }
            RowState::Paused { .. } | RowState::CredentialDead { .. } | RowState::Unusable(_) => {
                self.last_attempt_at.unwrap_or(self.entered_state_at) + POLL_INTERVAL
            }
        }
    }

    pub fn is_due(&self, now: DateTime<Utc>) -> bool {
        now >= self.next_due_at()
    }

    /// Records that a scheduler action happened but produced no state
    /// change (used only for the "discover() came back empty/erroring for
    /// an already-known account" edge case `tick` handles — see its own
    /// comment). Exists so an unusual read doesn't make the account spin
    /// every subsequent tick indefinitely.
    fn mark_attempt_without_transition(&mut self, now: DateTime<Utc>) {
        self.last_attempt_at = Some(now);
    }

    /// Applies a fresh `discover()` read taken while `Active`, before a
    /// scheduled fetch — design §6's proactive-expiry check, re-run every
    /// tick (not just at startup) so a mid-session credential refresh is
    /// picked up without waiting for a restart. Returns whether the caller
    /// should still go ahead and call `fetch()` this tick.
    pub fn apply_active_tick_discovery(
        &mut self,
        fresh: DiscoveredAccount,
        now: DateTime<Utc>,
    ) -> bool {
        debug_assert!(
            matches!(self.state, RowState::Active),
            "apply_active_tick_discovery called from non-Active state {:?}",
            self.state
        );
        self.last_attempt_at = Some(now);
        match &fresh.credential {
            CredentialState::Unusable(reason) => {
                let reason = *reason;
                self.discovered = fresh;
                self.transition_to(RowState::Unusable(reason), now);
                false
            }
            CredentialState::Usable(cred) => {
                let expired_or_near_margin = cred
                    .expires_at()
                    .is_some_and(|exp| exp <= now + EXPIRY_MARGIN);
                self.discovered = fresh;
                if expired_or_near_margin {
                    self.transition_to(RowState::Paused { since: now }, now);
                    false
                } else {
                    true
                }
            }
        }
    }

    /// Applies a fresh `discover()` read taken while `Paused`,
    /// `CredentialDead`, or `Unusable` — the shared discover()-only
    /// recheck mechanism. Resumes to `Active` when the credential differs
    /// from the one that caused the pause (`Paused`/`CredentialDead`) or
    /// has become usable at all (`Unusable`) — design §6's "picks the
    /// renewed token up automatically," and (for `Unusable`) the design
    /// doc's own scoping of this recheck loop to "accounts already known
    /// and Paused/Unusable."
    pub fn apply_recheck_discovery(&mut self, fresh: DiscoveredAccount, now: DateTime<Utc>) {
        debug_assert!(
            matches!(
                self.state,
                RowState::Paused { .. } | RowState::CredentialDead { .. } | RowState::Unusable(_)
            ),
            "apply_recheck_discovery called from a state with no recheck cadence: {:?}",
            self.state
        );
        self.last_attempt_at = Some(now);
        let resumes = match (&self.state, &fresh.credential) {
            (RowState::Unusable(_), CredentialState::Usable(_)) => true,
            (RowState::Paused { .. } | RowState::CredentialDead { .. }, CredentialState::Usable(_)) => {
                fresh.credential != self.discovered.credential
            }
            _ => false,
        };
        if resumes {
            self.discovered = fresh;
            self.consecutive_failures = 0;
            self.transition_to(RowState::Active, now);
            return;
        }
        // Didn't resume. Still record the fresh read (an `Unusable`
        // reason can change shape between rereads, e.g. EmptyValue ->
        // UnparseableJson, even while staying not-yet-usable) but don't
        // touch `Paused`/`CredentialDead`'s own state — no transition was
        // specified for "still not usable" there.
        if let CredentialState::Unusable(reason) = &fresh.credential {
            if matches!(self.state, RowState::Unusable(_)) {
                self.state = RowState::Unusable(*reason);
            }
        }
        self.discovered = fresh;
    }

    /// Records a successful `fetch()` + `parse()`. Only ever called from
    /// `Active` (the normal cadence) or `EntitlementMissing` (its own real
    /// `fetch()` retry) — `tick` is the only caller and never calls
    /// `fetch()` from any other state.
    pub fn record_fetch_success(&mut self, windows: HashMap<WindowKind, QuotaWindow>, now: DateTime<Utc>) {
        debug_assert!(
            matches!(self.state, RowState::Active | RowState::EntitlementMissing { .. }),
            "record_fetch_success called from a state fetch() is never invoked from: {:?}",
            self.state
        );
        self.last_attempt_at = Some(now);
        self.last_success_at = Some(now);
        self.consecutive_failures = 0;
        self.windows = windows;
        self.transition_to(RowState::Active, now);
    }

    /// Records a failed `fetch()` (or a `ParseError`, already promoted to
    /// `FetchError::Failed` by the caller — design §6: "any ParseError ...
    /// maps to FetchError::Failed"). Each `FetchError` variant drives a
    /// different transition per the Scheduler contract; only
    /// `RateLimited`/`Failed` count toward the exponential backoff ladder.
    /// `TokenExpired`/`CredentialDead`/`EntitlementMissing` are mode
    /// changes, not retry scheduling, so they reset the failure counter
    /// rather than feeding it.
    pub fn record_fetch_failure(&mut self, error: FetchError, now: DateTime<Utc>) {
        self.last_attempt_at = Some(now);
        match error {
            FetchError::TokenExpired => {
                self.consecutive_failures = 0;
                self.transition_to(RowState::Paused { since: now }, now);
            }
            FetchError::CredentialDead => {
                self.consecutive_failures = 0;
                self.transition_to(RowState::CredentialDead { since: now }, now);
            }
            FetchError::EntitlementMissing => {
                if !matches!(self.state, RowState::EntitlementMissing { .. }) {
                    self.consecutive_failures = 0;
                    self.transition_to(RowState::EntitlementMissing { since: now }, now);
                }
                // Already there: stays on its own fixed
                // ENTITLEMENT_RECHECK_INTERVAL cadence, no backoff
                // counter involved.
            }
            FetchError::RateLimited | FetchError::Failed(_) => {
                if matches!(self.state, RowState::Active) {
                    self.consecutive_failures += 1;
                }
                // A recheck fetch from `EntitlementMissing` failing with a
                // generic/transport error just waits for the next fixed
                // interval — no backoff ladder applies outside `Active`.
            }
        }
    }

    /// The provider-agnostic row the render layer consumes. Staleness and
    /// the "no data yet" display condition are both derived from
    /// `last_success_at` at read time by the render layer (T06), not
    /// stored here — see the contract's "one line, checked in every
    /// state" rule: this method never substitutes a synthesized timestamp
    /// for `None`.
    pub fn to_account_quota(&self) -> AccountQuota {
        AccountQuota {
            account: self.account.clone(),
            windows: self.windows.clone(),
            state: self.state.clone(),
            last_success_at: self.last_success_at,
        }
    }
}

/// Re-reads one account's current entry from a fresh `discover()` call.
/// `discover()` is a blocking file/keychain read (T01's `Provider` doc:
/// "discover()'s file/db reads go through spawn_blocking at the call
/// site") — this is that call site. Takes `Arc<dyn Provider + Send +
/// Sync>` rather than a borrowed reference so it can be moved into the
/// blocking task.
async fn rediscover_one(
    provider: Arc<dyn Provider + Send + Sync>,
    account_key: String,
) -> Result<Option<DiscoveredAccount>, DiscoverError> {
    tokio::task::spawn_blocking(move || {
        provider
            .discover()
            .map(|accounts| accounts.into_iter().find(|a| a.account_key == account_key))
    })
    .await
    .expect("discover() blocking task panicked")
}

async fn do_fetch(
    provider: &(dyn Provider + Send + Sync),
    state: &mut AccountFetchState,
    now: DateTime<Utc>,
) {
    match provider.fetch(state.discovered_account()).await {
        Ok(raw) => match provider.parse(&raw, now) {
            Ok(snapshot) => state.record_fetch_success(snapshot.windows, now),
            // ParseError counts as FetchError::Failed for backoff purposes
            // (design §6) — promoted here, at the one call site that ever
            // sees a raw ParseError.
            Err(parse_err) => {
                state.record_fetch_failure(FetchError::Failed(FailureCause::Parse(parse_err)), now)
            }
        },
        Err(err) => state.record_fetch_failure(err, now),
    }
}

/// Advances one account's state machine by exactly one tick, if it's due.
/// This is the entire "call discover()/fetch()/parse() async-safely"
/// surface the scheduler owns — everything else lives in
/// [`AccountFetchState`]'s pure methods above.
pub async fn tick(provider: Arc<dyn Provider + Send + Sync>, state: &mut AccountFetchState, now: DateTime<Utc>) {
    if !state.is_due(now) {
        return;
    }
    match state.state() {
        RowState::Active => {
            let account_key = state.account.account_key.clone();
            match rediscover_one(Arc::clone(&provider), account_key).await {
                Ok(Some(fresh)) => {
                    if state.apply_active_tick_discovery(fresh, now) {
                        do_fetch(provider.as_ref(), state, now).await;
                    }
                }
                // The account vanished from a later discover() call
                // entirely. Not covered by the contract (full
                // account-discovery — finding or losing an account — runs
                // at startup only; this recheck only re-reads one already-
                // known account's credential). Conservative choice: leave
                // `state` untouched rather than guess a transition, but
                // still record the attempt so this doesn't retry every
                // tick indefinitely.
                Ok(None) => state.mark_attempt_without_transition(now),
                // The credential store itself failed to open/read on this
                // recheck (e.g. transient lock contention) — treated like
                // any other transient failure so a flaky store doesn't
                // wedge the row, rather than silently doing nothing.
                Err(_store_unreadable) => {
                    state.record_fetch_failure(
                        FetchError::Failed(FailureCause::Transport(
                            "credential store unreadable during proactive expiry recheck".to_string(),
                        )),
                        now,
                    );
                }
            }
        }
        RowState::EntitlementMissing { .. } => {
            do_fetch(provider.as_ref(), state, now).await;
        }
        RowState::Paused { .. } | RowState::CredentialDead { .. } | RowState::Unusable(_) => {
            let account_key = state.account.account_key.clone();
            match rediscover_one(Arc::clone(&provider), account_key).await {
                Ok(Some(fresh)) => state.apply_recheck_discovery(fresh, now),
                Ok(None) => state.mark_attempt_without_transition(now),
                Err(_store_unreadable) => state.mark_attempt_without_transition(now),
            }
        }
    }
}

/// Holds every registered provider and drives every account it discovers.
/// Provider *registration* (constructing the concrete `ClaudeProvider`,
/// `CodexProvider`, etc. and handing them here) is a later task's job —
/// this type only ever sees `Provider` generically.
pub struct Scheduler {
    providers: Vec<Arc<dyn Provider + Send + Sync>>,
}

impl Scheduler {
    pub fn new(providers: Vec<Arc<dyn Provider + Send + Sync>>) -> Self {
        Self { providers }
    }

    /// The full `discover()` pass across every registered provider — runs
    /// once, at startup, per design §6's "Account lifecycle" rule (finding
    /// a brand-new account only happens here; an account added or removed
    /// mid-session isn't noticed until the next restart). One provider's
    /// unreadable credential store doesn't stop another's discovery.
    pub async fn discover_all(&self, now: DateTime<Utc>) -> Vec<AccountFetchState> {
        let mut states = Vec::new();
        for provider in &self.providers {
            let provider_id = provider.provider_id();
            let provider = Arc::clone(provider);
            let discovered = tokio::task::spawn_blocking(move || provider.discover())
                .await
                .expect("discover() blocking task panicked");
            let discovered = match discovered {
                Ok(accounts) => accounts,
                Err(_) => continue,
            };
            for da in discovered {
                let account = Account {
                    provider_id,
                    account_key: da.account_key.clone(),
                    label: da.label.clone(),
                };
                states.push(AccountFetchState::new(account, da, now));
            }
        }
        states
    }

    /// Spawns the background loop driving every account's independent
    /// timer forever, publishing the current `Vec<AccountQuota>` snapshot
    /// on the returned channel after each pass. Five accounts today (per
    /// the contract's scale note) is comfortably cheap to drive from one
    /// task iterating in a loop rather than one task per account; the
    /// per-account *state* independence R12.1 asks for lives in
    /// `AccountFetchState`, not in how many OS tasks are running.
    pub fn spawn(self, states: Vec<AccountFetchState>) -> watch::Receiver<Vec<AccountQuota>> {
        let initial = states.iter().map(AccountFetchState::to_account_quota).collect();
        let (tx, rx) = watch::channel(initial);
        let providers_by_id: HashMap<&'static str, Arc<dyn Provider + Send + Sync>> = self
            .providers
            .iter()
            .map(|p| (p.provider_id(), Arc::clone(p)))
            .collect();
        tokio::spawn(run_loop(states, providers_by_id, tx));
        rx
    }
}

async fn run_loop(
    mut states: Vec<AccountFetchState>,
    providers: HashMap<&'static str, Arc<dyn Provider + Send + Sync>>,
    tx: watch::Sender<Vec<AccountQuota>>,
) {
    loop {
        let now = Utc::now();
        for state in states.iter_mut() {
            if state.is_due(now) {
                if let Some(provider) = providers.get(state.account.provider_id) {
                    tick(Arc::clone(provider), state, now).await;
                }
            }
        }
        if tx
            .send(states.iter().map(AccountFetchState::to_account_quota).collect())
            .is_err()
        {
            return; // no receiver left; nothing left to publish to.
        }
        let now = Utc::now();
        let next_due = states
            .iter()
            .map(AccountFetchState::next_due_at)
            .min()
            .unwrap_or(now + POLL_INTERVAL);
        let wait = (next_due - now).max(ChronoDuration::zero());
        tokio::time::sleep(wait.to_std().unwrap_or(std::time::Duration::ZERO)).await;
    }
}
