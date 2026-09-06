# Dashboard native quota — Requirements

Source: grill-me session, 2026-09-06 (Ajeesh + Kai)
Status: PARTIAL — see Open Questions. Meant for a separate session.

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

- R8: One row per account: provider glyph + account label. Labels for the
  Codex accounts come from opencode's credential `label` column; the
  label-display rule built today stays (label shown when a provider has
  more than one account; otherwise the provider name).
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
- R11: The rendering rules shipped today stay: 13-cell bar, pace-based
  colour (amber when usage runs ahead of elapsed time by more than 15
  points, red at 90+), readable secondary-colour countdown text, stale
  dimming, width degradation ladder.

## Fetching

- R12: Each provider is polled on its own cadence, independent of the
  others; one provider failing or rate-limiting does not stop the others.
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

- [OPEN] Poll cadence. OpenQuota uses 5 minutes and the Claude endpoint was
  observed rate-limiting ("Live usage paused · retrying in about 4
  minutes"). Recommendation: 5 min per provider, exponential backoff on
  429, not discussed with Ajeesh.
- [OPEN] Claude's `fable` per-model weekly window and OpenCode's `monthly`
  window: not shown today; still not asked for. Leave out unless the
  weekly toggle should cycle through them.
- [OPEN] opencode database path. This session found the live credential
  table at `~/.local/share/opencode/opencode.db`; OpenQuota's code was
  reported as reading `~/.opencode/opencode.db`. Design must verify which
  path opencode2 writes on this machine and whether the legacy
  `auth.json`/`account.json` files still need reading.
- [OPEN] What the expired-token icon looks like (R6) and whether the row
  shows a short hint (e.g. `run claude`) — design's call, not decided.
- [OPEN] Whether the OpenQuota fork changes made today (codex label
  persistence, no own-account refresh) are still wanted. They only matter
  if OpenQuota keeps running; with R1 they are unrelated to the dashboard.

## Next Step

→ software-design (separate session; port from `~/ws/OpenQuota`
   `src-tauri/src/providers/{claude,codex,opencode}`, keep R3's boundary)
