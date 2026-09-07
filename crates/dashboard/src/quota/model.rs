//! Provider-agnostic quota model — the shapes the scheduler and render
//! layer share once a provider's own JSON has been parsed away. Nothing
//! here knows about HTTP, credential stores, or any provider's wire
//! format; see `quota/provider.rs` for the boundary that produces these
//! from raw bytes. Design: `tasks/2026-09-06-dashboard-native-quota.design.md`
//! §3 (layer stack) and §6 (Render layer / Scheduler contracts).

use std::borrow::Cow;
use std::collections::HashMap;

use chrono::{DateTime, Utc};

use crate::quota::provider::UnusableReason;

/// A usage window's kind. `Session`/`Weekly` are the two kinds the render
/// layer selects between today. Everything else — Claude's
/// `seven_day_sonnet`, its Fable `weekly_scoped` entry, OpenCode Go's
/// `monthly`, a Codex slot whose duration matches neither 18000 nor
/// 604800 — is retained under `Other`, never dropped at parse time (R3
/// amendment), so a later render change needing one of them touches only
/// the renderer.
///
/// **Never disambiguate by array/slot position** (design §6,
/// duration-not-slot rule). The corrected invariant, found before any
/// provider was wired in: duration alone is not a safe key, because
/// Claude's `seven_day` (Weekly), `seven_day_sonnet`, and its Fable
/// `weekly_scoped` entry all declare `period_seconds = 604800` — a map
/// keyed purely by duration collides on those three and silently drops
/// two, the exact dropped-window failure R3 exists to prevent, arriving
/// through the key type. So: a provider that names its windows directly
/// (Claude, OpenCode Go) disambiguates `Other` by that field name
/// (`WindowKey::Named`); duration-only classification
/// (`WindowKey::Duration`) is reserved for a provider whose slot carries
/// no name at all (Codex's `primary_window`/`secondary_window`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum WindowKind {
    Session,
    Weekly,
    Other(WindowKey),
}

/// How an `Other` window is keyed, so two different "other" windows on the
/// same account never collide under one map entry.
///
/// `Named` holds `Cow<'static, str>`, not `&'static str`: every window
/// name this port knows about today happens to be a literal
/// (`"seven_day_sonnet"`, `"weekly_scoped"`, `"monthly"`), but `parse()`
/// must retain every window the API returns (R3 amendment) — including one
/// this code has never seen before (Claude ships `seven_day_haiku` next
/// month, say). A field name read off the wire at runtime can't be
/// borrowed as `'static`; `&'static str` would force that case to be
/// dropped or misclassified, the exact failure class the `WindowKind`
/// rework exists to close. Standing rule for this module going forward:
/// any field here that holds a name derived from parsed data is
/// owned/`Cow`, never `&'static str` — reserve `&'static str` for a value
/// the *code* names (a provider id, a hardcoded field-name literal used to
/// report a missing/unexpected field), never one the wire supplies.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum WindowKey {
    /// The provider's own field/window name — Claude's `"seven_day_sonnet"`
    /// or its Fable `"weekly_scoped"`, OpenCode Go's `"monthly"`, or any
    /// other name a response happens to carry that this port has no
    /// compile-time literal for.
    Named(Cow<'static, str>),
    /// Codex only: an anonymous (`primary_window`/`secondary_window`) slot
    /// whose duration is present but isn't 18000 or 604800 — there is no
    /// name to key by, so the declared duration itself is the key. Never
    /// used for a provider that names its windows.
    Duration(u64),
}

/// One usage window for one account (`used_percent`, `resets_at`,
/// `period_seconds`, `status`) — the same shape regardless of which provider
/// or which `WindowKind` produced it (R3 amendment: one `QuotaWindow` shape
/// serves every provider).
#[derive(Debug, Clone, PartialEq)]
pub struct QuotaWindow {
    pub used_percent: f32,
    /// `None` when the provider's reset value didn't parse (or, for
    /// Codex's relative `reset_after_seconds`, was never resolved) — the
    /// window itself is still shown, just without a countdown.
    pub resets_at: Option<DateTime<Utc>>,
    /// The window's declared length in seconds, as reported by the API.
    /// `u64`, matching `WindowKey::Duration` — a duration is never
    /// negative, so this avoids a cast at every duration-classification
    /// site in a provider's `parse()`.
    pub period_seconds: u64,
    /// Provider-reported availability. Providers without a status use
    /// `Available`; the renderer can still derive blocked state from a full
    /// or ended window.
    pub status: QuotaWindowStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum QuotaWindowStatus {
    #[default]
    Available,
    RateLimited,
}

/// One row's identity: which provider, which account under it, and its
/// display label. Distinct from `DiscoveredAccount`
/// (`quota/provider.rs`), which also carries a credential — `Account` is
/// the provider-agnostic identity that survives into the render layer
/// after the credential has done its job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    /// `"claude"` | `"codex"` | `"opencode-go"` — see `Provider::provider_id`.
    pub provider_id: &'static str,
    /// Identity within a provider — `chatgpt_account_id` for Codex, a
    /// fixed constant for a single-account provider (Claude, OpenCode Go).
    pub account_key: String,
    /// `None` falls back to the provider name (single-account provider) or
    /// `account_key` (multi-account provider with no db-sourced label) at
    /// render time — see the render layer's label-fallback rule (design §6).
    pub label: Option<String>,
}

/// The scheduler's own states for a row, exported alongside its data so
/// the render layer can pick the right glyph without knowing anything
/// about fetch/backoff/credential mechanics. Four distinct non-`Active`
/// states, four distinct glyphs — each answers a different question about
/// the row (design §6, Scheduler contract): `Paused` ("agent will fix
/// it"), `CredentialDead` ("needs a manual re-issue, nothing will fix
/// it"), `Unusable` ("this account's credential record itself is
/// broken"), `EntitlementMissing` ("the key is fine, the account needs a
/// subscription"). "No data yet" (no successful fetch since the account
/// was discovered) is *not* a sixth variant here — it's derived from
/// `AccountQuota::last_success_at` being `None` while `state` is `Active`,
/// since it isn't a scheduling condition, just the absence of a fetch so
/// far.
#[derive(Debug, Clone, PartialEq)]
pub enum RowState {
    Active,
    /// A working credential stopped working (401/403, or a proactive
    /// expiry-margin check) — an agent action (the owning CLI refreshing
    /// its token) may still clear this. Not named "Expired": that name
    /// invites a future engineer to add a refresh path, which R5 forbids.
    Paused {
        since: DateTime<Utc>,
    },
    /// The credential is provably unrecoverable by any automated means
    /// (today: a static API key rejected by the server, 401 with no
    /// refresh path). No agent action clears this — the row is expected
    /// to sit here until a human replaces the credential by hand.
    CredentialDead {
        since: DateTime<Utc>,
    },
    /// `discover()` found a credential-shaped row that never yielded a
    /// usable secret (empty value, unparseable JSON) — never reaches
    /// `Active`, distinct from `Paused` ("this had a working credential
    /// and doesn't right now").
    Unusable(UnusableReason),
    /// The credential is valid but the account itself lacks the
    /// entitlement the endpoint requires (today: OpenCode Go's `403
    /// EntitlementError`). Recovered by a real `fetch()` retry on its own
    /// recheck cadence, not by re-reading a local credential — the key
    /// never changes when the entitlement is granted.
    EntitlementMissing {
        since: DateTime<Utc>,
    },
}

/// The provider-agnostic type the render layer consumes — `Vec<AccountQuota>`
/// per §3. Its window map is keyed by `WindowKind`, so a provider returning a
/// window it didn't before needs no renderer change.
#[derive(Debug, Clone, PartialEq)]
pub struct AccountQuota {
    pub account: Account,
    pub windows: HashMap<WindowKind, QuotaWindow>,
    pub state: RowState,
    /// `None` means no successful `fetch()`+`parse()` has completed yet for
    /// this account ("no data yet") — distinct from stale, which implies
    /// "was fresh once." Staleness (R13) is computed from this field,
    /// independent of `state`: a row can be `Paused` and stale at the same
    /// time; `Paused` owns the fixed-position glyph, stale dimming applies
    /// independently on top.
    pub last_success_at: Option<DateTime<Utc>>,
}
