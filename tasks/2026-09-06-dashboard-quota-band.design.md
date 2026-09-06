# Dashboard quota band — Spec and design

Ask (Ajeesh, 2026-09-06): "an aesthetic section with quotas (progress bars,
thin, sleek) — 5h and weekly quotas for Claude Code and Codex/OpenCode".
Recon: `tmp/ux-audit/quota-recon.md`.

## Source

OpenQuota (Tauri app, `~/ws/OpenQuota`) already polls every provider's OAuth
usage API every 5 minutes and writes the result to SQLite:

- Path: `~/Library/Application Support/io.github.deviffyy.openquota/openquota.db` (WAL mode).
- Table `provider_snapshots(provider_id TEXT PK, payload TEXT, refreshed_at TEXT, identity_key TEXT)`.
- `payload` JSON: `{ providerId, plan, quotas: [ { id, label, usedPercent, resetsAt (RFC3339), periodSeconds, ... } ], ... }`.
- Rows seen: `claude` (session, weekly, fable), `codex` and `codex@<hash>` (session, weekly), `opencode` (session, weekly, monthly).

The dashboard reads this file, read-only, every 30 s. It never calls the
usage APIs and never touches tokens. If the file is absent or unreadable the
band is not drawn. This is the whole reason to read the cache: zero
credential surface in the dashboard.

## Spec (what a reader sees)

A band directly above the key-bar footer, full width, two providers per row,
`ceil(n/2)` rows, no frame, one blank gutter row above it:

```
 ❊ claude   5h ━━━━━━━──────  60% · 1h03    wk ━━━━─────────  27% · 1d11h      ⌬ codex    5h ─────────────   0% · 5h       wk ━━───────────  17% · 4d19h
 ◍ opencode 5h ─────────────   0% · 4h59    wk ━━━━━━━━━━━━━ 100% · 1d03h      ⌬ codex 2  5h ─────────────   0% · 5h       wk ━━━━━━━──────  58% · 3d07h
```

Per provider cell (left-aligned in a 75-cell column at 150 wide; column = inner_width/2):
- harness glyph + name padded to 9: `❊ claude`, `⌬ codex`, `◍ opencode`. Glyphs: claude = existing `harness_glyph("claude")`; codex = `⌬` U+232C; opencode = existing Nerd glyph, `◍` U+25CD in Plain. Second account of the same provider: name + ` 2`, ` 3` … in first-seen order of `provider_id`.
- two bars, `5h` then `wk`, each: label, one space, 13-cell bar, one space, percent right-aligned in 4 (`  60%`), ` · `, reset countdown.
- bar: filled cells `━` (U+2501), empty cells `─` (U+2500) in TEXT_DIM. Filled count = round(pct/100*13).
- fill colour: TEXT_SECONDARY under 70; waiting amber `#e0af68` at 70–89; blocked red `#f7768e` at 90+. Percent text takes the same colour; labels TEXT_DIM; provider name TEXT_PRIMARY.
- countdown to `resetsAt`: `<1h` → `37m`; `<24h` → `1h03`; else `1d11h`. Past → `now`.
- Only quota ids `session` (shown as `5h`) and `weekly` (`wk`) are drawn. Scoped/monthly limits (`fable`, `monthly`, spark) are not (open item).
- stale (`refreshed_at` older than 10 min, matching OpenQuota's own rule): the whole provider cell in TEXT_DIM and ` stale` appended after the name.
- Width: if a column is narrower than 66 cells, drop the countdown (`· 1h03`); narrower than 52, drop the `wk` bar and show only 5h; narrower than 30, hide the band entirely. No truncation mid-bar.
- Band absent (no DB, no rows): no rows reserved; the mosaic gets the space.

## Design

### 1. `src/quota/mod.rs` (+ `store.rs`, `view.rs`) — reader, no UI

```rust
pub struct QuotaWindow { pub used_percent: f32, pub resets_at_ms: Option<i64> }
pub struct ProviderQuota {
    pub provider_id: String,          // "codex@a53ea916" verbatim
    pub provider: String,             // "codex" (before '@')
    pub plan: Option<String>,
    pub session: Option<QuotaWindow>, // quotas[id=="session"]
    pub weekly: Option<QuotaWindow>,  // quotas[id=="weekly"]
    pub refreshed_at_ms: i64,
}
pub fn default_db_path() -> Option<PathBuf>;   // $DASHBOARD_OPENQUOTA_DB override, else the macOS path above
pub fn read_all(db: &Path) -> Result<Vec<ProviderQuota>, QuotaError>;  // one SELECT, parse payload JSON, order by rowid
pub fn spawn_poller(db: PathBuf, every: Duration) -> watch::Receiver<Option<Vec<ProviderQuota>>>;
```

- rusqlite with `bundled` feature, opened `OpenFlags::SQLITE_OPEN_READ_ONLY | NO_MUTEX`; WAL reads need no special handling.
- `resets_at` parsed from RFC3339 with fractional seconds and `Z`/offset (small hand parser or the `time` crate with `parsing`; pick whichever is already cheaper for the workspace). Unparseable → `None`.
- Poller: `tokio::spawn`, reads every 30 s, publishes `Some(rows)` on success, `None` when the file is missing or the read fails (band hides). `main.rs` starts it next to the adapters and hands the receiver to `App`.
- Tests: fixture DB built in-test with rusqlite in a tempdir (schema above, 4 payloads modelled on the real rows, one with a bad JSON payload → skipped, one with `resetsAt` in an odd format → `None`); `read_all` order and field mapping; missing file → `Err`.

### 2. `src/mosaic/quota_band.rs` — render

- `pub fn height(cols: u16, providers: &[ProviderQuota]) -> u16` (0 when hidden per the width rules or empty; else `1 + ceil(n/2)` counting the gutter row).
- `pub fn draw(f, rect, providers, now: Timestamp)`.
- `mosaic::draw` gains `quotas: &[ProviderQuota]`; it subtracts `height` from the body before layout, places the band between body and footer. `examples/mosaic_dump.rs` passes a fixture of 4 providers (values from the real rows above, `refreshed_at` = now) so the design-center golden shows the band; the other goldens pass an empty slice.
- Countdown formatting and the glyph/colour thresholds live in small pure fns with unit tests (37m / 1h03 / 1d11h / now; 69→secondary, 70→amber, 90→red; 13-cell fill rounding at 0, 50, 100).
- Width-degradation tests at 150, 120, 100, 56 columns.

### Ownership
- `quota-source` (coder): §1, Cargo.toml dep, main.rs wiring stub behind a fn `App::set_quota_rx`. Starts now.
- `quota-band` (coder): §2, after spark-render has finished with mod.rs/app.rs.

## Open items
- Show scoped limits (Claude Fable weekly, OpenCode monthly) as a third bar when present? Not in the ask; left out.
- Name for second Codex account: `codex 2` is a placeholder; OpenQuota shows a hash. Ajeesh to decide if a nicer label exists.
