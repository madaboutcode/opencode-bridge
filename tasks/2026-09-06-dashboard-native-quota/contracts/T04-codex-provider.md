# T04 — CodexProvider

**Contract version** — 1

**Context** — goal: implement `Provider` for OpenAI accounts registered in
opencode · who uses it: the scheduler, one instance per discovered OpenAI
account · scale: two accounts on this machine (`littleluck`, `biztier`) ·
criticality: medium-high — this is the one place the duration-not-slot rule
is load-bearing (design §6: an unrecognized-but-present duration must NOT
fall back to slot position).

**Delivery profile** — `../delivery-profile.md` version 1 · task override: none.

**Boundaries** — owns: `crates/dashboard/src/quota/providers/codex/*` (new).
May import (read-only, not edit) T03's
`crates/dashboard/src/quota/providers/opencode/credentials.rs`. Must not
touch: anything else under `providers/opencode/`, `provider.rs`, `model.rs`,
`scheduler.rs`, `mosaic/quota_band.rs`.

**Conventions** — `cargo check -p dashboard` / `cargo test -p dashboard` must
pass. Port from `~/ws/OpenQuota/src-tauri/src/providers/codex/{client.rs,mapper.rs}`.

**Skills to read and apply** — `writing-unit-tests`, `code-quality`.

**R7 correction (design §6's own claim is wrong — see `decisions.md`):** same
rule as T02/T03 — design §6's "serde_json errors are safe by default" claim
is refuted. Never construct a `ParseError`/`DiscoverError` variant from a
serde error's `.to_string()`/`Display`. Use the structural `{line, column}`
form or a closed reason enum.

**CORRECTION (verified directly on this machine, 2026-09-06) — §7's JWT
assumption is moot; the schema is simpler than assumed.** The opencode
`credential` table has no `chatgpt_account_id`/`access_token` columns —
there's one `value` column holding a JSON blob:
`{type, methodID, refresh, access, expires, metadata: {accountID}}`.
`expires` is a **ms-epoch integer already present directly**, same shape as
Claude's `expires_at` — no JWT decode needed at all. `metadata.accountID` is
the `ChatGPT-Account-Id` header value. `access` is the bearer token (happens
to have 2 dots/JWT shape, irrelevant since `expires` makes decoding it
unnecessary). Confirmed for both `littleluck` and `biztier` rows. T03's
credential module should expose `expires` and `accountID` as plain fields
from this JSON, not attempt JWT decoding — simplifies T03 too.

**Acceptance — done when** — one instance spawned per discovered OpenAI
account (account_key = `metadata.accountID`); `fetch()` sends
`ChatGPT-Account-Id: <accountID>` header; `parse()` classifies `primary_window`/
`secondary_window` by `limit_window_seconds` (18000→Session, 604800→Weekly);
slot-position fallback ONLY when the duration field is genuinely absent, never
when it's present-but-unrecognized (that case → `WindowKind::Other(WindowKey::Duration(seconds))`
per T01's corrected type); proactive expiry check reads the credential's
`expires` field (ms epoch) directly against `EXPIRY_MARGIN`, exactly like
Claude's — no JWT parsing. Unit tests over JSON fixtures cover: normal
primary=session/secondary=weekly, the absent-duration slot-fallback case, the
present-but-unrecognized-duration case (must NOT use slot position), an
account whose `expires` is inside the margin.

**Gate** — bare (conductor reads the diff + test output).

**Dependencies** — T01, T03.
