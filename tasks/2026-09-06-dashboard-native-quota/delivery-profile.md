# Delivery Profile — dashboard-native-quota

**Status** — approved · version: 4 (blocking + wording fixes) · approved: Ajeesh (2026-09-07)

**Source facts** — `tasks/2026-09-06-dashboard-native-quota.{requirements,design}.md`.

**Release context** — stage: initial build · users and scale: one user (Ajeesh),
one process, on his own machine, reading his own local credential stores — no
multi-tenant, no network exposure of this feature itself · purpose: replace an
external OpenQuota process with in-dashboard polling, so it's no longer a second
thing to run.

**Supported workflows** — one row per discovered account (Claude, opencode-go,
every OpenAI account opencode has logged in) showing a live session bar by
default, weekly on toggle; each account polls and backs off independently; a
row whose credential is expired/dead/unusable/missing-entitlement is visibly
distinct from a working one and from "no data yet."

**Release bar** —
- **R5, cited construction (design §6, "impossible by construction"):**
  credential reads open files/keychain/db read-only and return owned values
  with no live handle back into the store; no source file under `quota/`
  imports `std::process::Command`; no `Provider` method accepts a new token
  in. The failure this guards against isn't "something writes and corrupts
  auth state" — nothing here writes — it's spawning a CLI that triggers *its
  own* refresh and invalidates a token another process still holds. Both the
  construction and the failure it prevents are non-deferrable.
- **R7, cited construction (design §6, corrected — see `decisions.md`):**
  `UnusableReason` is a closed enum, never built from raw bytes; the
  credential/token-holding type has a hand-written, non-deriving `Debug` AND
  a private inner field (a hand-written `Debug` on a `pub` field is a speed
  bump, not a construction — anything can bypass it via the field directly);
  `DiscoverError`/`FetchError`/`ParseError` never wrap raw response or file
  bytes, only closed enum data or a **structural** summary (a status code; a
  serde error's `line()`/`column()` as their own typed fields — design §6's
  original claim that `serde_json::Error`'s `Display`/`.to_string()` is
  "safe by default" is **refuted**, confirmed empirically: a data-type error
  embeds the offending input value verbatim, a syntax error doesn't. No
  variant anywhere in `quota/` may carry a serde error's `Display` output
  as a `String`. Separately, `FailureCause::Transport(String)` carries
  `reqwest::Error` text, not serde text — it is explicitly deferred,
  see `deferred.md` (today only a URL, never headers or secrets; promotion
  trigger: any provider whose transport error could carry more than a URL).
  `DiscoverError::StoreUnreadable` already carries the closed
  `StoreUnreadableReason` (the `String` form is gone — landed before T03;
  see `decisions.md`, T01 gate 1).
  A finding that any type in the credential chain — not just the leaf token
  type — derives `Debug`/`Serialize` over a raw token field, has a `pub`
  field exposing a secret directly, or carries a stringified serde error, is
  Correct-now.
- **R3, window classification (design §6, `decisions.md` WindowKind fix):**
  `parse()` retains every window the API returns and identifies each by
  declared duration or provider field name (`WindowKey::Named`/`Duration`),
  never by array/slot position — with one narrow exception: Codex may fall
  back to slot position (primary → Session, secondary → Weekly) only when
  `limit_window_seconds` is absent. A present-but-unrecognized duration must
  stay `Other(Duration(...))`, never resolved by slot. A finding that
  same-duration windows collide (e.g. Claude's three 604800s windows), that
  a present-but-unrecognized duration is read as Session/Weekly by slot, or
  that a missing optional window fails the whole snapshot, is Correct-now.
- **R12.1** — per-account backoff isolation (Codex's two accounts never share
  a bucket) must hold. Opencode credential rules are part of this bar:
  `refresh` is never deserialized into memory; per account-kind the db wins
  over `auth.json`; a label-less non-solo account falls back to its
  `account_key`, never a blank label.
- **R13.1, corrected property (design §6):** retries follow their own ladder
  — `RETRY_BASE_DELAY` (30s) doubling to `BACKOFF_CEILING` (8min), separate
  from `POLL_INTERVAL` — giving cumulative time-since-last-success of
  5.5 / 6.5 / 8.5 / 12.5 minutes at k = 1..4 consecutive failures; a row
  cannot go stale (`STALE_THRESHOLD` = 10min) before the 4th consecutive
  failure. (The naive `POLL_INTERVAL + BACKOFF_CEILING` vs `STALE_THRESHOLD`
  comparison design §6 opens with is the diagnosis of the bug an earlier
  draft had — checking *that* quantity is checking the refuted version.)
- **Row states, checkable count:** the four non-Active failure states
  (Paused, CredentialDead, Unusable, EntitlementMissing) render as four
  mutually distinct fixed-position glyphs. Active and NoDataYet are not
  glyph states — NoDataYet is an empty bar with no glyph, distinct from a
  dimmed/stale Active row and from any of the four failure glyphs.
  `last_success_at=None` is never treated as stale in any `RowState`
  (Active, Paused, CredentialDead, Unusable, EntitlementMissing — see
  `decisions.md`), and whenever it is `None` the row also suppresses both
  the countdown and the used-percent number, in every `RowState`. `EntitlementMissing`
  recovers by slow `fetch()` on `ENTITLEMENT_RECHECK_INTERVAL`, not by the
  `discover()`-only loop Paused/CredentialDead use; wiring it to the wrong
  recheck is Correct-now.
- **R10.1, split:** the *existence* of a redundant weekly-mode signal beyond
  the per-row label swap is release bar (design §9 requires some second
  signal to exist); its exact wording is cosmetic (§9 explicitly defers
  phrasing to implementation).
- **`Provider::fetch`/`parse` serialization** (design §6 EXPECTS: the
  scheduler never calls them concurrently for the same account) is a
  single-process correctness invariant, not a scale concern — a finding
  that the scheduler doesn't actually serialize is Correct-now, never
  Reject under the multi-user/scale exclusion below.

**Assumption-invalidation posture** — design §7 assumptions with a stated
fallback proceed on that fallback with no profile amendment (e.g., the JWT
`exp`-claim assumption — since resolved as moot; see `decisions.md`, the
opencode credential already carries a plain `expires` field). An assumption
observed false *with no stated design fallback* (e.g., Codex's two accounts
turning out to share a rate-limit bucket after all) comes back to Ajeesh as
an amendment before proceeding, logged in `decisions.md`.

**Deferral posture** — `fable`/`monthly` window: out of UI scope, explicit
trigger already stated in the requirements doc (not this run's decision to
revisit). Provider #4 (Copilot/etc.): not built, only required to be cheap
later (design §8's change test) — a reviewer finding the trait boundary
slightly awkward for a hypothetical future provider is a known issue, not a
blocker, absent a concrete fourth provider. Rendering/cosmetic polish beyond
design §6's stated rules: known issue, fixable post-ship — this is a personal
CLI tool, not a shipped product with other users, so a rough edge in spacing or
color is recoverable, not release-blocking. Background full-rescan for
mid-session new accounts: explicitly out of scope per design (TUI restart is
the accepted mechanism).

## Finding Disposition

- **Correct now** — any R5/R7 construction gap (except deferred
  `Transport(String)` above; including any `StoreUnreadable` regression to a
  `String` form — the closed-type fix has landed, verify it stayed closed);
  window-classification collisions or slot-position reads outside the stated
  Codex absent-duration exception; `None` treated as stale, or countdown /
  percent shown while `None`, in any state; wrong
  `EntitlementMissing` recheck; opencode `refresh`/precedence/label breaks;
  any of the four non-Active
  glyph states collapsing into another or misfiring, or NoDataYet rendering
  a glyph instead of an empty bar; backoff/stale arithmetic that doesn't
  match design §6's stated numbers; a provider change that isn't isolated to
  its own module (breaks R3/R12).
- **Preserve foundation** — a seam needed so provider #4 stays cheap, without
  building provider #4 now.
- **Defer with trigger** — cosmetic/UX rough edges; anything already named as
  deferred above or tracked in `deferred.md` (`Transport(String)`,
  old-vs-new `QuotaWindow` shadow until M2, `interactions.md` R8 edit).
- **Reject** — hypothetical multi-user/scale concerns (there is no second
  user); alternative architectures already rejected in design §4. Does not
  cover real single-process invariants dressed as scale concerns — see
  `Provider::fetch`/`parse` serialization above.

**Amendment** — material changes (e.g., deciding to build provider #4, or to
turn `fable` on) go back to Ajeesh. Scope/posture changes are logged in
`decisions.md`; already-accepted deferrals with triggers live in
`deferred.md` — do not mix the two.
