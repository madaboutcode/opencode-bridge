# Agentgrid review — FableReview (Fable model), 2026-09-08

Static (read-only) review with no runtime measurements and no code changed; findings 2, 8, and 19 warrant a timing measurement before acting on them.

Status note: a Knight-Rider animated stripe (feature A), title-bar selection (B), and close/reclaim-session (C) were implemented *after* this review — so findings referencing the 50 ms tick or the selection visuals postdate those changes.

All paths are under `/Users/ajeesh/projects/madaboutcode/opencode-mcp/crates/dashboard/src/` unless stated.

# USAGE MAP

**Startup** (`main.rs`): `agentgrid claude-hook` short-circuits to the hook helper (`main.rs:38-40`). Otherwise: tokio runtime → opencode pairing + `/api/health` before terminal takeover, fatal on failure (`main.rs:58-64,155-163`) → Claude Unix listener bind, non-fatal, error printed to stderr and then hidden by the alt screen (`main.rs:73-79`) → **blocking** quota discovery pass incl. macOS Keychain + SQLite (`main.rs:85` → `quota/mod.rs:38`) → opencode adapter spawned (`main.rs:87-96`) → `shell::run` owns the thread (`main.rs:102`).

**Loop** (`shell/app.rs:333-367`): drain snapshot channel → `render` (reclassify from scratch every frame, `app.rs:209`) → `event::poll` at 250 ms, or 50 ms whenever any non-Permission needs-you tile is on screen so the Knight-Rider stripe animates (`app.rs:43,50,113-119,214-222`). Only `KeyEventKind::Press` handled; resize is implicit via `terminal.draw`.

**Keys** (`shell/keys.rs:52-75`): `q`/`Esc`/`Ctrl-C` quit; `?` help; `j k ↑ ↓ ← →` move selection; `] [` window ±5m; `} {` ±1m; `0` reset 15m; `a` show-all; `w` quota 5h↔weekly; `r` quota refresh; `Enter` → Noop (trace view cut, `keys.rs:44-45`). Window clamps 1–60m (`shell/window.rs:8-12`). Help overlay is a static table (`shell/help.rs:17-30`) that replaces the whole screen (`app.rs:198-206`).

**Screen** (`mosaic/mod.rs:133-263`): header row (`↪ sessions · N projects · M sessions`, right side `● need you / ▶ running`, `mod.rs:302-346`) → body of squarified project regions (rounded box, project name in identity color is the only colored element, `frame.rs:199-301`; `+N` idle/overflow count in the top border, `frame.rs:283-293`) → session tiles, max 3/project, ordered question/permission → nudge (longest wait first) → running; idle sessions never get a tile (`layout.rs:202-214,412-423`) → tile = left stripe in state color, title row with harness icon/label + right-aligned `glyph word age`, `└ nick` + 12-cell sparkline, then Running: current action + recent actions; Waiting/Permission: tail-kept assistant text as elastic block; then subagent rows and `you:` (`block.rs:409-741`) → quota band above the footer, 2 accounts/row, `glyph name 5h ━━━──── 42% · 1h03` (`quota_band.rs:165-255,456-522`), hidden when no accounts → footer key bar `j/k ] a ? q` + `window 15m · N live · M idle` (`mod.rs:348-409`). Below 40×12: `terminal too small` only.

**Data flow**: adapters push whole `SessionSnapshot` upserts or `Gone` on one unbounded channel (`adapter.rs:25-32`). opencode adapter = 60 s REST sweep + SSE with 500 ms→30 s backoff (`opencode/mod.rs:50,57,120-202`); state = `question` tool → NeedsYou/Question, else running by wire timing, else NeedsYou with `looks_like_question` → Question/Nudge — the opencode adapter never emits Idle (`opencode/reconcile.rs:105-142`). Claude adapter = 15 hook events over a Unix socket → `state.rs` state machine; top-level `Stop` always → NeedsYou (Question via heuristic, else Nudge), `PermissionRequest` → Permission cleared by any event with the same `tool_use_id`, `SessionEnd`/`SubagentStop` → Gone (`claude/state.rs:237-544`). Core `LiveState` keeps latest per `SessionId` and claims nicknames (`shell/live.rs:62-85`); `reclassify` demotes to Idle when `now - last_updated > W`, widened by freshest child, and promotes a parent with a running child (`shell/reclassify.rs:53-107`). Idle is the *only* staleness mechanism; nothing is ever evicted except on `Gone`.

# FINDINGS — ranked, most valuable first

## Larger changes

**1. A dead opencode server is indistinguishable from "nothing happening"** — UX / correctness
`opencode/mod.rs:151` and `:197`: sweep and SSE-connect failures go to `eprintln!`, which the alternate screen hides. `refresh_session`'s `get_session` failure returns silently (`:270`). Nothing in `shell/` or `mosaic/` knows about connection state (grep for offline/disconnect/health finds nothing). Result: sessions freeze, demote to Idle after W, and the R9 empty-state panel says "No sessions updated in last 15m — press ] or a", which is wrong advice. Same for the Claude listener: bind failure is printed before the TUI starts and then lost (`main.rs:73-79`). Spec `client.md` R4 says nothing about server-down behavior (verified: no R-number covers it).
Direction: add a harness-health signal alongside `SessionEvent` (a `HarnessStatus { kind, state, since }` event or a separate `watch`), render `opencode ✕ 3m` / `claude hooks: off` dim in the header's right group, and change the empty-state copy when a harness is down. Add an R-number under `client.md` R4.

**2. One hung Claude quota request stalls every provider and the `r` key** — correctness
`quota/providers/claude/mod.rs:50`: `reqwest::Client::new()` with no timeout; Codex and OpenCode Go both set 8 s connect / 15 s total (`codex/mod.rs:47-52`, `opencode/mod.rs:37-42`). `quota/scheduler.rs:730-736` awaits each account's `tick` sequentially, and the `select!` that services `r` (`:761`) is not reached while a tick is in flight. reqwest has no default timeout, so a stalled TCP connection blocks the band indefinitely with no visible symptom until rows go `stale` at 10 min.
Direction: quick part — same timeouts on the Claude client. Better — `futures::future::join_all` over due ticks (or per-provider tasks) so a slow provider cannot block the others.

**3. Tile selection exists but cannot do anything** — UX
`keys.rs:63-64` binds six keys to move a selection; `Enter` is Noop (`keys.rs:73`); the selection only paints `▸` and an accent stripe (`block.rs:508-514`). The footer's first hint is `j/k move` (`mosaic/mod.rs:349`), so a new user tries it and finds a cursor with no verb. The help overlay says `Enter: not available in this release` (`help.rs:19`).
Direction: pick one. (a) Give the selection a cheap verb: `Enter` toggles a detail pane showing the selected session's full assistant text / recent actions / user prompt (all already in the snapshot — no new adapter work; spec `layout.md` R5.3's tail-kept elastic block is exactly the thing users will want to read in full). (b) Or remove `j/k` from the footer until it does something. I recommend (a); it is the smallest thing that makes the existing navigation code earn its place.

**4. Quota failures are invisible; an unreadable credential store looks like "not configured"** — UX
`scheduler.rs:554` and `:628` drop `DiscoverError` with `continue`; `tick` discards `_store_unreadable` (`:499,:518`); `quota_band.rs:330-350` deliberately renders non-Active states as a bare glyph with no text. A fetch failure shows nothing until the 10-minute `stale` suffix (`quota_band.rs:60,502-505`), and a provider whose Keychain/SQLite read fails is simply absent from the band.
Direction: carry `consecutive_failures` and a short `last_error` category (`keychain`, `sqlite`, `HTTP 500`, `timeout`) in `AccountQuota`; show it in the existing 10-wide status field, and render a discover-failed provider as a row with `✕ keychain` instead of omitting it.

**5. Push-only Claude sessions are never released; nicknames and cache entries leak** — correctness
`shell/live.rs:76-79`: sessions leave `LiveState` only on `Gone`; for Claude that is only `SubagentStop`/`SessionEnd` (`claude/state.rs:536-544`). A Claude process that dies (or whose `SessionEnd` hook is dropped under R16 load) stays forever as Idle, holds its naming seat (`naming/claim_map.rs:339-344` releases only on `Gone`), and its `ProjectIdentityCache` entry (`project_identity.rs:76-100`, no eviction). `visuals.md` R6.8 explicitly requires both claim layers to release on staleness; `client.md` R1.7 leaves the threshold `[REVIEW: OPEN]`.
Direction: core-side eviction — after a session has been Idle for a fixed multiple of the max window (e.g. 4 h, harness-agnostic), synthesize `Gone` in `LiveState::apply_events` so naming and cache release through the existing path. Close R1.7 with that value.

**6. Help overlay freezes the app underneath and truncates on short terminals** — UX
`app.rs:198-206` returns before reclassify/render, so `last_order` (`app.rs:261`) is stale when the overlay closes; `help.rs:61,71` clamps the popup to `area.height - 2` and the `Paragraph` silently cuts the tail bindings (13 lines + title + footer needs ≥17 rows); no too-small check. `interactions.md:111-119` requires an overlay, not a screen replacement.
Direction: draw the mosaic first, then `ratatui::widgets::Clear` + the popup on top; keep the loop's normal tick; drop the fixed 48-column width in favor of content width + 4.

**7. Truncation counts chars, not display columns** — visual / correctness
`mosaic/text.rs:8-22` and every width budget (`frame.rs:236,245,250,266`, `mod.rs:326,403`, `block.rs:534,549,564,759`, `quota_band.rs:251,288`) use `.chars().count()`. Claude's `last_user_prompt`/`final_assistant_text` and opencode titles routinely contain CJK, emoji, or combining marks; each wide char overflows one column, misaligning the right-aligned state block and the sparkline. No panic (ratatui clips), just wrong layout.
Direction: `unicode-width` 0.1.14 is already in `Cargo.lock` via ratatui, so adding it is a direct dep with zero new transitive code; switch `truncate_ellipsis` and the budgets to `UnicodeWidthStr::width`.

**8. 20 Hz full re-render whenever a waiting tile exists** — code quality / battery
With the adaptive poll, any Nudge/Question tile (the dominant state) puts the loop at 50 ms (`app.rs:214-222`). Each frame: clone the whole session map (`live.rs:102-104`), rebuild the view model cloning every string incl. `files` that nothing renders (`view.rs:198-213`), deep-clone `BodyLayout` even on cache hit (`layout.rs:550`, signature rebuilt at `:506-515`), re-`strip_markdown` and re-wrap every waiting tile's text (`block.rs:6-10,199-221,296-325`). `overview.md` R2 asks for responsiveness "without busy-waiting the CPU".
Direction: measure first (time `App::render` under a fixture with 8 sessions). Then either cache the view model + wrapped text keyed on a snapshot generation counter bumped in `apply_events`, or accept 100 ms for the stripe (an 1800 ms bounce is smooth at 10 Hz) — the second is a one-constant change.

## Quick wins

**9. Every project with an idle session loses a blank row** — visual
`layout.rs:426-427` reserves `ph - 2` tile rows when `idle_count > 0 || overflow_count > 0`, but `bottom_row_rect` is never drawn — `frame.rs:95` only reports it; the `+N` count moved to the top border (`frame.rs:74,283-293`). `layout.md:131` (R5.2) still says the bottom row carries `+N idle`. Delete the reservation and `bottom_row_rect`, update R5.2.

**10. `files_touched` is collected, shipped, spec'd, and never rendered** — UX / code quality
Populated by opencode (`opencode/session_state.rs:79-80`), sent in every snapshot (`reconcile.rs:156`), cloned per frame (`view.rs:209`), consumed by nothing in `mosaic/` (only reader is that clone). `layout.md` R5.3 running block 6 specifies `files: a.rs, b.rs` dim ≤2 rows. Either render it in the running extended body after recent actions (`block.rs:628-642`) or drop the field.

**11. Footer omits `[`, `0`, `w`, `r`** — UX
`mosaic/mod.rs:348-354`. The quota band sits directly above the footer with no hint that `w` flips it and `r` refreshes it. Add `w 5h/wk  r refresh` when `band_height > 0`, and show `[ ]` as a pair.

**12. Codex reset value can panic the scheduler task** — correctness
`quota/providers/codex/mapper.rs:111-112`: `now + ChronoDuration::milliseconds((seconds * 1000.0) as i64)` — chrono's `Add` panics on out-of-range; the panic kills `run_loop`, the `watch` freezes at its last value, and the band shows nothing wrong until `stale`. Related: `scheduler.rs:443,535` `.expect` on `spawn_blocking` join handles — any provider panic in `discover()` kills all quota permanently. Use `checked_add_signed` (drop the window on `None`) and map `JoinError` to `FetchError::Failed`.

**13. Percent unclamped for Claude and Codex** — visual
`claude/mapper.rs:108` and `codex/mapper.rs:117` store `used_percent` verbatim (only finiteness checked); `opencode/mapper.rs:63` clamps. `quota_band.rs:685` formats into `{:>4}`, so `1000%` or `-15%` shifts the whole cell. Clamp in `QuotaWindow` construction, once.

**14. A failed `list_messages` silently turns a Question into a Nudge and blanks the tile body** — correctness
`opencode/mod.rs:132` `if let Ok(msgs)` (and `:275` `.ok()` on the fast path): missing messages → `final_assistant_text: None` → `reconcile.rs:130-133` picks `Nudge`. The tracked state has the previous text; keep it on fetch failure instead of overwriting, and log once.

**15. `RED` duplicated outside the palette; `●` hardcoded** — code quality
`quota_band.rs:62` `Color::Rgb(0xf7,0x76,0x8e)` is byte-identical to `palette::STATUS_PERMISSION` (`palette.rs:56`) — the only `Color::` literal outside `palette.rs`, against the rule in `crates/dashboard/CLAUDE.md`. `block.rs:187` hardcodes the waiting glyph `"●"`. Move both to `palette.rs`.

**16. Help title says "opencode dashboard"** — visual
`help.rs:41`. Binary is `agentgrid` and it watches Claude too.

**17. Stale comment claims a spec drift that was already fixed** — code quality
`keys.rs:47-51` says `interactions.md`'s R8 table still lists `w` as reset; `docs/specs/dashboard/interactions.md:160-163` already carries the correction. Delete the comment.

**18. `TILE_MIN_W`/`TILE_MIN_H` declared, never read** — code quality
`layout.rs:43-44`; degradation is gated entirely by `block.rs`'s own width thresholds (`block.rs:440,461,484,582`). Delete them or enforce them; `layout.md` R5.5 is itself `[REVIEW: OPEN]`.

**19. Startup blocks on Keychain/SQLite before the terminal opens** — UX
`main.rs:85` → `discover_all` runs the macOS Keychain read (`claude/credentials.rs:123`) synchronously on the main thread; a Keychain prompt or locked db delays first paint with no feedback. The band already renders a no-data-yet state, so run discovery as the scheduler's first background pass.

**20. `kill <pid>` leaves the terminal in raw/alt-screen mode** — correctness (documented gap)
`shell/terminal.rs:6-15`. tokio is already a dependency; enabling its `signal` feature (no new crate) and racing `SignalKind::terminate()` against the loop restores the terminal. `overview.md` R2 says "killed" is covered; today it is not.

**21. Quota band clips trailing accounts silently** — visual (minor at real scale)
`quota_band.rs:211-214` breaks at `rect.height`; `mod.rs:182` caps `band_height`. With >4 accounts on a short terminal, rows vanish with no `+N` marker. Fine at ≤4 accounts; add a `+N more` in the last row if account count grows.

**22. Docs drift** — code quality
`claude/DESIGN.md:174-176` says the tracked record stores `attention`; the code stores `turn_started`/`turn_ended`/`idle_since` and projects it (`state.rs:188-210,720-730`). The quota band's visual content has no R-number anywhere (`interactions.md:32-36` admits this). Both should be written down before the next quota change.

## Note on the Knight-Rider stripe

Read only briefly, as asked. It is correctly scoped to non-selected Waiting tiles (`block.rs:445`) and excluded for Permission (`app.rs:217-220`). Its only cost is finding 8: it makes the 50 ms loop the *common* state, so the per-frame allocation work that was harmless at 4 Hz now runs at 20 Hz.

## What I verified vs. relied on

Every `file:line` above was read directly by me (spot-check batches after the Explore reports), except the per-frame allocation inventory in finding 8 items `layout.rs:506-515,550` and the palette hardcoded-glyph list in finding 15, which come from the mosaic Explore agent's grep and I did not re-open line by line. No runtime evidence was gathered — this is a static review; findings 2, 8, and 19 would benefit from a timing measurement before acting.
