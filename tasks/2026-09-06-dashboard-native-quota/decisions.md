# Decisions — dashboard-native-quota

Append-only. Per-run scope; not promoted to any project-level store.

## 2026-09-07 — Native quota display cues

Considered: leave a missing or already-reset selected window looking like a
normal zero-use window, and show only the account label for multi-account
providers.

Chosen: derive selected-window availability at render time without adding a
`RowState`. After a successful snapshot, a missing selected window renders an
empty bar with `n/a`; a selected window whose `resets_at` is at or before now
renders an empty bar with `ended`; future and absent-reset windows retain the
existing percent/bar/countdown behavior. `last_success_at == None` remains
the higher-precedence NoDataYet case with a blank status. Multi-account
providers render `{provider_id}/{label}`, with the existing data-layer
account-key fallback supplying the label when needed; single-account
providers remain unchanged. At the normal 150-column layout, the full
qualified Codex labels fit; only a label constrained by the fixed name field
is truncated, and the provider prefix is preserved.

Why: window availability is local to the selected window and must not compete
with account-state glyphs such as `Paused`; `n/a` and `ended` distinguish an
omitted window from a period that has finished, while the provider prefix
keeps similarly named accounts identifiable in a narrow band.

Limitations: the existing width-degradation ladder may omit the status field
at narrow widths, just as it omits normal countdown text. Reversal: none
anticipated; revisit only if the quota API's reset semantics change.

## 2026-09-07 — Weekly expiry blocks the session view

Considered: continue showing the rolling 5h value after the weekly window is
missing, full, rate-limited, or ended; show the weekly `n/a`/`ended` cue in
session mode; or show an explicit red `quota over` session bar.

Chosen: after a successful snapshot, a missing, full, rate-limited, or
already-ended weekly window marks the session view as over quota too. Session
mode draws an empty 5h bar with a centered red cross and `quota over`, suppressing its percent and
countdown; weekly mode retains the more specific `n/a` or `ended` wording.
NoDataYet remains higher precedence and stays blank.

Why: the 5h number can look usable even though the account cannot make a
request once its weekly entitlement has expired. The centered cross makes the
state legible at a glance, while `quota over` states the account-level
consequence without conflating it with the weekly window's own reason. The
provider-reported status is retained in the provider-agnostic window model,
not handled by an OpenCode Go branch in the renderer.

Limitations: this assumes a successful provider snapshot's missing or ended
weekly window means the account cannot use its session allowance. Reversal:
if another provider is shown to report an ended weekly window while retaining
usable session access, introduce an explicit provider capability/entitlement
signal instead of applying the generic rule.

## 2026-09-06 — WindowKind disambiguation fix (pre-code, advisor finding)

Considered: keep design §6's literal "identify by duration" rule as written.
Chosen: `WindowKind::Other(WindowKey)` with `WindowKey::Named(&str)` for a
provider's own field name (Claude's `seven_day_sonnet`/fable, OpenCode Go's
`monthly`) and `WindowKey::Duration(u64)` reserved for Codex's anonymous
slots whose duration is present but unrecognized. Why: Claude returns three
distinct windows all declaring `period_seconds = 604800`
(`seven_day`/`seven_day_sonnet`/`weekly_scoped`) — a purely duration-keyed
map collides on all three and silently drops two, exactly the failure R3
exists to prevent. The real invariant is "never disambiguate by array
position," not "identify by duration" — duration is only the fallback for a
provider that names nothing. Limitations: each provider's `parse()` now
carries the judgment of which field is Session/Weekly by name (Claude,
OpenCode Go) vs. by duration-on-anonymous-slot (Codex only) — slightly more
provider-specific logic than the original one-rule version, but the
alternative silently drops user-visible data. Reversal: none anticipated;
revisit only if a future provider needs a third disambiguation strategy
neither name nor duration covers.

## 2026-09-06 — T01 confirmed built against the pre-fix WindowKind, rework ordered

Considered: whether foundation-coder's `WindowKind::Other(i64)` +
hardcoded `Fable` variant (its actual build, reported before the
WindowKind correction message was processed) technically collides for
Claude's known three 604800s windows. Checked: it doesn't collide today
(`Fable` is its own enum variant, distinct from `Weekly` and from
`Other(604800)`) — but it fails R3 structurally: `Fable` bakes a
Claude-specific vocabulary term into the shared, provider-agnostic
`model.rs` type, and any future provider needing a second named
same-duration window would require editing this shared enum again, which
is exactly the "touches existing code" failure R3 exists to prevent (design
§8's change test). Chosen: rework ordered to the `WindowKey::Named/Duration`
form from the earlier decision entry; `Fable` folds into
`Other(WindowKey::Named("fable"))`. Limitations: one extra coder round-trip
on T01 before gate 1. Reversal: none — this is a correctness requirement,
not a preference.

## 2026-09-06 — design §6's own R7 "safe by default" claim is wrong (supersedes design doc)

Considered: design §6's stated R7 construction — "`serde_json::from_str`'s
own error carries a line/column, not the string being parsed — safe by
default." T01 implemented this claim faithfully (`ParseError::InvalidJson(String)`
populated via `.to_string()` on the serde error). Chosen: the claim is false
and is superseded here. `t01-reviewer` (independent, opus) tested it
empirically rather than reasoning about it: a serde_json **syntax** error's
`Display` gives line/column only, but a **data-type** error's `Display`
(`serde::de::Unexpected::Str` and similar) embeds the offending input value
verbatim —
`invalid type: string "sk-ant-SECRET-abc123", expected u64 at line 1 column 32`.
Why this matters beyond T01: T02/T03/T04 all construct `ParseError`s from
their own provider JSON and would read design §6's clause as license to do
the same unsafe `.to_string()` — T03 especially, since it parses the
opencode credential blob carrying both `access` and `refresh`. Fix: no error
variant anywhere in `quota/` may carry a serde error's `.to_string()`/
`Display` output; `ParseError::InvalidJson` becomes structural
(`{ line: usize, column: usize }` via `serde_json::Error::line()`/`column()`),
and this rule is stated directly in T02/T03/T04's contracts before they
start, not left implicit as a hope that they'll independently distrust
design §6. Limitations: none — strictly closes a real leak path.
Reversal: none anticipated; if a future serde version changes this
Display behavior, re-verify empirically before trusting it either way.

## 2026-09-06 — Provider trait uses `async-trait`, not native async fn in traits

Considered: native `async fn` in trait methods (stable since Rust 1.75,
which this crate already targets) vs. the `async-trait` crate. Chosen:
`async-trait`. Why: design §5 recommends Candidate A specifically because
adding provider #4 costs "one new module + one registry line," which
requires the scheduler to hold providers as `Box<dyn Provider>` in a
registry, not as a hand-written enum with a match arm per provider (that's
Candidate B, rejected in §4 for failing the same change test on day one of
provider #4). Native `async fn` in a trait is not object-safe — it can't be
used behind `dyn Provider` without manual `Pin<Box<dyn Future<...>>>`
boilerplate, which `async-trait` generates automatically. `discover()` and
`parse()` stay plain sync methods (design: file/db reads go through
`spawn_blocking` at the call site; `parse()` is a pure function) — only
`fetch()` is `async`. Limitations: one small additional dependency, boxes
each fetch's future (negligible cost at 5-minute polling cadence).
Reversal: revisit only if the scheduler ends up not needing dynamic dispatch
across provider types, which nothing in the design suggests.

## 2026-09-06 — last_success_at=None guard applies in every RowState, not just Active

Considered: deriving `NoDataYet` only as `last_success_at.is_none() &&
state == Active` (T01's existing framing) and leaving staleness/countdown
arithmetic to handle `None` however was natural (e.g., treating it as
infinitely old). Chosen: staleness and the countdown both require
`last_success_at.is_some()` in every `RowState`, not only `Active` — added
to T05/T06 acceptance criteria. Why: a token already expired at startup
pauses the account before any fetch succeeds (`Paused` with
`last_success_at == None`), and any `Unusable` credential never fetches at
all, so it never has a successful fetch — both are real, common reachable
states with `None`, not edge cases. Treating `None` as "infinitely old"
would dim a plain `Active` row on its first poll at startup, the exact
"misrendered as stale" failure design §6 forbids, arriving through
arithmetic instead of the state enum. Limitations: none — the guard is one
condition checked in one place per task. Reversal: none anticipated.

## 2026-09-06 — refresh token exclusion (advisor finding, pre-T03)

Considered: deserializing the opencode credential row as-is (`{type,
methodID, refresh, access, expires, metadata}`) into a full-shape struct.
Chosen: T03's deserialize target declares only `access`, `expires`, and
`metadata.accountID` (plus label source) — `refresh` is never given a field,
so serde drops it and it never exists in process memory. Why: the row
carries two secrets, not one; `refresh` is longer-lived and more dangerous
than `access`, and design §6's R5/R7 constructions were written assuming a
single token. Not deserializing it is a stronger form of R5's "structurally
absent" property than merely not calling a refresh endpoint. Limitations:
none — this is strictly the safer and equally simple choice. Reversal: none
anticipated.

## 2026-09-06 — opencode credential schema correction (empirical, pre-T03/T04)

Considered: design §6/§7's assumed schema (`chatgpt_account_id`/`access_token`
columns, JWT `exp`-claim decode for proactive expiry). Chosen: verified
directly against `~/.local/share/opencode/opencode.db` — the `credential`
table has one `value` column, a JSON blob: `{type, methodID, refresh, access,
expires, metadata: {accountID}}`. `expires` is an ms-epoch integer already
present, same shape as Claude's `expires_at` — no JWT decode needed at all.
Confirmed for both `littleluck` (expires 2026-09-09) and `biztier` (expires
2026-09-11) rows. Why: simpler and more reliable than the JWT-decode path
design §7 flagged as unconfirmed — resolves that open assumption outright
rather than falling back to reactive-only detection. Limitations: none — this
is strictly better than the assumed path. Reversal: if opencode ever stops
populating `expires` on this credential type, Codex-via-opencode drops to
reactive-only detection (401 ⇒ `Paused`), same fallback design §7 already
named.

## 2026-09-06 — T01 gate 1 approved; `StoreUnreadable(String)` required closed-type fix before T03

Considered: leaving `DiscoverError::StoreUnreadable(String)` as-is — it's
safe today by documented convention (names its three permitted sources,
bans `serde_json::Error` explicitly) and by a real test that forces the
actual SQLite failure mode. Chosen (advisor, gate 1): still required to
become a closed reason type before T03 starts, matching
`SchemaMismatchReason`'s shape. Why: T01's whole point is making R7 true by
construction, not by convention — a bare `String` field compiles no matter
what's put in it, and T03 is the task most likely to construct this error
from a failed opencode credential read (the row with both `access` and
`refresh`). Same defect class as #13 (the serde `.to_string()` leak), one
variant over; cheap to close now, three provider tasks deep later.
Limitations: none. Reversal: none anticipated. Gate 1 itself is APPROVED
without waiting on this fix — T01 commits as-is; this lands as a follow-up
before T03 spawns, not a re-gate.
