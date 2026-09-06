# Fix: unconditional 250ms redraw burns idle CPU

## Status: DONE (corrected scope)

Implemented as Task 3 only (the wrap cache). Tasks 1-2 (gating
`terminal.draw()` itself) were retracted mid-implementation: `TICK`'s own
doc comment (`shell/app.rs:36-39`) and `layout::LayoutCache`'s doc comment
both say every tile must redraw fresh every ~250ms so elapsed-time strings
keep advancing even with zero events — skipping the draw call would have
frozen every session's age/elapsed-time text between real events. That's a
real regression this plan would have shipped if built as originally
written. See the retraction notes inline below and in Tasks 1-2.

What shipped instead, all in one commit-sized change: `ladder::WrapCache`
memoizes `wrap_tail_multiline(&s.assistant_text, ...)` per session
(`ladder.rs`), and — since threading a second cache parameter through
`render::draw` pushed it to 8 args and tripped clippy's
`too_many_arguments` — both `LayoutCache` and `WrapCache` were bundled into
one `mosaic::RenderCaches` struct owned by `App`. Touched files beyond the
original File Tree: `mosaic/render.rs`, `mosaic/mod.rs`, `shell/nav.rs`,
`examples/mosaic_dump.rs` (all call/construction sites for `draw`).

Verified: 192 `dashboard` tests pass (3 new — cache hit skips recomputation
via a test-only call counter, cache miss on text change, cache miss on
width change), `cargo clippy` and `cargo fmt --check` clean. NOT yet done:
Task 4's live re-profile against a real running instance — the fix is
proven by unit test, not yet re-measured with `sample` on a live process.

## Purpose

A live instance (`target/debug/dashboard`, PID 77990) measured at 4-6% CPU
sustained while idle, ~10% averaged over 63 hours uptime. Root cause,
confirmed by a 3-second `sample` of the live process (2458 samples): 94% of
time is correctly idle-blocked in `crossterm::event::poll` → `kevent`. The
remaining ~6% is `shell/app.rs`'s main loop calling `terminal.draw()`
unconditionally every 250ms tick regardless of whether anything changed
(`app.rs:194-221`), and of that render cost, 67 of 92 samples are
`ladder::build_tile_content` → `wrap_multiline`/`wrap` (`ladder.rs:51-130`)
re-wrapping every tile's text from scratch on every tick, not layout math
(`mosaic::layout`/`squarify` never appears as a hot frame). No opencode
adapter frames appear in the sample — its own retry/backoff loop is not a
contributor.

## File Tree

```text
crates/dashboard/src/shell/app.rs     # gate terminal.draw() on real change
crates/dashboard/src/mosaic/ladder.rs # cache wrapped lines per (text, width)
```

## Data Flow (current vs fixed)

```text
current: loop { apply_events(drain) -> terminal.draw() [always] -> poll(TICK) }
fixed:   loop { changed = apply_events(drain) -> terminal.draw() [only if
          changed || key/resize seen last iteration] -> poll(TICK) }
```

```text
current: build_tile_content(s, wi, h, tick) -> wrap_multiline/wrap [every call]
fixed:   build_tile_content looks up a per-tile cache keyed on (text, wi)
         before calling wrap_multiline; only re-wraps on a cache miss
```

## Public Contracts

```text
App::apply_events(events: Vec<SessionEvent>) -> bool   // true if state changed
```
(currently returns `()`; needs to report whether anything changed so `run()`
can decide whether to redraw)

Wrap cache: an internal `HashMap<(String, u16), Vec<String>>` (or similar)
owned by whatever already owns per-tile render state — not a new global,
not `OnceLock` (this data changes every time a session's text changes,
unlike `IconMode`).

## Pre-Decisions

Decision: what counts as "changed" for the redraw gate
Choice: `apply_events` returns `true` iff `drain()` returned a non-empty
`Vec` AND applying it actually altered any session (not just "an event
arrived" — a `Gone` for an already-forgotten id, for instance, is a no-op).
Also redraw on any key press or `Event::Resize` seen this iteration (input
must always be visually acknowledged, and a resize must always repaint).
Rationale: matches R2's existing "resize is handled" comment at
app.rs:216-219; ties the redraw trigger to real state change, not to tick
firing.

Decision: cache invalidation for wrapped text
Choice: key the cache by `(text.clone(), width)` and evict/overwrite on
miss; no explicit cache-clearing pass needed since a session whose text
hasn't changed produces the same key every tick (cache hit), and a session
that's `Gone` simply stops being queried (its entry goes stale but harmless
— add an entry cap or per-session-id keying if this proves to matter; not
expected to at current session counts).
Rationale: simplest correct cache; avoids a second invalidation mechanism.

Decision: where the cache lives
Choice: scope it to whatever call site already persists across frames
(e.g. `App` itself, passed down to `render.rs::draw`/`ladder::build_tile_content`
as a `&mut`), not a process-wide static — this data is legitimately
per-render-session state, unlike `IconMode`.
Rationale: keeps the "recomputed fresh every frame" rule (`layout.md` R5.4)
intact for everything except this one memoization; a static would leak
across dashboard restarts in tests and make the cache invisible to
`TestBackend`-based unit tests.

## Boundaries

IN SCOPE:
- Gate `terminal.draw()` in `shell/app.rs::run` on real change or input.
- Add a wrapped-line cache consulted by `ladder::build_tile_content` before
  calling `wrap_multiline`/`wrap`.

OUT OF SCOPE:
- NOT touching `mosaic::layout`/`squarify` (not a hot path per the sample).
- NOT touching the opencode adapter's reconcile/backoff timing (not a
  contributor per the sample).
- NOT changing the 250ms `TICK` constant itself — the tick still drives
  input polling; only the redraw is gated.

MUST NOT CHANGE:
- `HarnessAdapter`/`SessionEvent` boundary (`adapter.rs`).
- Existing `TestBackend`-based render tests' observable output — a cached
  wrap must produce byte-identical `Vec<String>` to an uncached call for
  the same `(text, width)`.

MUST FOLLOW:
- R5.4 "recomputed fresh every frame" still holds for layout/session-state
  math; only text wrapping is memoized, and only because its output is a
  pure function of `(text, width)`.

## Testing Strategy

- FEATURE TEST: unit test on `App` — apply an empty/no-op event batch with
  no key press across several `run()`-loop-equivalent iterations, assert
  `terminal.draw()`'s underlying call count (or the returned "changed"
  bool) stays flat; then apply a real state-changing event and assert the
  next iteration reports changed. THIS PROVES THE REDRAW GATE WORKS.
- FEATURE TEST: unit test on the wrap cache — call the caching wrapper
  twice with identical `(text, width)`, assert the second call doesn't
  re-invoke `wrap_multiline` (e.g. via a call-counting test double or by
  asserting identity/pointer reuse of the returned `Vec` if feasible), then
  change `width` and assert it does re-wrap.
- Existing `mosaic`/`ladder`/`shell` test suites must still pass unchanged
  (the cache must be behaviorally transparent).

## Verification Checkpoints

| After | Verify | Fail action |
|---|---|---|
| `apply_events` returns bool | existing callers updated, unit test on the bool | Fix before touching `run()` |
| Redraw gate in `run()` | feature test above passes; manual `sample` on a locally-run instance shows the `kevent`-idle fraction rise | Revert gate, re-check event drain logic |
| Wrap cache | feature test above passes; existing ladder/render tests unchanged | Fix cache key before wiring into `build_tile_content` |
| Full fix | re-run `sample <pid> 3` against a live instance idling with no session changes; CPU should approach 0% between key/resize/session events | Re-profile to find the next hot frame |

## Acceptance Criteria

- [ ] An idle dashboard (no key input, no adapter events) uses ~0% CPU
      between ticks, verified by `sample`/`top` on a real running instance.
- [ ] A key press, resize, or real session-state change still redraws on
      the very next tick (no added input latency).
- [ ] Wrapped-line output is byte-identical to before the cache for every
      existing test fixture.
- [ ] All existing `dashboard` tests pass; `cargo clippy` clean.

## Tasks

### Task 1: ~~Make `apply_events` report whether state changed~~ RETRACTED
- Would have enabled gating `terminal.draw()`, which turned out to be
  wrong (see Status). Not implemented; `apply_events` still returns `()`.

### Task 2: ~~Gate the redraw in `run()`~~ RETRACTED
- Skipping `terminal.draw()` on a no-change tick would freeze every tile's
  elapsed-time/age text until the next real event — contradicts `TICK`'s
  documented purpose. `run()` still redraws unconditionally every tick, as
  designed. Not implemented.

### Task 3: Add a wrapped-line cache to the tile-content path — DONE
- **What done:** `ladder::WrapCache` (keyed per `SessionId`, on
  `(text, width, budget)`) memoizes `wrap_tail_multiline` for
  `s.assistant_text` in the three `extended_*` regimes that call it
  (`extended_question`, `extended_needs_you`, `extended_idle`) — the exact
  call path the CPU sample identified as the hot one. `wrap_capped` (used
  for `you_text`/`title`, not in the sampled hot path) was left uncached.
- **Files:** `crates/dashboard/src/mosaic/ladder.rs` (cache + 4 signature
  changes), `crates/dashboard/src/mosaic/render.rs` (thread cache through
  `draw`/`draw_region`/`draw_tile`, bundled into `RenderCaches`),
  `crates/dashboard/src/mosaic/mod.rs` (`RenderCaches` struct + export),
  `crates/dashboard/src/shell/app.rs` (`App` owns one `RenderCaches`),
  `crates/dashboard/src/shell/nav.rs`, `crates/dashboard/examples/mosaic_dump.rs`
  (test/example call sites updated to the new signature).
- **Verify:** `cargo test -p dashboard` — 192 passed, including 3 new tests
  (`wrap_cache_hit_returns_identical_output_without_recomputing`,
  `wrap_cache_miss_on_text_change_recomputes_correctly`,
  `wrap_cache_miss_on_width_change_recomputes_correctly`) proving a hit
  skips `wrap_tail_multiline` entirely (via a test-only call counter), not
  just that it returns the same answer twice. `cargo clippy`/`cargo fmt
  --check` clean.

### Task 4: Live re-profile — NOT DONE
- **What:** Build release, run it against a real terminal with no input
  for 30s+, `sample` it, confirm the wrap-related frames are gone from the
  idle-time profile.
- **Files:** none (verification only)
- **Depends on:** Task 3 (done)
- **Agent:** you (Kai) or sonnet with `sample` access
- **Verify:** `sample <pid> 5` shows idle time overwhelmingly in
  `kevent`/poll, with no `wrap_multiline`/`build_tile_content` frames
  during a no-change window
