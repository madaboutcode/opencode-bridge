# T02 — ClaudeProvider

**Contract version** — 1

**Context** — goal: implement `Provider` for Claude Code's own login · who
uses it: the scheduler (T05), registered by account discovery · scale: one
account on this machine · criticality: medium — self-contained module, R3
isolation means a bug here can't affect other providers.

**Delivery profile** — `../delivery-profile.md` version 1 · task override: none.

**Boundaries** — owns: `crates/dashboard/src/quota/providers/claude/*` (new).
Must not touch: `provider.rs`, `model.rs` (T01, consume only), other
`providers/*` dirs, `scheduler.rs`, `mosaic/quota_band.rs`.

**Conventions** — `cargo check -p dashboard` and `cargo test -p dashboard`
(this task's new fixture tests) must pass. Port from
`~/ws/OpenQuota/src-tauri/src/providers/claude/{auth.rs,mapper.rs}` — read
before writing, this is a port, not a fresh design.

**Skills to read and apply** — `writing-unit-tests` (fixture-based `parse()`
tests per design §8's testability test).

**R7 correction (design §6's own claim is wrong — see `decisions.md`):**
design §6 asserts `serde_json::Error`'s `Display`/`.to_string()` is "safe by
default" for R7. It isn't — `t01-reviewer` proved a data-type error embeds
the offending input verbatim (only a syntax error gives line/column only).
**Never construct a `ParseError`/`DiscoverError` variant from a serde
error's `.to_string()`/`Display`.** Use `ParseError::InvalidJson`'s
structural `{line, column}` fields (via `serde_json::Error::line()`/
`.column()`) as T01 now provides, or a closed reason enum — never a `String`
built from the error's own message or from any raw response/credential-file
content.

**Acceptance — done when** — reads `$CLAUDE_CONFIG_DIR/.credentials.json`
(default `~/.claude`) and the macOS Keychain service `Claude Code-credentials`
per design §6's ClaudeProvider contract; `parse()` retains `five_hour` →
Session, `seven_day` → Weekly, `seven_day_sonnet` → Other("sonnet"), the
`weekly_scoped` Fable entry → Other/Fable, keyed by declared duration; proactive
expiry check against `EXPIRY_MARGIN` from the credential file's `expires_at`;
401/403 → `FetchError::TokenExpired`; unit tests over JSON fixtures (ported
from OpenQuota's own `mapper.rs` test module) cover at least: normal response,
missing sonnet window, expired-margin credential.

**Gate** — bare (conductor reads the diff + test output).

**Dependencies** — T01.
