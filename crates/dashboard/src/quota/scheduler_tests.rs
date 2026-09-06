//! Unit tests for the scheduler state machine — see `scheduler.rs`'s module
//! doc comment for the split between the pure `AccountFetchState` methods
//! (tested directly, no runtime) and `tick`'s async I/O shim (tested with
//! `FakeProvider`, a local test double — never a concrete provider type).
//!
//! `use super::*` pulls in every item `scheduler.rs` itself imports,
//! including its private `use` bindings (`CredentialState`,
//! `DiscoveredAccount`, `FetchError`, ...) — this test module is a
//! descendant of `scheduler`, so Rust's privacy rules let it see them, the
//! same pattern `provider.rs`'s own `mod tests` already uses.

use super::*;
use std::collections::VecDeque;
use std::sync::Mutex;

use async_trait::async_trait;
use chrono::TimeZone;

use crate::quota::provider::{BearerToken, Credential, ParseError, QuotaSnapshot, RawResponse, UnusableReason};

fn now0() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap()
}

fn account(key: &str) -> Account {
    Account {
        provider_id: "fake",
        account_key: key.to_string(),
        label: None,
    }
}

fn usable(key: &str, expires_at: Option<DateTime<Utc>>) -> DiscoveredAccount {
    DiscoveredAccount {
        account_key: key.to_string(),
        label: None,
        credential: CredentialState::Usable(Credential::new(BearerToken::new("tok".to_string()), expires_at)),
    }
}

fn usable_with_token(key: &str, token: &str, expires_at: Option<DateTime<Utc>>) -> DiscoveredAccount {
    DiscoveredAccount {
        account_key: key.to_string(),
        label: None,
        credential: CredentialState::Usable(Credential::new(BearerToken::new(token.to_string()), expires_at)),
    }
}

fn unusable(key: &str, reason: UnusableReason) -> DiscoveredAccount {
    DiscoveredAccount {
        account_key: key.to_string(),
        label: None,
        credential: CredentialState::Unusable(reason),
    }
}

// ---- FakeProvider: a scripted test double, not a concrete provider type. ----

type ParseOutcomeFn = fn() -> Result<QuotaSnapshot, ParseError>;

struct FakeProvider {
    id: &'static str,
    discover_calls: Mutex<u32>,
    discover_script: Mutex<VecDeque<Vec<DiscoveredAccount>>>,
    fetch_calls: Mutex<u32>,
    fetch_script: Mutex<VecDeque<FetchOutcome>>,
    parse_script: Mutex<VecDeque<ParseOutcomeFn>>,
}

enum FetchOutcome {
    Success,
    Error(fn() -> FetchError),
}

impl FakeProvider {
    fn new(id: &'static str) -> Self {
        Self {
            id,
            discover_calls: Mutex::new(0),
            discover_script: Mutex::new(VecDeque::new()),
            fetch_calls: Mutex::new(0),
            fetch_script: Mutex::new(VecDeque::new()),
            parse_script: Mutex::new(VecDeque::new()),
        }
    }

    fn push_discover(&self, accounts: Vec<DiscoveredAccount>) {
        self.discover_script.lock().unwrap().push_back(accounts);
    }

    fn push_fetch_success(&self) {
        self.fetch_script.lock().unwrap().push_back(FetchOutcome::Success);
    }

    fn push_fetch_error(&self, f: fn() -> FetchError) {
        self.fetch_script.lock().unwrap().push_back(FetchOutcome::Error(f));
    }

    fn discover_call_count(&self) -> u32 {
        *self.discover_calls.lock().unwrap()
    }

    fn fetch_call_count(&self) -> u32 {
        *self.fetch_calls.lock().unwrap()
    }
}

#[async_trait]
impl Provider for FakeProvider {
    fn provider_id(&self) -> &'static str {
        self.id
    }

    fn discover(&self) -> Result<Vec<DiscoveredAccount>, DiscoverError> {
        *self.discover_calls.lock().unwrap() += 1;
        Ok(self
            .discover_script
            .lock()
            .unwrap()
            .pop_front()
            .expect("discover() called more times than the test scripted"))
    }

    async fn fetch(&self, _account: &DiscoveredAccount) -> Result<RawResponse, FetchError> {
        *self.fetch_calls.lock().unwrap() += 1;
        match self
            .fetch_script
            .lock()
            .unwrap()
            .pop_front()
            .expect("fetch() called more times than the test scripted — Unusable/Paused/CredentialDead must never reach this")
        {
            FetchOutcome::Success => Ok(RawResponse {
                status: 200,
                body: "{}".to_string(),
            }),
            FetchOutcome::Error(f) => Err(f()),
        }
    }

    fn parse(&self, _response: &RawResponse, _now: DateTime<Utc>) -> Result<QuotaSnapshot, ParseError> {
        match self.parse_script.lock().unwrap().pop_front() {
            Some(f) => f(),
            None => Ok(QuotaSnapshot::default()),
        }
    }
}

// ================= retry_delay =================

#[test]
fn retry_delay_ladder_matches_design_section_6() {
    // design §6: "30s, 1m, 2m, 4m, 8m, 8m, ..." for consecutive_failures = 1..6.
    let expected_seconds = [30, 60, 120, 240, 480, 480];
    for (i, secs) in expected_seconds.iter().enumerate() {
        let n = (i + 1) as u32;
        assert_eq!(
            retry_delay(n),
            ChronoDuration::seconds(*secs),
            "retry_delay({n}) should be {secs}s"
        );
    }
}

#[test]
#[should_panic(expected = "retry_delay is only defined for consecutive_failures >= 1")]
fn retry_delay_zero_is_undefined() {
    let _ = retry_delay(0);
}

// ================= the corrected stale-vs-backoff arithmetic =================

/// The one property design §6 calls out as previously wrong: a row cannot
/// go stale before the 4th consecutive failed fetch. Drives the real
/// `AccountFetchState`/`record_fetch_failure`/`next_due_at` machinery
/// through four failures and checks the cumulative elapsed time against
/// `STALE_THRESHOLD` at each step — not a hand-rolled restatement of the
/// formula.
#[test]
fn cannot_go_stale_before_fourth_consecutive_failure() {
    let t0 = now0();
    let mut state = AccountFetchState::new(account("acct"), usable("acct", None), t0);
    assert!(matches!(state.state(), RowState::Active));

    // Establish a successful baseline at t0.
    state.record_fetch_success(HashMap::new(), t0);
    assert_eq!(state.next_due_at(), t0 + POLL_INTERVAL);

    // design §6: "cumulative elapsed time since the last success after k
    // consecutive failures is POLL_INTERVAL + 30s + 1m + 2m + ...: 5.5 min,
    // 6.5 min, 8.5 min, 12.5 min for k = 1..4." That elapsed figure is the
    // time of the *next scheduled attempt* after the k-th failure (i.e.
    // `next_due_at()` read right after recording failure k) — the upper
    // bound of the interval consecutive_failures==k holds for — not the
    // time of the k-th failed attempt itself. Only the k=4 value exceeds
    // STALE_THRESHOLD (10 min), meaning the row's elapsed time can only
    // cross the stale threshold while sitting at 4 consecutive failures,
    // never earlier.
    let expected_minutes = [5.5, 6.5, 8.5, 12.5];
    for (i, expected_min) in expected_minutes.iter().enumerate() {
        let k = i + 1;
        let attempt_at = state.next_due_at();
        state.record_fetch_failure(FetchError::RateLimited, attempt_at);

        let elapsed_to_next = state.next_due_at() - state.last_success_at().expect("success recorded above");
        let elapsed_minutes = elapsed_to_next.num_milliseconds() as f64 / 60_000.0;
        assert!(
            (elapsed_minutes - expected_min).abs() < 1e-9,
            "k={k}: elapsed-to-next-attempt {elapsed_minutes}min, expected {expected_min}min"
        );

        let is_stale = elapsed_to_next > STALE_THRESHOLD;
        if k < 4 {
            assert!(
                !is_stale,
                "k={k}: must not go stale before the next attempt fires (elapsed {elapsed_minutes}min)"
            );
        } else {
            assert!(
                is_stale,
                "k={k}: must go stale before the 5th attempt fires (elapsed {elapsed_minutes}min)"
            );
        }
    }
}

#[test]
fn success_resets_consecutive_failures_and_cadence() {
    let t0 = now0();
    let mut state = AccountFetchState::new(account("acct"), usable("acct", None), t0);
    state.record_fetch_success(HashMap::new(), t0);

    let t1 = state.next_due_at();
    state.record_fetch_failure(FetchError::RateLimited, t1);
    let t2 = state.next_due_at();
    state.record_fetch_failure(FetchError::RateLimited, t2);
    // Backing off, not on the steady cadence.
    assert_eq!(state.next_due_at(), t2 + retry_delay(2));

    // A success resets the ladder back to the steady POLL_INTERVAL cadence
    // measured from the success, not from the last failed attempt.
    let t3 = state.next_due_at();
    state.record_fetch_success(HashMap::new(), t3);
    assert_eq!(state.next_due_at(), t3 + POLL_INTERVAL);
}

// ================= startup / "no data yet" cross-state consequence =================

#[test]
fn new_active_account_with_no_prior_attempt_is_due_immediately() {
    let t0 = now0();
    let state = AccountFetchState::new(account("acct"), usable("acct", None), t0);
    assert!(state.is_due(t0));
}

#[test]
fn already_expired_credential_at_startup_pauses_before_any_fetch_with_no_success_recorded() {
    let t0 = now0();
    let already_expired = usable("acct", Some(t0 - ChronoDuration::minutes(1)));
    let state = AccountFetchState::new(account("acct"), already_expired, t0);

    assert!(matches!(state.state(), RowState::Paused { since } if *since == t0));
    // The cross-state consequence the contract calls out: last_success_at
    // is None here too, not just while Active, and must not be treated as
    // "infinitely old."
    assert_eq!(state.last_success_at(), None);
    let quota = state.to_account_quota();
    assert_eq!(quota.last_success_at, None);
    assert!(matches!(quota.state, RowState::Paused { .. }));
}

#[test]
fn credential_inside_expiry_margin_at_startup_also_pauses() {
    let t0 = now0();
    let almost_expired = usable("acct", Some(t0 + EXPIRY_MARGIN - ChronoDuration::seconds(1)));
    let state = AccountFetchState::new(account("acct"), almost_expired, t0);
    assert!(matches!(state.state(), RowState::Paused { .. }));
}

#[test]
fn credential_safely_outside_margin_at_startup_stays_active() {
    let t0 = now0();
    let safe = usable("acct", Some(t0 + EXPIRY_MARGIN + ChronoDuration::seconds(1)));
    let state = AccountFetchState::new(account("acct"), safe, t0);
    assert!(matches!(state.state(), RowState::Active));
}

// ================= independence across accounts (R12.1) =================

#[test]
fn two_accounts_under_same_provider_have_independent_backoff() {
    let t0 = now0();
    let mut a = AccountFetchState::new(account("a"), usable("a", None), t0);
    let b = AccountFetchState::new(account("b"), usable("b", None), t0);

    a.record_fetch_failure(FetchError::RateLimited, t0);
    assert_eq!(a.next_due_at(), t0 + retry_delay(1));
    // b was never touched — still due immediately, no shared counter.
    assert!(b.is_due(t0));
}

// ================= tick()-level behavior: Paused / TokenExpired =================

#[tokio::test]
async fn token_expired_pauses_and_resumes_on_differing_credential_without_fetch_while_paused() {
    let t0 = now0();
    let far_expiry = t0 + ChronoDuration::hours(6);
    let mut state = AccountFetchState::new(account("acct"), usable("acct", Some(far_expiry)), t0);

    let provider = Arc::new(FakeProvider::new("fake"));

    // Tick 1: proactive check re-reads the same still-valid credential, so
    // fetch() proceeds — and fails with a 401-style TokenExpired.
    provider.push_discover(vec![usable("acct", Some(far_expiry))]);
    provider.push_fetch_error(|| FetchError::TokenExpired);
    tick(provider.clone(), &mut state, t0).await;
    assert!(matches!(state.state(), RowState::Paused { .. }));
    assert_eq!(provider.fetch_call_count(), 1);

    // Tick 2: Paused recheck, one POLL_INTERVAL later. discover() reports
    // the SAME dead-looking credential — stays Paused, and crucially never
    // calls fetch() again.
    let t1 = state.next_due_at();
    assert_eq!(t1, t0 + POLL_INTERVAL, "Paused recheck cadence must be POLL_INTERVAL");
    provider.push_discover(vec![usable("acct", Some(far_expiry))]);
    tick(provider.clone(), &mut state, t1).await;
    assert!(matches!(state.state(), RowState::Paused { .. }));
    assert_eq!(provider.fetch_call_count(), 1, "Paused must never call fetch()");

    // Tick 3: the owning CLI refreshed the token — a differing credential
    // (later expiry) — resumes to Active via the discover()-only recheck,
    // not a fetch.
    let t2 = state.next_due_at();
    assert_eq!(t2, t1 + POLL_INTERVAL);
    provider.push_discover(vec![usable("acct", Some(t2 + ChronoDuration::hours(6)))]);
    tick(provider.clone(), &mut state, t2).await;
    assert!(matches!(state.state(), RowState::Active));
    assert_eq!(
        provider.fetch_call_count(),
        1,
        "resuming from Paused is itself a discover()-only recheck, not a fetch"
    );
}

#[tokio::test]
async fn proactive_expiry_is_rechecked_every_tick_not_only_at_startup() {
    let t0 = now0();
    let far_expiry = t0 + ChronoDuration::hours(6);
    let mut state = AccountFetchState::new(account("acct"), usable("acct", Some(far_expiry)), t0);
    assert!(matches!(state.state(), RowState::Active));

    let provider = Arc::new(FakeProvider::new("fake"));

    // Tick 1: still far from expiry — fetch proceeds and succeeds.
    provider.push_discover(vec![usable("acct", Some(far_expiry))]);
    provider.push_fetch_success();
    tick(provider.clone(), &mut state, t0).await;
    assert!(matches!(state.state(), RowState::Active));
    assert_eq!(provider.fetch_call_count(), 1);

    // Tick 2, one POLL_INTERVAL later: mid-session the owning CLI refreshed
    // to a token that is now inside EXPIRY_MARGIN of expiring. This is the
    // "not once at startup" property — the scheduler must catch this on
    // THIS tick's own discover() re-read.
    let t1 = state.next_due_at();
    let near_expiry = t1 + EXPIRY_MARGIN - ChronoDuration::seconds(1);
    provider.push_discover(vec![usable("acct", Some(near_expiry))]);
    tick(provider.clone(), &mut state, t1).await;
    assert!(
        matches!(state.state(), RowState::Paused { .. }),
        "a credential that drifted inside EXPIRY_MARGIN between ticks must pause"
    );
    assert_eq!(
        provider.fetch_call_count(),
        1,
        "a margin hit must skip fetch() entirely, not call it and then fail"
    );
}

// ================= Unusable =================

#[tokio::test]
async fn unusable_never_calls_fetch_across_many_ticks_and_resumes_when_discover_reports_usable() {
    let t0 = now0();
    let mut state = AccountFetchState::new(account("acct"), unusable("acct", UnusableReason::EmptyValue), t0);
    assert!(matches!(state.state(), RowState::Unusable(UnusableReason::EmptyValue)));

    let provider = Arc::new(FakeProvider::new("fake"));

    // Unusable's first recheck is due at entered_state_at + POLL_INTERVAL,
    // not immediately at t0 — discover() was just run to produce this very
    // state, so re-running it again at the same instant would be pointless
    // (same rule Paused/CredentialDead's recheck cadence follows).
    let mut t = state.next_due_at();
    for _ in 0..3 {
        provider.push_discover(vec![unusable("acct", UnusableReason::EmptyValue)]);
        tick(provider.clone(), &mut state, t).await;
        assert!(matches!(state.state(), RowState::Unusable(_)));
        t = state.next_due_at();
    }
    assert_eq!(provider.fetch_call_count(), 0, "Unusable must never call fetch()");

    // The credential-shaped row finally yields a usable secret (e.g.
    // opencode's login flow finished writing it).
    provider.push_discover(vec![usable("acct", None)]);
    tick(provider.clone(), &mut state, t).await;
    assert!(matches!(state.state(), RowState::Active));
    assert_eq!(
        provider.fetch_call_count(),
        0,
        "resuming from Unusable is itself a discover()-only recheck, not a fetch"
    );
}

// ================= CredentialDead: distinct from Paused, same mechanism =================

#[tokio::test]
async fn credential_dead_is_distinct_from_paused_but_uses_the_same_discover_only_recheck() {
    let t0 = now0();
    let far_expiry = t0 + ChronoDuration::hours(6);
    let mut state = AccountFetchState::new(account("acct"), usable("acct", Some(far_expiry)), t0);

    let provider = Arc::new(FakeProvider::new("fake"));
    provider.push_discover(vec![usable("acct", Some(far_expiry))]);
    provider.push_fetch_error(|| FetchError::CredentialDead);
    tick(provider.clone(), &mut state, t0).await;

    assert!(matches!(state.state(), RowState::CredentialDead { .. }));
    assert!(
        !matches!(state.state(), RowState::Paused { .. }),
        "CredentialDead and Paused must be distinct states, not the same variant"
    );

    // Same discover()-only recheck cadence as Paused: no fetch, POLL_INTERVAL later.
    let t1 = state.next_due_at();
    assert_eq!(t1, t0 + POLL_INTERVAL);
    provider.push_discover(vec![usable("acct", Some(far_expiry))]);
    tick(provider.clone(), &mut state, t1).await;
    assert!(matches!(state.state(), RowState::CredentialDead { .. }));
    assert_eq!(provider.fetch_call_count(), 1, "CredentialDead recheck must never call fetch()");
}

// ================= ParseError promoted to FetchError::Failed =================

#[tokio::test]
async fn parse_error_counts_toward_backoff_the_same_as_a_transport_failure() {
    let t0 = now0();
    let mut state = AccountFetchState::new(account("acct"), usable("acct", None), t0);

    let provider = Arc::new(FakeProvider::new("fake"));
    provider.push_discover(vec![usable("acct", None)]);
    provider.push_fetch_success();
    provider
        .parse_script
        .lock()
        .unwrap()
        .push_back(|| Err(ParseError::MissingField("used_percent")));

    tick(provider.clone(), &mut state, t0).await;

    assert!(matches!(state.state(), RowState::Active), "a parse failure backs off, it doesn't change state");
    assert_eq!(
        state.next_due_at(),
        t0 + retry_delay(1),
        "a ParseError must feed the same retry ladder as FetchError::Failed"
    );
}

// ================= EntitlementMissing: its own state, its own real-fetch recheck =================

#[tokio::test]
async fn entitlement_missing_is_distinct_and_recovers_via_real_fetch_not_discover() {
    let t0 = now0();
    let far_expiry = t0 + ChronoDuration::hours(6);
    let mut state = AccountFetchState::new(account("acct"), usable("acct", Some(far_expiry)), t0);

    let provider = Arc::new(FakeProvider::new("fake"));

    // Tick 1: Active -> EntitlementMissing.
    provider.push_discover(vec![usable("acct", Some(far_expiry))]);
    provider.push_fetch_error(|| FetchError::EntitlementMissing);
    tick(provider.clone(), &mut state, t0).await;
    assert!(matches!(state.state(), RowState::EntitlementMissing { since } if *since == t0));

    // Its own cadence: ENTITLEMENT_RECHECK_INTERVAL (30 min), not POLL_INTERVAL (5 min).
    let t1 = state.next_due_at();
    assert_eq!(t1, t0 + ENTITLEMENT_RECHECK_INTERVAL);
    assert_ne!(t1, t0 + POLL_INTERVAL);

    // Tick 2: the recheck is a REAL fetch() retry, not a discover()-only
    // check — unlike Paused/CredentialDead/Unusable's recheck mechanism.
    provider.push_fetch_error(|| FetchError::EntitlementMissing);
    tick(provider.clone(), &mut state, t1).await;
    assert!(matches!(state.state(), RowState::EntitlementMissing { .. }));
    assert_eq!(provider.fetch_call_count(), 2, "EntitlementMissing's recheck must call fetch()");
    assert_eq!(
        provider.discover_call_count(),
        1,
        "EntitlementMissing's recheck must never call discover() — the credential never changes"
    );

    // Tick 3: first success moves straight back to Active, no intermediate state.
    let t2 = state.next_due_at();
    assert_eq!(t2, t1 + ENTITLEMENT_RECHECK_INTERVAL);
    provider.push_fetch_success();
    tick(provider.clone(), &mut state, t2).await;
    assert!(matches!(state.state(), RowState::Active));
}

// ================= RowState stays five variants =================

/// Not a runtime assertion so much as a compile-time one: this match has
/// no wildcard arm, so if a sixth `RowState` variant is ever added
/// upstream, this file fails to compile until this function (and every
/// other exhaustive match in this file) is updated. The calls below just
/// exercise it so it isn't dead code.
fn classify(s: &RowState) -> &'static str {
    match s {
        RowState::Active => "active",
        RowState::Paused { .. } => "paused",
        RowState::CredentialDead { .. } => "credential_dead",
        RowState::Unusable(_) => "unusable",
        RowState::EntitlementMissing { .. } => "entitlement_missing",
    }
}

#[test]
fn row_state_has_exactly_five_variants_each_handled_distinctly() {
    let t0 = now0();
    assert_eq!(classify(&RowState::Active), "active");
    assert_eq!(classify(&RowState::Paused { since: t0 }), "paused");
    assert_eq!(classify(&RowState::CredentialDead { since: t0 }), "credential_dead");
    assert_eq!(classify(&RowState::Unusable(UnusableReason::EmptyValue)), "unusable");
    assert_eq!(
        classify(&RowState::EntitlementMissing { since: t0 }),
        "entitlement_missing"
    );
}

// ================= Scheduler::discover_all smoke test =================

#[tokio::test]
async fn discover_all_builds_one_independent_state_per_discovered_account() {
    let provider = Arc::new(FakeProvider::new("fake"));
    provider.push_discover(vec![
        usable_with_token("a", "tok-a", None),
        unusable("b", UnusableReason::EmptyValue),
    ]);

    let scheduler = Scheduler::new(vec![provider.clone() as Arc<dyn Provider + Send + Sync>]);
    let t0 = now0();
    let states = scheduler.discover_all(t0).await;

    assert_eq!(states.len(), 2);
    assert_eq!(states[0].account.account_key, "a");
    assert_eq!(states[0].account.provider_id, "fake");
    assert!(matches!(states[0].state(), RowState::Active));
    assert_eq!(states[1].account.account_key, "b");
    assert!(matches!(states[1].state(), RowState::Unusable(_)));
}
