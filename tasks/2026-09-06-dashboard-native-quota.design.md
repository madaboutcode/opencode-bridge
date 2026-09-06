# Dashboard native quota — Software design

Source: `tasks/2026-09-06-dashboard-native-quota.requirements.md` (RESOLVED,
advisor-approved for software-design). Port reference:
`~/ws/OpenQuota/src-tauri/src/providers/{claude,codex,opencode}`.
Existing code being replaced: `crates/dashboard/src/quota/{mod,store}.rs`.
Existing rendering rules being kept as-is: `tasks/2026-09-06-dashboard-quota-band.design.md`.

Gate: this doc goes to the advisor before any implementation starts
(requirements doc, "Next Step").

Provenance: §1-5 and the first pass of §6-9 were drafted by a
fact-gathering agent that exceeded its brief; an independent opus review of
that draft found a real arithmetic error in the backoff/stale interaction
plus several requirements-doc items left unaddressed. §6-8 below were then
corrected and are held by the team lead as the accountable author — every
fix was individually verified against the OpenQuota source and the
existing quota-band design doc, not applied by transcription.

## 1. Problem model

**User-visible outcome.** One row per account (Claude, opencode-go, and every
OpenAI account opencode has logged in) showing a live 5h-session bar by
default, toggleable to a weekly bar, fed by the dashboard's own polling of
each provider's usage API — no OpenQuota process, no OpenQuota database.

**Actors.** The dashboard process (poller + renderer). Three external usage
APIs (Anthropic OAuth usage, ChatGPT `wham/usage`, opencode's `zen/go/v1/usage`).
Three credential stores it reads but never writes: Claude's own
(`.credentials.json` + macOS Keychain), opencode's SQLite `credential` table,
opencode's `auth.json`. Three CLIs that own token refresh and are never
touched: `claude`, the OpenAI login inside opencode, and opencode-go's key
(which doesn't refresh — it's a static API key).

**Primary entities.**
- **Account** — one row. Identity = (provider_id, account_key). Carries a
  label, a credential (or the lack of one), and a fetch/backoff state.
- **QuotaWindow** — one usage window (`used_percent`, `resets_at`,
  `period_seconds`) for one account. An account can have several
  (session, weekly, per-model, ...); the API decides how many exist on a
  given day, not the code.
- **Credential** — an access token plus (where knowable) an expiry. Read-only,
  owned, never mutated in place.

**Workflows.** Discover accounts from credential stores → fetch usage per
account on its own cadence → parse the response into windows → render the
selected window (session or weekly) per account, with staleness and
pause/reset-time countdown baked into every row.

**Invariants.**
- Nothing in this feature ever writes a credential store or spawns a CLI
  (R5). This has to be true by construction, not by review discipline — see
  §6, ClaudeProvider/opencode credential contracts.
- A window is identified by its declared duration, never by its position in
  an array (R3 amendment) — this is a Codex-specific rule (see §2) but the
  types make it the only option for every provider.
- One bar, one width, in both session and weekly mode (R10) — the toggle
  swaps which window fills the same cell, it never adds a row.

**External constraints.** Anthropic's endpoint, ChatGPT's `wham/usage`, and
opencode's Go endpoint are all read-only GETs with bearer auth; none of the
three exposes a refresh endpoint this code is allowed to call (R5).

**Non-functional.** Independent per-account cadence and backoff (R12.1).
Stale threshold (10 min, unchanged from the existing quota-band design) must
not be crossed by policy — i.e., by a backoff ceiling chosen without
checking it against that threshold (R13.1).

**Unknowns going in** (resolved below in §7 as explicit assumptions): whether
the OpenAI access token opencode stores is a JWT carrying an `exp` claim
(needed for a proactive expiry check on Codex-via-opencode accounts).

## 2. Discovery memo

**Volatility map.** Three things will change independently and often:
(a) which third-party providers exist (R3 exists exactly because Ajeesh will
add Copilot/Cursor/OpenRouter later); (b) each provider's response shape
(Codex already ships an undocumented `additional_rate_limits`/"spark" array
that isn't in scope today but will be tomorrow); (c) opencode's own storage
layout (the go key living in `auth.json` today, in the db tomorrow — flagged
explicitly in Open Questions). The boundary that has to contain all three is
the same one: one component per provider, one shared-but-separate credential
module for opencode, and a normalized output type the renderer depends on
instead of any provider's raw shape.

**Core vs. shell.** Pure: window classification (duration → kind), label
resolution (R8's rule + the no-db-row fallback), backoff-delay computation,
stale-vs-fresh-vs-paused precedence. Shell: file/keychain/SQLite reads, HTTP
GETs, the tokio scheduler loop. The pure pieces are exactly the pieces the
requirements doc's Open Questions spent the most words pinning down — they
need to be unit-testable with plain JSON fixtures and no network, the same
way OpenQuota's own `mapper.rs` test modules already are (ported almost
verbatim as fixtures).

**Failure domains.** Each account's fetch failing (network, 429, expired
token) must not affect any other account — not just any other provider
(R12), one level down: not any other account under the same provider either
(R12.1, Codex's two accounts). The credential layer failing for one provider
(e.g. opencode's db becomes unreadable) must not stop Claude from fetching.
Blast radius of "add provider #4": one new module plus one registry line;
zero changes to the band renderer, credential code, or scheduler.

**Data lifecycle.** Credential discovered → access token extracted → HTTP
response fetched → response parsed into windows-keyed-by-kind → merged into
the account's live state → rendered. Each arrow is a layer boundary in §3.

**State ownership.** The scheduler owns each account's fetch/backoff/pause
state (mutable, in-process, one writer). Credential reads are stateless pure
reads on every call — nothing caches a token across polls except what the
scheduler explicitly stores for comparison (to detect a renewed token while
paused). The renderer owns nothing; it receives a fresh snapshot and redraws.

## 3. Layer stack

```
Render layer (quota_band.rs, extended)
    -> consumes: Vec<AccountQuota> (normalized, provider-agnostic)
    -> knows nothing about HTTP, credential stores, or provider identity
       beyond a display label and provider glyph

Normalization / Scheduler layer (quota/scheduler.rs, quota/model.rs)
    -> owns per-account cadence, backoff, pause/stale/credential-defect state
    -> exports Vec<AccountQuota> on a watch channel
    -> knows nothing about any provider's JSON shape or credential format

Provider layer (quota/providers/{claude,codex,opencode}/*)
    -> one module per provider implementing the Provider trait
    -> exports discover() / fetch() / parse(), each pure or narrowly-scoped I/O
    -> knows nothing about scheduling, rendering, or other providers

Infrastructure (reqwest, rusqlite, macOS Keychain, file I/O)
    -> raw HTTP, raw SQLite, raw file reads
    -> no domain knowledge at all
```

Each layer absorbs one kind of mess: infrastructure absorbs "how do I read a
file/make a GET request"; the provider layer absorbs "what does this specific
API's JSON look like and where does this specific CLI keep its credential";
the scheduler absorbs "when do I retry, and what does the user see while
this account's token is stale/expired/backed-off"; the renderer absorbs
"how does a window become 13 cells and a colour." None of these is a rename
of the layer below it — each one changes the shape of the data (raw bytes →
typed response → classified windows → per-account display state → cells).

## 4. Candidate decompositions

**Candidate A — Provider trait (ports and adapters), single scheduler.**
One `Provider` trait (`discover`/`fetch`/`parse`, R3's own suggested shape).
One `Account` value type flows through all three stages. A single scheduler
holds a `HashMap<(provider_id, account_key), AccountFetchState>` and drives
every account's timer in one loop. opencode's two-file credential read
lives in a shared module under `providers/opencode/`, used internally by
two distinct providers (`codex`, `opencode-go`).
*Pattern:* hexagonal (provider = adapter, `Provider` trait = port).
*Trade-off:* one shared scheduler data structure to get right, but it's a
plain map and the state machine per entry is small (Active/Paused/stale
flag/backoff counter).

**Candidate B — Ad hoc per-provider functions, central match statement.**
No trait. `fetch_claude()`, `fetch_codex()`, `fetch_opencode_go()` as free
functions; one scheduler `match provider_id { ... }` calls the right one and
reaches into provider-specific result structs directly for rendering.
*Pattern:* none — a growth of the current `store.rs`'s single-function shape.
*Trade-off:* zero ceremony for provider #1-3, but R3 fails on day one of
provider #4: the match statement, and likely the renderer (no shared output
type), both need a new arm. This is exactly the shape R3 was written to rule
out.

**Candidate C — Actor-per-account.** Each discovered account becomes its own
long-lived tokio task owning its own poll loop, backoff, and a broadcast
channel; a "provider" is just a factory that spawns actors.
*Pattern:* actor model.
*Trade-off:* strong isolation (a wedged account literally cannot corrupt
another's state, not even through a shared map), but the isolation problem
this scale actually has (5 accounts, 5-minute cadence, one process) is
already solved by independent entries in one map (Candidate A). N tasks + N
channels to fan in for the renderer is machinery this problem doesn't need;
it's solving for a failure mode (one account's *scheduling logic* corrupting
another's) that a `HashMap<AccountKey, AccountFetchState>` with no shared
mutable window between entries doesn't have in the first place.

**Comparison.**

| | Engineering quality | Simplicity |
|---|---|---|
| A | Adding provider #4 touches one new module + one registry line. Credential/HTTP/parse/schedule/render boundaries all hold under the change test. | One trait, one map, one channel. Proportionate to 3 providers / 5 accounts. |
| B | Fails the change test immediately (R3's own stated failure mode). | Least code today, most code at provider #4. |
| C | Strongest isolation, but isolating a problem that doesn't exist here. | Worse — N tasks, N channels, a fan-in step the renderer didn't need. |

## 5. Recommendation

**Candidate A.** It's the shape R3 already asked for, it satisfies the
change/deletion/testability checks in §9, and it costs one trait plus one
map — no more structure than three providers and five accounts justify.

**What would change my mind:** if a provider turns out to need genuinely
different scheduling semantics (e.g., a provider whose API can only be
polled with a long-lived subscription/websocket, not a periodic GET) rather
than a different response shape — that's a different `fetch()` contract, not
just a different implementation of the same one, and would justify
splitting the scheduler's assumption that "fetch is a periodic GET" out into
its own trait method. Nothing in scope today needs this.

## 6. Component contracts

### `Provider` trait (`quota/provider.rs`)

```rust
trait Provider {
    fn provider_id(&self) -> &'static str;               // "claude" | "codex" | "opencode-go"
    fn discover(&self) -> Result<Vec<DiscoveredAccount>, DiscoverError>;
    fn fetch(&self, account: &DiscoveredAccount) -> Result<RawResponse, FetchError>;
    fn parse(&self, response: &RawResponse, now: DateTime<Utc>) -> Result<QuotaSnapshot, ParseError>;
}
```

**GUARANTEES**
- `discover()` never returns an account whose secret is unusable *silently*
  — an unusable secret is a distinct `DiscoveredAccount.credential` variant
  (`CredentialState::Unusable(reason)`), never a dropped row, whenever a
  credential-shaped row actually exists but can't yield a token (see the
  opencode contract below for why this matters).
- `fetch()` makes exactly one HTTP call per invocation; no retry, no backoff
  — that's the scheduler's job, not the provider's.
- `parse(&self, response, now)` is a pure function of its inputs: same
  bytes and same `now` in, same `QuotaSnapshot` out, no internal clock read.
  `now` exists solely so Codex can resolve its relative
  `reset_after_seconds` into an absolute timestamp; Claude and OpenCode Go
  ignore the parameter. Passing `now` in (rather than reading the clock
  inside `parse()`) is what makes §8's "pure function over a fixture"
  testability claim actually true for Codex, not just for the other two.
- `parse()` retains every window the API returned, keyed by `WindowKind`
  classified by declared duration (`period_seconds`), never by array
  position — the reusable rule the requirements doc calls out from Codex's
  `primary_window`/`secondary_window` slots. It never fails the whole
  snapshot because one expected window (e.g. `monthly`) is absent from the
  response — see the OpenCode Go contract below, which deliberately differs
  from OpenQuota's own all-or-nothing behavior here.

**EXPECTS**
- Callers never call `fetch()`/`parse()` concurrently for the same
  `DiscoveredAccount` — the scheduler owns that serialization per account.

**FAILURE BEHAVIOR**
- `fetch()` returns `FetchError::TokenExpired` on a 401/403 that means the
  credential itself expired or was revoked — the scheduler transitions
  that account to `Paused`, stops fetching it, and starts re-running
  `discover()` on it instead (see Scheduler contract). This is the default
  reading of 401/403; a provider whose 401/403 means something else must
  say so explicitly in its own contract rather than let this default apply
  silently. Two such exceptions exist today, both in OpenCode Go's
  contract below: its `403 EntitlementError` → `FetchError::EntitlementMissing`
  (no subscription — not a credential problem) and its `401` on a static
  key with no refresh path → `FetchError::CredentialDead` (not
  `TokenExpired`).
- `fetch()` returns `FetchError::RateLimited` on 429 — scheduler backs off,
  does not pause.
- `fetch()` returns `FetchError::CredentialDead` when the credential is
  provably unrecoverable by any automated means (today: only a static API
  key rejected by the server) — the scheduler stops fetching it and the
  render layer shows it distinctly from `Paused`, since no agent action
  will ever clear it (see Scheduler contract and Render layer).
- `fetch()` returns `FetchError::EntitlementMissing` when the credential is
  valid but the account itself lacks the entitlement the endpoint requires
  (today: OpenCode Go's `403 EntitlementError`) — a different permanent
  condition from `CredentialDead`: the key isn't dead, the account needs a
  subscription. Scheduler and render treatment differ from
  `CredentialDead` in one respect — see Scheduler contract.
- Any other non-2xx or transport failure, **and any `ParseError`** (the
  fetch succeeded but the response no longer parses — an API shape
  change), returns/maps to `FetchError::Failed` — scheduler backs off, same
  as 429. This is a deliberate simplification: v1 does not give the row a
  visually distinct "the API changed shape" state, because that's a code
  bug to fix, not an account condition to show — see Scheduler contract for
  what stays observable to whoever investigates a row that never clears.

**DOES NOT**
- Never refreshes a token. Never writes to any credential store. Never
  spawns a process. No implementation of `Provider` may import
  `std::process::Command` or open a credential file/db/keychain item for
  writing — this is checked by what's *absent* from each provider module's
  own dependency list, not by a runtime check (see "impossible by
  construction," below).

---

### R5's "impossible by construction" property

Advisor's verdict demanded a stated construction, not just an assertion.
The concrete property: every `Provider` implementation's credential-reading
code (a) opens files/keychain items/db connections read-only
(`OpenFlags::SQLITE_OPEN_READ_ONLY`, plain `fs::read`, keychain *read* calls
only) and (b) returns owned value types (`String`, `DateTime<Utc>`) with no
handle back into the store — no open file descriptor, no live db
connection, no keychain writer token survives past the `discover()` call
that produced it. Combined with (c) no source file under `quota/` imports
`std::process::Command` or any process-spawning API, and (d) no `Provider`
method's signature includes a way to pass a *new* token in — refresh is
structurally absent, not merely unused. This mirrors OpenQuota's own Codex
client, whose author left the same reasoning in a comment
(`codex/client.rs:37-41`): "there is deliberately no way to point a
token-refresh endpoint here... this client has no `refresh_token` method to
need one."

---

### R7's non-leak property

R5 got a concrete construction; R7 ("token contents never appear in logs,
errors, or the UI," sharpened to cover `auth.json` too) needs the same
treatment, not just the assertion. Rust's derived `Debug` on any type
holding a bearer token, and serde's own parse errors quoting the offending
input, are both easy ways to leak a token the first time someone logs an
error. Stated properties:
- `UnusableReason` (used by `CredentialState::Unusable`) is a closed enum
  (`EmptyValue`, `UnparseableJson`, `MissingField`, ...), never a `String`
  built from the source bytes.
- The credential type holding a bearer token has a hand-written `Debug`
  impl that always prints a fixed redacted placeholder; it never derives
  `Debug`.
- `DiscoverError`, `FetchError`, and `ParseError` variants never wrap raw
  response bytes or raw file contents — only closed enums or an opaque
  summary (an HTTP status code, not the response body; a serde error's
  path, never its input).
- No source file under `quota/` builds an error message that echoes raw
  input on parse failure (`serde_json::from_str`'s own error carries a
  line/column, not the string being parsed — safe by default; a manual
  `format!("{e}: {raw}")` anywhere would defeat this and is the one pattern
  to grep for in review).

---

### `ClaudeProvider` (`quota/providers/claude/`)

**GUARANTEES**
- Reads the same two credential sources Claude Code itself uses: the file
  at `$CLAUDE_CONFIG_DIR/.credentials.json` (default `~/.claude`) and the
  macOS Keychain service `Claude Code-credentials`, exactly as
  `~/ws/OpenQuota/.../claude/auth.rs:333-411` resolves them (file and
  keychain are both checked; either yields a usable credential).
- `parse()` keeps every window the response returns: `five_hour` → Session
  (18000s), `seven_day` → Weekly (604800s), `seven_day_sonnet` → Other
  ("sonnet"), and the `Fable`-named `weekly_scoped` entry in `limits` →
  Fable (604800s) — ported from `claude/mapper.rs:29-66`. Fable is retained
  at parse time and simply not selected by the renderer today (R3
  amendment + the deferred-fable decision).
- Proactive expiry check: `expires_at` (ms epoch, present directly in the
  credential file — no JWT decode needed) minus now ≤ `EXPIRY_MARGIN`
  (5 minutes) ⇒ `DiscoveredAccount.expiry` reports "inside margin," same
  value and same margin OpenQuota's own `needs_refresh` uses
  (`claude/auth.rs:111-115`).

**FAILURE BEHAVIOR**
- HTTP 401/403 → `FetchError::TokenExpired` (`claude/mapper.rs:20-22`).

---

### `CodexProvider` (`quota/providers/codex/`) + shared opencode credential source

Codex-via-opencode is two things: a fetch/parse contract of its own, and a
credential source it does not own outright — R2.3/R3 both require the
two-file opencode read to stay local to a shared opencode module, not
duplicated into Codex's code.

**`quota/providers/opencode/credentials.rs`** (shared, read by both
`CodexProvider` and `OpenCodeGoProvider`):

**GUARANTEES**
- Resolves the opencode data directory the same way opencode itself does:
  `OPENCODE_DATA_DIR` env → `XDG_DATA_HOME`/opencode → else
  `~/.local/share/opencode` (`opencode/paths.rs:84-92`) — one path on this
  machine, not a fallback chain in practice, but coded as the chain since
  that's what actually resolves it.
- Discovers every OpenAI account from the `credential` table
  (`integration_id = 'openai'`), yielding `(chatgpt_account_id, access_token,
  label)` per row (`opencode/credentials.rs:39-166`), and separately reads
  `auth.json`'s `opencode-go.key` field (`opencode/paths.rs:40-81`). Both
  reads are read-only (`SQLITE_OPEN_READ_ONLY`, plain `fs::read`).
- **Merge precedence is generic, not file-hardcoded.** For a given account
  *kind* (identified by an `integration_id`-equivalent string, e.g.
  `"openai"` or `"opencode-go"`), the db is checked first; `auth.json` is
  used only when the db has no row for that kind. Today `openai` only ever
  lives in the db and `opencode-go` only ever lives in `auth.json` because
  that's what's actually on disk — but the code doesn't know "go key always
  comes from auth.json" as a fact; it knows "db wins when both exist for
  the same kind." If opencode moves the go key into the db tomorrow, this
  precedence already handles it with no code change (the constraint the
  requirements doc's Open Questions flagged explicitly).
- **Label fallback when the db has no row.** `credential.label` (db) is the
  only source of a human label; `auth.json` carries no label field at all.
  `DiscoveredAccount.label` is `Some(db_label)` when the db row's `label`
  column is present and isn't the sentinel `"default"`; otherwise `None`.
  R8's existing rule ("show the label when a provider has more than one
  account, else the provider name") already renders today's single
  `opencode-go` account correctly with `label: None`. The gap the
  requirements doc's gate status flagged: if a provider ever has *more
  than one* account and one of them has `label: None`, R8's rule alone
  renders a blank label next to a real one. Stated fix: when `label` is
  `None` and the account isn't alone, the display falls back to the
  account's own `account_key` (`chatgpt_account_id`, or the credential's
  own identifier) rather than blank. No account reachable today hits this
  case — `opencode-go` is always alone — but the rule exists now so a
  second label-less account doesn't render silently wrong later.
- A row that exists (in either source) but carries no usable secret (empty
  `access`/`key` field, unparseable JSON) produces a `DiscoveredAccount`
  with `credential: CredentialState::Unusable(reason)` — not a silent
  `continue`/skip. This is what turns "opencode moves the go key into the
  db and the db row is empty" from a silent-looking-like-a-network-fault
  bug into a visible, distinct row state.

**FAILURE BEHAVIOR**
- Db file missing entirely → empty account list, no warning (matches
  `opencode/credentials.rs`'s own "not installed" branch, not an error).
- Db file present but unreadable/schema-mismatched → `DiscoverError`,
  scoped to opencode's providers only; Claude keeps working.

**DOES NOT**
- Never reads `account.json` (confirmed unused/legacy, unreferenced in
  OpenQuota's own opencode provider code).
- Never reads Codex CLI's own `~/.codex/auth.json` (R2.3 — explicitly a
  different credential, explicitly out of scope even when it's the same
  ChatGPT account).

**`CodexProvider` itself:**

**GUARANTEES**
- One `CodexProvider` instance is spawned per discovered OpenAI account
  (`discover()` on the shared opencode source returns one entry per db
  row); the scheduler treats each as an independent account
  (provider_id `"codex"`, account_key = `chatgpt_account_id`).
- `fetch()` sends `ChatGPT-Account-Id: <account's id>` per request
  (`codex/client.rs:73-75`).
- `parse()` classifies `primary_window`/`secondary_window` by
  `limit_window_seconds`: `18000` → Session, `604800` → Weekly. When the
  duration field is genuinely *absent* from a window object, slot position
  is used as a last resort (primary → Session, secondary → Weekly) — this
  narrow case mirrors `codex/mapper.rs:177-207`'s own fallback, including
  the comment at lines 184-185 the requirements doc cites. When the
  duration field is *present but unrecognized* (neither 18000 nor 604800),
  slot position is **not** used — that would silently show a wrong number
  as a real one instead of a missing one, exactly the failure mode the
  requirements doc's duration-not-slot rule exists to prevent. An
  unrecognized-but-present duration maps to `WindowKind::Other(seconds)`
  instead, retained per the R3 amendment and simply never selected by the
  renderer — the same treatment Claude's `sonnet`/`fable` windows already
  get. This is the one place in the whole port where the duration-not-slot
  rule is load-bearing; Claude and OpenCode Go both key their windows by
  field name already, so slot ambiguity can't arise there.
- Proactive expiry: the opencode-stored access token is decoded as a JWT
  (same base64url-no-pad + `serde_json` pattern opencode's own
  `credentials.rs:353-357` already uses for the email claim) and its `exp`
  claim checked against `EXPIRY_MARGIN` — **if the token has no `exp` claim
  or isn't a JWT** (unconfirmed on this machine, see §7), this account falls
  back to reactive-only detection (401 response ⇒ `TokenExpired`), same as
  OpenCode Go below.

---

### `OpenCodeGoProvider` (`quota/providers/opencode/`)

**GUARANTEES**
- Single account, key from `auth.json`'s `opencode-go.key` via the shared
  credential source above.
- `parse()` treats `rolling`/`weekly`/`monthly` as **three independently
  optional** windows (`Option` each, not a single `Result` that fails if any
  one is absent). This deliberately diverges from OpenQuota's own
  `opencode/mapper.rs:28-45`, whose `.collect::<Result<Vec<_>, _>>()` fails
  the *entire* response if even `monthly` (a window this feature doesn't
  render) is ever missing — exactly the all-or-nothing failure the R3
  amendment ("parse step must retain every window... never drop it at parse
  time") argues against. A response missing `monthly` must not take down
  `session`/`weekly` for this row.

**FAILURE BEHAVIOR**
- HTTP 401 → `FetchError::CredentialDead`, not `TokenExpired`. This
  provider's credential is a static API key with no refresh path at all —
  re-discovery reads the byte-identical key from `auth.json` every cycle,
  so the normal `Paused`→`Active` resume rule ("re-discovery yields a
  credential that differs from the paused one") can never fire for it.
  Rendering it as `Paused`/`AwaitingRefresh` would promise a fix that
  cannot come; `CredentialDead` gets its own glyph meaning "needs a manual
  re-issue" (see Render layer), and the row is expected to sit there
  indefinitely until Ajeesh replaces the key by hand — that is the correct
  end state, not a stuck bug.
- HTTP 403 with `error.type == "EntitlementError"` →
  `FetchError::EntitlementMissing`, shown differently from a paused row
  (this is a real "no subscription" state, not "waiting on a refresh") —
  ported from `opencode/mapper.rs:14-21`. Unlike `CredentialDead`, the
  scheduler keeps retrying this account's `fetch()` on
  `ENTITLEMENT_RECHECK_INTERVAL` (not the `discover()`-only cadence),
  because the key itself never changes when Ajeesh subscribes — only a
  real API call can observe that the account is fixed (see Scheduler
  contract).

**KNOWN LIMITATIONS**
- No proactive expiry check: an API key has no expiry field to check.
  Detection of a revoked/replaced key is reactive only (a future 401), and
  when it happens it's terminal (`CredentialDead` above), not recoverable
  by the dashboard picking up a renewed token.

---

### Scheduler (`quota/scheduler.rs`)

**GUARANTEES**
- **A row `Paused` for hours is correct, not a bug.** If Ajeesh doesn't use
  a given CLI for a day, its account sits `Paused` the whole time — that's
  R6 working as designed (nothing here forces a refresh), not a stuck
  state to "fix" later by adding a nudge or a timeout.
- One independent cadence/backoff state per `(provider_id, account_key)` —
  R12.1's requirement, not per `provider_id`. No shared bucket assumed
  between Codex's two accounts: nothing found in `codex/client.rs` (the
  `ChatGPT-Account-Id` header is per-request, per-account) suggests a
  shared server-side rate-limit bucket, so the per-account default stands
  without qualification.
- Named constants, not literals: `POLL_INTERVAL` = 5 min (base cadence, per
  the provisional default), `RETRY_BASE_DELAY` = 30 s, `BACKOFF_CEILING` =
  8 min, `STALE_THRESHOLD` = 10 min (unchanged from the existing
  quota-band design), `EXPIRY_MARGIN` = 5 min,
  `ENTITLEMENT_RECHECK_INTERVAL` = 30 min.
- **Corrected backoff property.** An earlier draft of this doc asserted
  `BACKOFF_CEILING < STALE_THRESHOLD` guarantees a row never goes stale
  from policy alone. That's false: staleness is measured from
  `last_success_at`, but backoff delay is measured from the *last
  attempt* — the relevant quantity is `POLL_INTERVAL + BACKOFF_CEILING`
  (13 min) against `STALE_THRESHOLD` (10 min), and a single failed poll's
  very first retry already lands past the threshold. Fix: retries use
  their own delay ladder, separate from the steady-state
  `POLL_INTERVAL`, starting well below it:
  `next_delay = min(RETRY_BASE_DELAY * 2^(consecutive_failures-1),
  BACKOFF_CEILING)` — 30s, 1m, 2m, 4m, 8m, 8m, ... Any success resets
  `consecutive_failures` to 0. With these numbers, cumulative elapsed time
  since the last success after `k` consecutive failures is
  `POLL_INTERVAL + 30s + 1m + 2m + ...`: 5.5 min, 6.5 min, 8.5 min,
  12.5 min for k = 1..4. A row cannot go stale until at least the 4th
  consecutive failed fetch — by then the account has genuinely been
  failing for roughly 8.5 minutes straight, which is real sustained
  failure, not a policy artifact of one transient blip. This is the
  honest property to hold, and the arithmetic to redo if either constant
  is retuned later. `TokenExpired`/`CredentialDead` and proactive-margin
  pausing (below) are not backoff cases at all — they're mode changes,
  not retry scheduling.
- **Proactive expiry is wired into the poll tick, not just the 401 path —
  and it re-reads the credential each tick, not just at startup.** Before
  calling `fetch()` on a tick, the scheduler re-reads that one account's
  expiry directly from its credential source (a cheap local file/keychain
  read — the same operation `discover()` does for one account, not a new
  API call) and checks it against `EXPIRY_MARGIN`. An earlier draft of
  this bullet checked the `expiry` `discover()` reported once at startup;
  that goes stale itself the moment the owning CLI refreshes the token
  mid-session (e.g. Claude refreshes at hour 3 for a token that was
  reported valid to hour 6 at startup) — the scheduler would then pause
  the account needlessly around the *original* expiry, self-healing only
  after one extra re-discovery cycle. Re-reading per tick removes that
  spurious pause entirely rather than accepting it as a trade-off. If
  "expired" or "inside `EXPIRY_MARGIN`," the scheduler transitions the
  account straight to `Paused { since }` *without* making the HTTP call,
  and switches it to the `discover()`-only cadence described next. This is
  what makes the margin in R6 ("expired or inside its expiry margin")
  actually do something — a margin nobody checks is not a margin.
- On `Paused` (whether entered via `TokenExpired`/a 401-403 or via the
  proactive check above): the scheduler stops calling `fetch()`/`parse()`
  for that account and instead re-runs `discover()` for it on the same
  `POLL_INTERVAL` cadence (a cheap local read, not a network call, so this
  adds no new rate-limit exposure). When re-discovery yields a credential
  that differs from the paused one (new token, later or absent expiry),
  the account transitions back to `Active` and resumes fetching. This is
  the concrete mechanism behind R6's "picks the renewed token up
  automatically." This re-discovery loop is scoped to accounts already
  known and `Paused`/`Unusable` — see Account lifecycle, below, for why it
  must not grow into a general "rescan for any new account" loop.
- **`CredentialState::Unusable` accounts never reach `Active`.**
  `discover()` can report an account whose credential is unusable (empty
  value, unparseable JSON) rather than missing outright. The scheduler
  never calls `fetch()` for such an account; it holds it in its own
  `Unusable(reason)` state, distinct from `Paused` — `Paused` means "this
  had a working credential and doesn't right now" (an agent may fix it);
  `Unusable` means "this credential was never usable" (no agent action
  fixes it). The render layer gives each its own glyph so they're never
  confused (see Render layer, below).
- **`FetchError::CredentialDead` is wired the same way `TokenExpired` is —
  this was the one state this doc introduced without stating its own
  transition, the same gap the proactive-expiry fix above corrects
  elsewhere.** On `CredentialDead`, the account state becomes
  `CredentialDead { since }`; the scheduler stops calling `fetch()`/
  `parse()` for it and joins it to the same `discover()`-only recheck
  cadence as `Paused`. In practice this recheck never resolves it for
  `opencode-go` specifically (re-discovery reads the same unchanged static
  key), but the mechanism is the same one `Paused` uses — a provider whose
  dead credential *can* later change (unlikely today, not ruled out for a
  future provider) gets automatic recovery for free.
- **`ParseError` is treated as `FetchError::Failed` for scheduling — stated
  explicitly, not left implicit.** The fetch succeeded but the response no
  longer parses (an API shape change) counts toward `consecutive_failures`
  and follows the same backoff ladder as any other failure; the row
  eventually dims and reads `stale`, same visual as a network outage. This
  is a deliberate v1 simplification: distinguishing "stale because the API
  changed shape" from "stale because the network is down" would need its
  own render state for a code-level bug, not an account-level condition,
  and nothing here builds that. What *is* kept: the scheduler retains the
  concrete error type behind each failed attempt (a `ParseError` variant,
  never raw response bytes — R7 still applies), so a row that never
  self-heals is at least diagnosable in logs as "parsing keeps failing,"
  not just "network," by whoever investigates it later.
- **`FetchError::EntitlementMissing` gets its own state and its own recheck
  mechanism — not the `Paused`/`CredentialDead` one.** Unlike a dead
  credential, an entitlement can become valid again with no local
  credential change at all (Ajeesh subscribes on a website; the same
  static key keeps working). The `discover()`-only recheck loop `Paused`
  and `CredentialDead` use can never observe that, because it only reads
  local files — nothing there changes when a subscription is purchased.
  So `EntitlementMissing` accounts are held in their own state and
  recovered by a slow, *real* `fetch()` retry instead: a new named
  constant, `ENTITLEMENT_RECHECK_INTERVAL` (30 min), far slower than
  `POLL_INTERVAL` since these calls are expected to keep failing until
  Ajeesh acts outside the tool, but frequent enough to self-heal within
  the same session once he does. Explicit exit transition, stated the same
  way every other non-`Active` state states its own: the first
  `ENTITLEMENT_RECHECK_INTERVAL` `fetch()` that returns success (not merely
  a different error) moves the account straight back to `Active` on the
  normal `POLL_INTERVAL` cadence — no intermediate state, same shape as
  `Paused`'s resume rule.
- **Four distinct non-`Active` states, four distinct glyphs — not one
  glyph doing double duty.** `Paused` ("agent will fix it"),
  `CredentialDead` ("needs a manual re-issue, nothing will fix it"),
  `Unusable` ("this account's credential record itself is broken"), and
  `EntitlementMissing` ("the key is fine, the account needs a
  subscription") answer four different questions Ajeesh would ask about a
  row, so each gets its own fixed-position glyph, distinguishable from the
  other three as well as from stale-dimming and "no data yet." `NoDataYet`
  needs no glyph beyond the empty bar it already gets — it isn't a failure
  state.
- **Account lifecycle: discovery is a startup thing, plus the
  paused/unusable-account exception above.** The full `discover()` pass —
  the one that can find a *brand-new* account — runs at startup only. A
  new OpenAI account logged into opencode mid-session, or one logged out,
  is not noticed until the dashboard restarts. Stated decision, not an
  omission: a TUI restart is cheap, and the alternative (a background
  full-rescan loop) has to reconcile a changing account *set*, not just a
  changing *credential* for an already-known account — real added scope,
  not a small extension of the re-discovery loop already running for
  paused accounts.
- Staleness (R13) is computed from `last_success_at`, independent of
  `Paused`: a row can be `Paused` and stale at the same time. Precedence,
  stated explicitly per the advisor's ask: **`Paused` owns the fixed-position
  glyph; stale dimming applies independently on top** — these are two
  separate visual layers, not a two-way branch where one wins.
- A row's countdown-to-reset keeps ticking while `Paused` (the reset time
  came from the last successful fetch and is still real); only the
  used-percent number is frozen. Freezing the countdown too would silently
  lie about time, per the advisor.
- A row with no successful fetch yet (`last_success_at = None`) is neither
  stale nor paused — it is its own display state ("no data yet"): label and
  glyph shown, bar empty/dash, no countdown. This case wasn't named in the
  requirements doc; it exists because "first poll hasn't completed" is a
  real, reachable state at startup and after adding a new account, and it
  must not be misrendered as "stale" (which implies "was fresh once").

**EXPECTS**
- Runs on tokio; SQLite reads go through `spawn_blocking` (unchanged
  precedent from the current `mod.rs`); HTTP fetches use an async
  `reqwest::Client` (not `reqwest::blocking`, unlike OpenQuota's own
  synchronous Tauri-command client) — the dashboard is a long-lived poller
  juggling several concurrent account timers, and async fetch avoids
  monopolizing the blocking-thread pool the way N concurrent blocking HTTP
  waits would.

**DOES NOT**
- Never retries a `Paused` or `Unusable` account's usage endpoint. Never
  lets a full account-discovery rescan run outside startup or the
  paused/unusable re-discovery cadence above.

---

### Render layer (`mosaic/quota_band.rs`, extended)

**GUARANTEES**
- Consumes `Vec<AccountQuota>` (provider-agnostic) instead of the old
  `ProviderQuota`'s two named `session`/`weekly` fields; window lookup
  becomes `windows.get(&WindowKind::Session)` /
  `windows.get(&WindowKind::Weekly)` depending on the current toggle mode.
  This is the only change the R3 amendment requires of the renderer when a
  provider starts returning a window it didn't before.
- All existing rendering rules (R11) are unchanged: 13-cell bar, pace-based
  colour, countdown formatting, stale dimming, width-degradation ladder —
  none of this is touched by this design.
- Session/weekly toggle (R10): one global UI-state field (not per-account),
  `w` swaps every row's displayed window from Session to Weekly in place
  (same cell, same width), label switches `5h`→`wk`. Chosen "unmistakable"
  mechanism (R10.1): the label swap happens on every row simultaneously
  *and* the band's existing blank gutter row gains a short mode marker
  (e.g. "— weekly —") while in weekly mode, blank otherwise — redundant by
  design, since a single label swap glanced at mid-scroll is easy to miss
  and the gutter row is otherwise wasted space.
- Paused rows: one fixed-position glyph, no text (advisor's ask — text is
  the first thing the width-degradation ladder drops, and it's wrong more
  than half the time here since 2 of 5 rows are OpenAI accounts, not
  Claude).
- `Paused`, `CredentialDead`, `Unusable`, and `EntitlementMissing` render
  as four mutually distinct fixed-position glyphs, not variations on one —
  see the Scheduler contract's "four distinct non-`Active` states" bullet
  for why each answers a different question about the row and none may
  double for another. Label fallback (account with no db-sourced label,
  not alone under its provider) uses the account's `account_key`, per the
  opencode
  credential
  contract above — this is a display-layer consumer of that rule, not a
  new one.

**DOES NOT**
- Does not know which provider a row belongs to beyond its glyph and label
  — no provider-specific branch lives in this file.

## 7. Assumptions

- **The opencode-stored OpenAI access token is a JWT with an `exp`
  claim**, enabling the same proactive expiry check Claude gets. Not
  confirmed on this machine (only the email claim was observed in use,
  `opencode/credentials.rs`'s own tests). *Invalidated by:* decoding a real
  token from this machine's db and finding no `exp` claim. *Fallback:*
  Codex-via-opencode accounts drop to reactive-only detection (401 ⇒
  `Paused`), identical to OpenCode Go's already-designed path — no design
  change needed, just a smaller proactive-detection surface than hoped.
- **`POLL_INTERVAL` = 5 min, `RETRY_BASE_DELAY` = 30 s, and
  `BACKOFF_CEILING` = 8 min are reasonable starting values**, not measured
  against real rate-limit behavior yet (the requirements doc itself calls
  the cadence "provisional... not fully cheap to change later," which is
  why all three are named constants in one place rather than literals
  scattered across scheduler code — and why the "stale only after 4
  consecutive failures" property in §6's Scheduler contract should be
  re-derived, not assumed, if any of them is retuned).
- **No shared rate-limit bucket across Codex's two accounts.** Based on
  `codex/client.rs` sending `ChatGPT-Account-Id` per request with no shared
  client-side state; this is an inference from the client code, not a
  confirmed server-side fact. *Invalidated by:* observing one account's 429
  correlate with the other account's requests also failing.
- **Adding `chrono` and an async `reqwest` as new deps for `crates/dashboard`
  is acceptable.** The removed `store.rs` deliberately avoided `chrono`
  because nothing else in the crate needed it; this port needs RFC3339
  parsing and HTTP on a scale (3 endpoints, JSON bodies with nested
  objects) where a hand-rolled parser stops being "less code than a
  dependency."
- **Every in-scope account's response currently includes a real weekly
  window** (confirmed for Codex — the requirements doc's own investigation
  ruled out an empty-cell problem there; true by construction for Claude
  and OpenCode Go, which name `seven_day`/`weekly` directly). If a future
  account variant's plan tier omits weekly entirely, the weekly-mode cell
  for that row needs a defined empty state not designed here — flagged
  because no such case exists today, not because it's been solved.

## 8. Validation and failure analysis

- **Happy path.** Five accounts (Claude, opencode-go, 2 Codex, — matches
  today's machine) each poll independently every 5 min; band shows 5 rows
  in session mode by default; `w` flips all 5 to weekly in place.
- **Outage test.** ChatGPT's `wham/usage` starts 429ing for `littleluck`
  only. `littleluck`'s retries climb the 30s→1m→2m→4m→8m ladder; `biztier`,
  Claude, and opencode-go keep polling on their own unaffected schedules.
  `littleluck` doesn't dim on the first or second isolated 429 — only its
  4th consecutive failed retry (~8.5 min of continuous failure) pushes its
  last success past the 10-minute `STALE_THRESHOLD`; the other four don't.
- **Unusable row.** A db `credential` row for a third OpenAI account exists
  but its `value` column is empty (opencode wrote a placeholder before its
  login flow finished). `discover()` reports
  `CredentialState::Unusable(EmptyValue)`; the scheduler never calls
  `fetch()` for it; the row shows its label/glyph immediately with the
  `Unusable` marker, not folded into "no data yet" and not silently
  dropped.
- **Dead static key.** `auth.json`'s `opencode-go.key` is revoked
  server-side. `fetch()` returns `FetchError::CredentialDead` on the next
  401; the row shows the distinct "needs manual re-issue" marker and never
  transitions back to `Active`, because re-discovery reads the same
  unchanged key forever — that's the expected end state, not a stuck bug.
- **EntitlementMissing recovery.** OpenCode Go's endpoint returns `403
  EntitlementError`; the row shows the "needs subscription" glyph and the
  scheduler switches it to `ENTITLEMENT_RECHECK_INTERVAL`-cadence `fetch()`
  retries. Ajeesh subscribes 45 minutes later. The first
  `ENTITLEMENT_RECHECK_INTERVAL` retry after that returns 200; the account
  moves straight back to `Active` on the normal `POLL_INTERVAL` cadence —
  no local credential ever changed, only the server's answer did.
- **Change test.** Adding Copilot: implement `Provider` for it, register it
  in the provider list. Zero changes to `scheduler.rs`, `model.rs`, or
  `mosaic/quota_band.rs`.
- **Testability test.** Every `parse()` is a pure function over a
  `serde_json::Value` fixture — the Codex/Claude/OpenCode-Go mapper test
  suites in the OpenQuota reference port almost directly (same fixtures,
  same assertions on `used_percent`/`period_seconds`/window count), no
  network or credential store involved.
- **Deletion test.** Removing Codex support entirely: delete
  `providers/codex/`, remove its registry line, delete
  `discover_openai_accounts` if OpenCode Go no longer needs the shared
  module (it doesn't — separate `integration_id`). Nothing in
  `scheduler.rs` or the renderer references a Codex-specific type.
- **Paused + stale co-occurrence.** An account whose token has been expired
  for 20 minutes: `Paused` glyph shown, dimmed as stale, countdown to the
  last known `resets_at` still ticking, used-percent frozen at its last
  known value.
- **No-data-yet.** A freshly added account before its first successful
  fetch: label + glyph shown, empty bar, no countdown, no stale dimming
  (nothing to be stale relative to).

## 9. Open questions / follow-ups for implementation

- Confirm the `exp`-claim assumption (§7) against a real token from this
  machine's opencode db before relying on proactive Codex expiry detection.
- `docs/specs/dashboard/interactions.md`'s R8 table needs an actual edit
  (`w` → session/weekly toggle for the quota band, the existing "reset W to
  15m" action moves to `0`) — that's a spec change under
  `docs/specs/dashboard/`, which its own `CLAUDE.md` requires going through
  the `writing-specs` skill; not done as part of this design doc.
- Exact wording of the weekly-mode gutter-row marker (§6, render layer) is
  left to implementation; the requirement is only that some redundant
  signal exists beyond the per-row label swap.
