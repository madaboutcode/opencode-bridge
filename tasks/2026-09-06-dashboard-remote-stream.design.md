# Dashboard remote stream — Design

Source: brainstorming session, 2026-09-06 (Ajeesh + Kai)
Status: DESIGN — not started. Meant for a separate session.

## Goal

Monitor the same sessions the dashboard shows, from a phone. The phone is
not a terminal mirror: every client renders the shared state its own way.
Ajeesh: "every client can decide on the rendering they want — we want to
pump the session events".

## Decision record

```
Decision:     What the Mac publishes, and how a remote client stays correct
              when it misses messages.
Considered:   (a) rendered frames — rejected, bad phone UX, one renderer
              forced on every client;
              (b) raw harness events (Claude hooks, opencode SSE) — rejected,
              every client re-implements the attention state machine;
              (c) the core's whole-state session upserts, teed after naming —
              chosen;
              (d) field-level diffs with periodic keyframes (MPEG model) —
              rejected at today's payload size, see Reversal.
Chosen:       (c). Each event is one session's entire state. Full board on
              connect and every 30 s. Last writer wins per session.
Why:          The dashboard already consumes exactly this stream
              (`adapter.rs` `SessionEvent::{Snapshot, Gone}`, applied in
              `shell/live.rs`). Whole-state events make loss harmless except
              for the last event of a session, and the periodic full board
              repairs that. No operational transform: one writer, read-only
              viewers, no concurrent edits to reconcile.
Assumptions:  A session snapshot stays at a few hundred bytes to a few KB
              after text fields are capped. A board is under ~20 sessions.
Limitations:  Phone needs the TUI process running (phase 1). Claude hook
              events lost before publishing are not recovered — same gap the
              terminal has today.
Reversal:     If snapshots grow to carry transcripts or tool output, switch
              to per-session diffs with per-session keyframes (the full MPEG
              model). If Ajeesh runs Tailscale everywhere, the relay can be
              dropped for a direct WebSocket at the cost of the
              board-while-asleep behaviour.
```

## What is published

The publisher sits in the dashboard process and tees the core's state
after `LiveState::apply_events` has run, so the assigned short name
(`Dasan`, `Frigg` — claim order the phone did not witness) and the activity
ring (history a late joiner cannot rebuild) are included.

Message types, all JSON, each carrying `v` (schema major) and `board`:

| Type | Content | When |
|---|---|---|
| `session` | `SessionSnapshot` + assigned name + activity ring (12 × `{own, subs}`) + `version` | on every core upsert, coalesced |
| `gone` | session id + `version` | on tombstone |
| `quota` | one provider account: label, windows, fetched-at, stale/expired flag | on each quota refresh |
| `board` | every live `session`, every `quota`, Mac clock `now` | on connect, and every 30 s while viewers > 0 |
| `viewers` | count | object → Mac, on change |

Rules:

- `version` is a per-session counter incremented by the Mac on every upsert.
  A receiver drops anything older than what it holds. This is only an
  ordering guard; it is not used for re-requests.
- `board` replaces the receiver's map wholesale. That is what clears ghost
  sessions after a missed `gone`, and repairs a missed final upsert (the
  "turn ended, needs you" event that nothing follows).
- Coalescing: the publisher keeps the latest snapshot per session and
  flushes at most 4×/s. Whole-state events make dropping intermediates
  lossless.
- Text fields (`final_assistant_text`, `last_user_prompt`, action lines) are
  capped in the publisher (proposed 2 KB each, tail kept — the terminal
  only shows the tail). `files_touched`/`recent_actions` keep their
  existing bounds.
- Nothing is sent while `viewers == 0`. The Mac still keeps its link up.
- Client-side rules: the active-window reclassification (`interactions.md`
  R8's `W`) is computed by each client from the snapshot timestamps and its
  own window. Selection is local to each client. The `board`'s `now` lets a
  client compute clock offset for elapsed-time display.

## Transport

- One Cloudflare Worker + one Durable Object **per dashboard instance**
  (a "board"), not per session. A phone subscribes to a board; the board
  is the unit of state. Per-session objects would make the phone reassemble
  N streams and churn objects every few minutes.
- The Mac holds one outbound WebSocket to the object (works behind NAT,
  hotspots, hotel wifi). Reconnect with backoff; sends `board` on every
  reconnect.
- Phones attach to the same object over WebSocket. The object fans out.
- The object holds the materialized board in memory and Durable Object
  storage, so a phone gets `board` from the object without waking the Mac,
  and gets it while the Mac is asleep, tagged with its age ("last seen 12
  min ago"). Uses the WebSocket hibernation API so an idle board costs
  nothing.
- Not WebRTC: needs signalling plus TURN for a phone on cellular anyway,
  and buys latency this text stream does not need.
- Not a cloudflared tunnel or Tailscale for phase 1: neither gives the
  board-while-asleep behaviour. Both remain valid if the relay is unwanted.

## Auth and privacy

The stream carries session content: last assistant text, last prompt,
file paths, project directories. Treat it as such.

- Token generated once by the dashboard, stored under its config dir. Mac
  sends it as a header. Phone gets it from a QR code shown by a new
  dashboard key; the page stores it locally and sends it as a header. The
  token is never in a page URL.
- The object id derives from a separate public board id, never from the
  token. The Worker checks the token (constant-time) before touching the
  object.
- Read-only: the object accepts no messages from phones except a
  subscribe/hello. Any future phone action (select, reclassify) goes to the
  Mac as a command, the Mac applies it, state flows back the same way.
  Still one writer.
- The Worker never logs payloads. Quota events carry percentages, never
  token material (native-quota R7 applies).
- A "rotate token" action invalidates all phones.

## Phases

1. **Publisher in the TUI process.** `remote` module: tee after
   `apply_events`, coalescer, capped serializer, WebSocket client with
   backoff, `board` timer, viewer-count gate. Worker + Durable Object
   (~150 lines TS). A CLI subscriber example that prints the board as text
   is the evidence: run TUI, run subscriber, kill and restart the
   subscriber mid-session, show it converges. A throwaway phone page (one
   HTML file, list of sessions grouped by project, needs-you first) proves
   the UX direction.
2. **Headless core.** Adapters + core + publisher as `dashboard serve`; the
   TUI becomes one more subscriber. Forced by the Claude hook listener
   living in the process: two processes cannot both own it. Moving the TUI
   onto the published stream also proves the stream is complete — the
   terminal breaks if anything is missing.
3. **Extensions, not designed here.** Push notification when a session
   enters needs-you (the object sees the transition; Web Push from the
   Worker is a small addition). Multiple boards (machines) on one phone
   page. Phone-initiated commands.

## Open questions

- [OPEN] Board id: hostname, or a generated id? Hostname collides on a
  reinstall; generated needs a place to show it. Recommendation: generated,
  shown next to the QR.
- [OPEN] Phone client: PWA served by the Worker vs native. Design's answer
  for phase 1 is a PWA because the Worker already exists and deploys it.
- [OPEN] Whether phase 2's split is wanted at all, or the TUI stays the
  process that must be open. Ajeesh's call after phase 1 is in use.
- [OPEN] Push notifications: wanted? Changes nothing in phase 1 either way.

## Next step

→ software-design for phase 1 (separate session), after the native-quota
  task (`tasks/2026-09-06-dashboard-native-quota.requirements.md`) since
  `quota` events should carry that task's model, not the OpenQuota reader's.
