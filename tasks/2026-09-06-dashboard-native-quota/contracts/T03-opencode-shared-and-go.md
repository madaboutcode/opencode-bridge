# T03 — shared opencode credential module + OpenCodeGoProvider

**Contract version** — 1

**Context** — goal: the two-file opencode credential read (db + `auth.json`),
shared by this task's own `OpenCodeGoProvider` and by T04's `CodexProvider` ·
who uses it: T04 imports this task's credential module · scale: one
opencode-go account + N OpenAI accounts on this machine · criticality:
medium-high — R7 explicitly calls out `auth.json` as a plaintext file someone
might dump while debugging; the merge-precedence rule is what keeps a future
opencode storage change from silently going quiet.

**Delivery profile** — `../delivery-profile.md` version 1 · task override: none.

**Boundaries** — owns: `crates/dashboard/src/quota/providers/opencode/*` (new
— both `credentials.rs` and the OpenCode Go provider file). Must not touch:
`provider.rs`, `model.rs`, `providers/codex/*` (T04 owns that, even though it
imports from here), `scheduler.rs`, `mosaic/quota_band.rs`.

**Conventions** — `cargo check -p dashboard` / `cargo test -p dashboard` must
pass. Port from `~/ws/OpenQuota/src-tauri/src/providers/opencode/{paths.rs,credentials.rs,client.rs,mapper.rs}`.
SQLite reads: `OpenFlags::SQLITE_OPEN_READ_ONLY`, via `spawn_blocking` per
design §6 Scheduler EXPECTS (even though that's scheduler's call site, the
read function itself must be blocking-safe to call that way).

**Skills to read and apply** — `writing-unit-tests`, `code-quality`.

**R7 correction (design §6's own claim is wrong — see `decisions.md`), highest
stakes in this run for this task specifically.** design §6 claims
`serde_json::Error`'s `Display`/`.to_string()` is "safe by default" for R7.
It isn't — a data-type error embeds the offending input verbatim, proven
empirically. This task parses the opencode credential blob directly — the
row holding both `access` and `refresh` — so a stringified serde error here
is the single highest-value leak path in the whole run. **Never construct a
`ParseError`/`DiscoverError` variant from a serde error's
`.to_string()`/`Display`, and never from a sqlite error's `Display` either
without checking first whether it can echo a bound parameter.** Use
`ParseError::InvalidJson`'s structural `{line, column}` fields or a closed
reason enum only.

**CORRECTION (verified directly on this machine, 2026-09-06)** — the
`credential` table has no `chatgpt_account_id`/`access_token` columns; there
is one `value` column holding JSON: `{type, methodID, refresh, access,
expires, metadata: {accountID}}`. `expires` is an ms-epoch integer already
present (same shape as Claude's `expires_at`) — expose it as a plain field,
do not decode `access` as a JWT (§7's assumption is moot). `metadata.accountID`
is the id T04 needs for its `ChatGPT-Account-Id` header. Confirmed for both
`littleluck` and `biztier` rows on this machine.

**R7/R5 addition (advisor, before this task starts): the row also carries a
`refresh` token — do not deserialize it.** The full JSON shape is `{type,
methodID, refresh, access, expires, metadata}`; `refresh` is a second,
longer-lived secret nothing in this feature needs. Whatever struct this task
deserializes that JSON into must declare only the fields actually used
(`access`, `expires`, `metadata.accountID`, and the label source) — let
serde ignore the rest by default (no `#[serde(deny_unknown_fields)]`, and no
`refresh` field "for completeness"). This keeps the refresh token out of
process memory entirely, a stronger form of R5's "structurally absent"
property than merely not calling a refresh endpoint.

**Acceptance — done when** — `credentials.rs` resolves the opencode data dir
(`OPENCODE_DATA_DIR` → `XDG_DATA_HOME`/opencode → `~/.local/share/opencode`);
reads the `credential` table (`integration_id = 'openai'`) and `auth.json`'s
`opencode-go.key`, both read-only; merge precedence is by account *kind*, db
wins when both exist for the same kind (generic, not `if kind == "opencode-go"`
hardcoded); label fallback to `account_key` when `label` is `None` and the
account isn't alone under its provider; a row with an unusable secret produces
`CredentialState::Unusable(reason)`, never a dropped row; db-missing → empty
list no error, db-unreadable → scoped `DiscoverError`. `OpenCodeGoProvider`
treats `rolling`/`weekly`/`monthly` as three independently-optional windows
(not an all-or-nothing `Result`); 401 → `FetchError::CredentialDead`; 403
`EntitlementError` → `FetchError::EntitlementMissing`. Unit tests over JSON/db
fixtures cover: normal response, a response missing `monthly`, the merge
precedence (db-wins and auth.json-fallback cases), an empty-secret row.

**Gate** — bare (conductor reads the diff + test output).

**Dependencies** — T01.
