# Dashboard native quota — Requirements

Source: grill-me session, 2026-09-06 (Ajeesh + Kai)
Status: RESOLVED — open questions closed 2026-09-06, advisor-approved for
software-design. Meant for a separate session.

## Why

The quota band today reads OpenQuota's SQLite cache
(`tasks/2026-09-06-dashboard-quota-band.design.md`). Ajeesh does not want
to run OpenQuota at all: "why run these two things if I can just see all my
agent and account quotas in one place". The dashboard takes over
OpenQuota's role for the providers he uses. OpenQuota's provider code is in
his fork at `~/ws/OpenQuota` (`src-tauri/src/providers/{claude,codex,opencode}`)
and is the reference implementation to port from.

## Scope

- R1: The dashboard fetches usage itself from each provider's usage API. It
  no longer reads OpenQuota's database, and OpenQuota does not need to be
  installed or running. The rusqlite reader in `crates/dashboard/src/quota/`
  is replaced, and the OpenQuota DB path/env override goes away.
- R2: Providers in scope, and only these:
  - R2.1: **Claude** — the Claude Code login on this machine.
  - R2.2: **OpenCode Go** — the opencode-go account.
  - R2.3: **Codex, via opencode only** — every OpenAI account registered in
    opencode's credential store ("integrations"; on this machine the labels
    are `littleluck` and `biztier`). The Codex CLI's own login
    (`~/.codex/auth.json`) is NOT read and NOT shown, even when it is the
    same ChatGPT account as one of the opencode entries.
- R3: Design for more providers later. Adding a provider (Copilot, Cursor,
  OpenRouter, …) must not require touching the band renderer or the
  credential-reading code of existing providers. Exact shape is design's
  call (a provider trait with discover/fetch/parse is the obvious one);
  the requirement is that the boundary exists from day one.

## Credentials and tokens

- R4: The dashboard reads each CLI's own credential store, the way
  OpenQuota does: Claude's store (see OpenQuota `providers/claude/auth.rs`),
  opencode's `credential` table for OpenAI accounts and the opencode-go key
  (see OpenQuota `providers/opencode/credentials.rs`). Read-only.
- R5: The dashboard never refreshes a token, never launches a CLI to
  refresh one, and never writes to any credential store. Quote: "it should
  never refresh". Rotating a refresh token behind a CLI's back forces a
  re-login; this must be impossible by construction, not by policy.
- R6: When an account's token is expired or inside its expiry margin, the
  dashboard stops fetching for that account and leaves it for the agent
  CLI to renew on its next use. The row stays visible with its last known
  numbers, and carries an icon that says "not being refreshed / waiting on
  the agent". The dashboard picks the renewed token up automatically once
  the CLI has written it.
- R7: Token contents never appear in logs, errors, or the UI.

## What is shown

- R8: One row per account: provider glyph + account label. For a provider
  with more than one account, the displayed label is qualified as
  `{provider_id}/{label}`. Labels for the Codex accounts come from
  opencode's credential `label` column; when that label is absent, the
  account key remains the fallback. A provider with one account continues
  to display the provider name rather than its account label. At the normal
  150-column layout, the full qualified labels fit; truncation is only used
  when the fixed name field is constrained and retains the provider prefix.
  - Scenario: Given Codex accounts labelled `littleluck` and `biztier`, when
    the quota band renders them, then their labels read `codex/littleluck`
    and `codex/biztier`; when Claude is the only account for its provider,
    then its label remains `claude`.
- R9: By default each row shows only the **5h session** bar (percent used,
  countdown to reset). The weekly bar is not shown by default.
- R10: A hotkey toggles the band between session and weekly. In weekly
  mode the weekly bar **replaces** the session bar in place, so the band
  keeps one bar per account and the same width in both modes.
  - R10.1: Weekly mode must be unmistakable: "make it clear we are looking
    at weekly". At minimum the bar label reads `wk` instead of `5h`; design
    decides whether the band header/footer also states the mode.
  - R10.2: The key is `w`. `w` is currently "reset active window to 15m"
    (`interactions.md` R8 table); that action moves to `0`.
- R10.3: For the window selected by the current mode, a successful snapshot
  shows an empty bar and `n/a` when that window is missing, and an empty bar
  and `ended` when its reset time is at or before the current time. A window
  with a future reset or no reset time keeps the normal percent, bar, and
  countdown display. Before any successful snapshot, the existing NoDataYet
  display takes precedence and the status remains blank.
  - Scenario: Given `now` is `2026-09-07T12:00:00Z` and a successful snapshot
    at `2026-09-07T11:59:00Z` has no weekly window, when weekly mode is shown,
    then the row has an empty bar and reads `n/a`; given the same `now`, a
    successful snapshot, and a weekly window with `resets_at` equal to
    `2026-09-07T11:59:00Z` (one minute before `now`), then it has an empty bar
    and reads `ended`; given `last_success_at=None`, then neither marker
    appears and the status remains blank.
- R10.4: After a successful snapshot, when the weekly window is missing or its
  reset time is at or before the current time, session mode shows an empty 5h
  bar crossed with a red marker and reads `quota over`; it suppresses the
  session percent and countdown. Weekly
  mode continues to show R10.3's `n/a` or `ended` cue. A future or absent-reset
  weekly window does not block session mode, and NoDataYet keeps its blank
  status instead. A provider-reported rate-limited weekly window also marks
  session mode `quota over`, even when its reset timestamp is still in the
  future. A weekly window at 100% is treated as full and marked `quota over` as
  well.
  - Scenario: Given `now` is `2026-09-07T12:00:00Z`, a successful snapshot at
    `2026-09-07T11:59:00Z` has a session window at 42% with a future reset and a
    weekly window whose `resets_at` is `2026-09-07T11:59:00Z`, when session mode
    is shown, then the 5h bar is crossed in red, reads `quota over`, and does not show
    `42%`; when the weekly window is future-dated instead, then session mode
    continues to show `42%` and its countdown.
- R11: The rendering rules shipped today stay: 13-cell bar, pace-based
  colour (amber when usage runs ahead of elapsed time by more than 15
  points, red at 90+), readable secondary-colour countdown text, stale
  dimming, width degradation ladder.

## Fetching

- R12: Each provider is polled on its own cadence, independent of the
  others; one provider failing or rate-limiting does not stop the others.
  R12.1 (advisor, 2026-09-06): cadence and backoff state are **per-account,
  not per-provider** — Codex has two accounts (`littleluck`, `biztier`)
  behind one provider, each its own API call with its own
  `ChatGPT-Account-Id` header, and plausibly separate rate-limit buckets.
  A per-provider backoff would let one account's 429 silently pause the
  other, which breaks R12's own independence guarantee one level down from
  where R12 is written. If design finds a reason accounts under one
  provider share a rate-limit bucket (making independent retry pointless),
  it must say so explicitly rather than default to per-provider by
  accident.
- R13: Stale rule stays: a row whose last successful fetch is older than
  the stale threshold dims and reads `stale`. Expired-token rows (R6) are
  a distinct visual from stale rows.

## Endpoints (from OpenQuota's source, for the porting session)

- Claude: Anthropic OAuth usage endpoint under `https://api.anthropic.com`
  (`providers/claude/`); reports session, weekly, and a per-model weekly
  window (`fable`), plus rate-limit notices when the endpoint throttles.
- Codex: `https://chatgpt.com/backend-api/wham/usage` with the
  `ChatGPT-Account-Id` header per account (`providers/codex/client.rs`).
- OpenCode Go: `https://opencode.ai/zen/go/v1/usage`
  (`providers/opencode/client.rs`).

## Open Questions

Resolved 2026-09-06 in a follow-up session, with an opus advisor (standing
judgment partner for the whole port) called in for the two genuine judgment
calls, and one empirical item delegated to direct investigation on this
machine. Ajeesh had stepped away; one item below is still genuinely open
and needs his answer before design can treat it as settled.

- [RESOLVED] **Poll cadence.** Accepted as a provisional default: 5 min per
  provider, exponential backoff on 429. Not fully "cheap to change later"
  though — new requirement: **design must state a backoff ceiling and check
  it against R13's stale threshold.** If a 429 backoff can push a provider
  past the stale threshold, rows would go stale from *policy*, not
  *failure*, and Ajeesh would see "stale" on a system that's actually
  working. The poll interval must be a named constant, not a literal, so
  it's tunable once real rate-limit behavior is observed.

- [RESOLVED — deferred by Ajeesh] **Weekly-window scope (`fable`/`monthly`).**
  Advisor's verdict: **do not** add a third UI state or make `w` cycle
  through more than session/weekly. A cycle breaks the moment one
  provider's parsed data doesn't have the selected window — **checked and
  ruled out for Codex**: `wham/usage`'s `rate_limit` object carries both a
  `primary_window` and `secondary_window`, classified by duration (18000s =
  session, 604800s = weekly, not by slot position — a weekly-only response
  can appear in the primary slot, see OpenQuota's
  `providers/codex/mapper.rs:184-185`), and both produce the identical
  `QuotaWindow` shape (`used_percent`, `resets_at`, `period_seconds`) as
  Claude's windows. So a Codex row in weekly mode has a real value to show,
  not a placeholder — R10's two-state toggle has no empty-cell problem on
  Codex rows. Instead: **R3 amendment — each provider's parse step must
  retain every window the API returns, keyed by name; the renderer decides
  what to display.** Dropping a window at parse time means a later
  visibility change touches the provider port (exactly what R3 forbids);
  dropping it at render time means the later change is a match arm.
  Reusable design constraint (not just a Codex note): a provider's parse
  step must identify each window **by its period duration (e.g. 18000s =
  session, 604800s = weekly), never by its position/slot** in the response
  — Codex's own response can put a weekly-only window in the "primary"
  slot, and reading slot 0 as "session" is exactly the mistake a future
  provider port would make. This is the rule that lets one `QuotaWindow`
  shape serve every provider and is why R3's boundary survives contact with
  the next provider.
  — Ajeesh's call (2026-09-06): **defer the per-model question — ship two
  states, `fable` stays out of the UI for now.** This is an explicit
  deferral, not an answer to which limit actually cuts him off; the parse
  layer still retains `fable` per the R3 amendment above, so nothing here
  blocks turning it on later without touching the provider port. Known,
  accepted limitation, with a trigger to revisit it: if the per-model limit
  turns out to be the one that actually cuts him off, the weekly bar can
  read safe while that limit is near full — this is not being fixed now,
  it's being carried forward knowingly. **Trip-wire: if Claude ever cuts
  Ajeesh off while the weekly bar reads comfortably below full, that is the
  signal the per-model limit is the binding one — turn `fable` on.**

- [RESOLVED] **opencode database path.** Checked directly on this machine.
  `~/.local/share/opencode/opencode.db` is live (824MB, fresh mtime, active
  WAL) and holds the `credential` table with both `littleluck` and
  `biztier` rows. `~/.opencode/opencode.db` does not exist — that directory
  holds only config/binary. This isn't two candidate paths in a fallback
  chain: OpenQuota's own `paths.rs` computes `OPENCODE_DATA_DIR` env →
  `XDG_DATA_HOME`/opencode → else `~/.local/share/opencode`; neither env
  var is set here, so it resolves to one path. The earlier "reads
  `~/.opencode`" report was simply wrong. One wrinkle: that single location
  holds **two** files the dashboard needs, not one — `opencode.db` for the
  OpenAI account credentials, and `auth.json` in the same directory, which
  is load-bearing for the opencode-go API key specifically (the db's
  `opencode-go` credential row is empty; the key only exists in
  `auth.json`). `account.json` in that directory is unused/legacy —
  unreferenced anywhere in OpenQuota's opencode provider code, ignore it.
  Design note: opencode's `discover` step reads one directory but two
  files, not a single file — keep that local to the opencode provider, per
  R3.
  — **Design constraint, not just a fact:** today's split (OpenAI accounts
  from the db, the go key from `auth.json`) is a snapshot of this machine
  at this moment, not a contract. If design hardcodes "this account type
  comes from this file," the day opencode moves the go key into the db,
  its db row silently starts reading empty and the row goes quiet — looking
  like a network fault, not a moved key. Read both files, merge into one
  account list, state a precedence (db value wins where both have one), and
  make "known account with no credential found" its own visible state
  rather than a silent skip. Also: R7's never-log rule now covers a
  plaintext JSON file (`auth.json`), not just the db — and a plaintext file
  is the one someone's more likely to dump while debugging.

- [RESOLVED] **Paused-token row (R6).** Advisor's verdict, four parts:
  - **Rename the state.** Not "expired" — call it `Paused` or
    `AwaitingRefresh` in code. "Expired" invites a future engineer to
    *handle* it, and handling means refreshing, which R5 forbids. The name
    is the first line of defence for R5.
  - **R5's "impossible by construction" needs a stated construction.**
    Design must name the actual property, not just assert the outcome —
    e.g.: the credential reader opens files read-only and returns owned
    value types; nothing in the quota crate holds a mutable reference to a
    credential store; nothing in the crate spawns a process. Without a
    concrete property like this, R5 is a promise, not a guarantee.
  - **No text hint (e.g. "run claude").** Rejected: it's the first thing
    R11's degradation ladder drops, so it shows on the wide terminal where
    the user has room to figure it out and disappears on the narrow one
    where confusion is highest — backwards. It's also wrong more than half
    the time here — two of five rows are OpenAI accounts under opencode,
    not Claude. One glyph, fixed position, no text.
  - **Two more decisions design must make explicitly, not leave implicit:**
    the countdown on a paused row keeps ticking (the reset time is still
    real; only the usage number is frozen — freezing the countdown too
    would silently lie about time). And paused + stale can co-occur: paused
    owns the glyph, stale dimming still applies on top — state this
    precedence in the design, don't let it fall out arbitrarily from
    render order.
  - **R6's expiry margin has no value named.** Design must pick one. A row
    sitting paused for hours because Ajeesh isn't using that CLI is
    correct behavior, not a bug — call that out so nobody "fixes" it later.

- [RESOLVED — dropped] **OpenQuota fork changes.** Out of scope — OpenQuota
  is no longer read at all (R1), so whether Ajeesh's fork changes
  (codex label persistence, no own-account refresh) are "still wanted" is a
  question about a now-unrelated app. Recorded here as resolved-as-moot,
  not silently removed, so it doesn't look like an oversight later.

- [RESOLVED] **R10.2 key reassignment.** Checked `interactions.md` directly:
  no digit key is bound anywhere in R7.1 (navigate/zoom/quit/help) or R8's
  six bindings (`]`, `[`, `w`, `a`, `Shift+]`, `Shift+[`). `0` is free —
  moving "reset `W` to 15m" off `w` onto `0` doesn't collide with anything.

## Gate status

**Scoping gate: APPROVED for software-design** (advisor, 2026-09-06),
conditional on three edits — all applied in this doc: the `fable` deferral
now carries a trigger to revisit it (see Open Questions above), the status
header and the `fable` item's tag were updated from PARTIAL/OPEN to
resolved, and R12.1 states cadence/backoff is per-account, not
per-provider.

Two items were left for design rather than blocking this gate:
- **Label for an account with no db row.** The DB-path merge constraint
  (Open Questions, above) means opencode-go's key can exist in `auth.json`
  with no matching `credential` table row — R8's "label shown when a
  provider has >1 account, else provider name" rule resolves this today
  only by luck (one go account → provider name shown). Design must state
  where a merged account's label comes from when the db row is absent, or
  a second go-style account later renders with a blank label.
- **Stale threshold's value isn't in this doc.** The R12.1/backoff-ceiling
  constraint (Fetching, above) needs the actual number to check the ceiling
  against — pull it from `tasks/2026-09-06-dashboard-quota-band.design.md`.

Trusting, not independently re-verified by the advisor (its remit is
judgment, not fact-checking): every empirical claim above — the DB paths
and file sizes, `auth.json` holding the go key, `mapper.rs:184-185`'s
duration-classification behavior, no digit key bound in `interactions.md`.
These came from direct investigation on this machine and in the source
repos; if any turns out wrong, the resolution built on it reopens —
particularly the duration-not-slot rule, since several other decisions now
lean on it.

## Next Step

→ software-design (separate session; port from `~/ws/OpenQuota`
   `src-tauri/src/providers/{claude,codex,opencode}`, keep R3's boundary —
   now including the parse-keeps-all-windows amendment, the duration-not-slot
   window-identification rule, and the two-file opencode `discover` step
   above). **Next gate: design review, before any implementation starts** —
   bring the advisor the design doc, not the code.
