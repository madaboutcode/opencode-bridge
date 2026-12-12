# Agentgrid coordination bus — Design

Date: 2026-10-08. Steps 6–9 of `software-design`. Spec: [coordination.md](../../docs/specs/coordination.md) (cited `Rn`). Earlier steps: [model and facts](design-model.md) (F…, P…), [scenarios and envelope](design-scenarios.md) (S…), [candidates and decision](design-candidates.md), [decomposition](design-decomposition.md) (I1–I22, D1–D3). ADRs: [`docs/adr/`](../../docs/adr/).

## 1. Summary

Claude Code and OMP sessions on one machine must discover each other, exchange attributed messages with an honest ack-or-fail outcome, read each other's live activity, and interrupt, kill and launch each other, without a hub process and without the Agentgrid TUI running.

Each session's integration spawns one Rust **inbox** process that owns the session's grid identity, its Unix-socket inbox and its entry in a shared registry directory; the TypeScript integration only moves messages into and out of its harness. Every operation is one Rust op layer, exposed to Claude as a plugin MCP server and to OMP as extension-registered tools.

## 2. Key decisions

| # | Decision | Why (one line) | ADR |
|---|---|---|---|
| 1 | Per-session socket inbox, no hub | P3; ack-or-fail decided on one connection | [0001](../../docs/adr/0001-per-session-socket-inbox-no-hub.md) |
| 2 | Registry directory, one writer per entry | Discovery without a hub; crash-safe liveness | [0002](../../docs/adr/0002-registry-directory-single-writer.md) |
| 3 | Identity = harness pid + OS start time | Survives clear, switch, reload (F27) | [0003](../../docs/adr/0003-process-scoped-identity.md) |
| 4 | Outcome returned on the send connection after the adapter has taken the message | No false `confirmed` across reload (F12) | [0004](../../docs/adr/0004-ack-on-send-connection.md) |
| 5 | Claude mod spawns the inbox; stdout down, fetch up | Mod cannot listen (F20); verified latency (F29) | [0005](../../docs/adr/0005-claude-receive-via-helper.md) |
| 6 | OMP extension spawns the same Rust inbox (supersedes 0006) | One implementation of every inbox rule (R3) | [0018](../../docs/adr/0018-shared-rust-inbox-for-both-harnesses.md) |
| 7 | 0700 dirs + per-session 0600 key; attribution from authenticated sender | R24 within P9 scope | [0007](../../docs/adr/0007-private-dirs-and-session-keys.md) |
| 8 | Launch into a Herdr pane with controlled env and correlation token | P4; pane outlives caller (F40) | [0008](../../docs/adr/0008-launch-through-herdr.md) |
| 9 | Kill by pane close, else pid signal checked by start time | R21; descendant cleanup in panes (F40) | [0009](../../docs/adr/0009-kill-paths.md) |
| 10 | Interrupt through the adapter; OMP delivers with `triggerTurn:true` always, Claude with submit | F13–F16; e2e stage 1 S9 | [0010](../../docs/adr/0010-interrupt-and-delivery-modes.md) |
| 11 | Herdr status shown beside integration observation | No invented states | [0011](../../docs/adr/0011-herdr-status-separate.md) |
| 12 | Preference defaults P1, P2, P6–P8, P10–P12 | Recommended defaults, not Ajeesh's explicit choices | [0012](../../docs/adr/0012-default-preference-answers.md) |
| 13 | One op layer, two tool front-ends (MCP for Claude, extension tools for OMP) | F45–F47 | [0019](../../docs/adr/0019-tool-front-ends.md) |
| 14 | Five scope-outs | Envelope | [0013](../../docs/adr/0013-ignore-divergent-registry-location.md)–[0017](../../docs/adr/0017-ignore-message-loops.md) |

Note: ADR-0003 and ADR-0005 mention F43 as "the helper's parent is the hooks worker". F43 was corrected after they were written (the parent is the harness). Their decisions are unchanged; the consequence they list is gone.

## 3. Needs review

**Decisions for Ajeesh**
- **R-1 ADR-0018 / ADR-0019** were made by the team lead and replace Ajeesh's ADR-0006. Overriding them restores D1 (design-decomposition.md §3).
- **R-2 Proposed numbers for the R12/R17/R25 [REVIEW] markers:** send ack deadline 5 s, interrupt deadline 10 s, live-status deadline 1 s, message limit 64 KiB (the existing transport bound), 16 requests in flight per inbox, 256 live registry entries, 8 concurrent pending launches, launch registration wait 30 s, kill SIGTERM→SIGKILL after 3 s. Basis: Claude path ≤ 42 ms busy (F29), reload outage ≤ 110 ms (F12).
- **R-3 Callers without a session (dashboard, a human CLI)** may `list` and `status` (read-only). They cannot send, interrupt, kill or launch, because R24 attribution needs a participant identity. Alternative: an `operator` identity with its own key. ADR-0004's argument that "a sender without an inbox can still send" holds for session callers whose inbox is reloading.
- **R-4 OMP dashboard join (S11.1 vs S11.5).** The OMP relay's `session_hello` carries a per-invocation UUID, cwd and model, but not the OMP native id or pid (`agentgrid-relay.ts:487–495`). The dashboard cannot merge an OMP grid entry with its relay tile without changing the relay (an `omp.md` spec change). Options: (a) add `omp_session_id` and `pid` to the hello (recommended; additive); (b) show grid fields as a separate row for OMP. Claude joins on `process_identity`, which the hook already sends (`claude.md` R15).
- **R-5 Self-send (S3.3.4, S4.13)** fails with `self`. A one-line rule, chosen as the cheaper consistent option.
- Open preferences: none outstanding beyond the defaults in ADR-0012 ([design-model.md §7](design-model.md#7-open-questions)).

**Ignored scenarios:** 5 of 144 ([envelope](design-scenarios.md#support-envelope) and addenda): S1.5, S4.7.2, S8.8 outside Herdr, S10.3, S12.4. The one to weigh is S8.8: a Claude interrupt leaves the Bash running (F14), and outside Herdr only a kill with unknown descendant cleanup remains.

**Facts verified by spike** (method in the [facts table](design-model.md#6-facts-table)): F1–F3, F5–F10, F12 (Claude idle and busy reload; OMP has no reload), F13–F17, F21, F29, F30, F33, F36, F37, F40, F43 (corrected), F44, F46 (process level), F47, F49, F50. All runs were single observations on this machine.

**Walking skeleton, stage 1** ([e2e/report.md](e2e/report.md); Node stand-ins, live Claude 2.1.294 haiku and OMP 18.8.5). All nine flows passed: send both ways idle and busy, reply from the header id, status with no model turn, interrupt + correction, reload with sends in flight, inbox `kill -9`, 20/80-way bursts, forged headers. Review items B1, B2, B3, S1, S4, S8 and S9 were exercised. The changes they caused are applied below and marked "(e2e1)". Single runs on one machine.
- F51 resolved (`claude-tools/report.md` follow-up 1): a Claude spawn child's fd 0 is `/dev/null`, EOF 4 ms after start. On Claude exit or SIGTERM the child gets SIGTERM. On Claude SIGKILL it gets SIGHUP (pty only), stdout EPIPE after 25 ms and a ppid change within one 50 ms poll. Run with the inbox in stage 3 (e2e3): SIGHUP at +18 ms with a pty; ppid change alone at +73/+172 ms with the pane kept open; entry, key and socket removed.
- S8 resolved: a prompt submitted by the mod while Claude is busy survives a deferred reload and `/clear`.
**Walking skeleton, stage 2** ([e2e2/report.md](e2e2/report.md); agent-facing tools, Herdr launch, kill). Runs A–G passed; changes marked "(e2e2)".
- Haiku Claude leads and gpt-6-sol OMP leads found the six tools with no hints. They launched a peer through Herdr, sent the brief, got the reply and summarized it, in both directions. This closes F46 (model-initiated MCP call) and F47 (OMP default flags: tools appear as `xd://` devices; the model reads each doc once, then writes).
- Interrupt + correction through the tools, and kill (pane close for a launched session, signal path for a hand-opened one), worked.
- Launch into an untrusted folder returns `unconfirmed` with the pane id after 30 s. The trust dialog blocks the plugin: no MCP server and no registration before trust is accepted.
- OMP `deliverAs:"followUp", triggerTurn:true` lets a busy session's foreground bash finish and handles the message in the next turn; when idle it starts a turn at once. Adopted (flow 1).
- Reload with sends in flight, by id with the 1.5 s connect wait: 121 sends, 111 `confirmed` (all delivered), 10 `unconfirmed` (2 of them delivered), 0 `failed`. By name: 9 of 113 failed `not-found`, because the old inbox deleted the entry. Fixed in flow 2 by keeping the entry across a SIGTERM exit; measured in stage 3.
- Claude reload outage with the Node stand-in: 0.53 s in this run (0.28 s in stage 1).
**Walking skeleton, stage 3** ([e2e3/report.md](e2e3/report.md)). All three checks passed; changes marked "(e2e3)".
- OMP correction after an interrupt, followUp + triggerTurn: interrupt `completed` with main idle and bash `aborted`; a correction 2.1 s or 150 ms later started a turn at once and was answered. Not stranded, because the interrupt answers only once main is idle (ADR-0010 amendment 2026-10-10).
- By-name sends through a reload with the entry kept: 213 sends in 2 runs, 210 `confirmed` (all in Claude's transcript), 3 `unconfirmed` after a reset (1 delivered), 0 `failed` (stage 2: 9 of 113 `not-found`). Outage 194 ms and 71 ms.
- SIGKILL of Claude with a live inbox: with a pty pane, SIGHUP reached the inbox at +18 ms and it was gone at +34 ms. With the pane kept open, only the ppid-change poll fired (+73 ms, +172 ms; 500 ms poll). Entry, key and socket were removed every time.
- Finding: after a normal Claude `/exit` the inbox gets only SIGTERM, so its entry and key stay. Nothing in the stand-in deleted them (its `list` hid them only). The Reader contract now deletes a Dead entry and its key (§7, §10). A `tmux kill-session` sends SIGHUP, which removes them.
- Finding: on `/exit` the stand-in adapter respawned the inbox 1.08 s after the SIGTERM, which then got a second SIGTERM. That is the restart §9 forbids for a clean exit; the stand-in did not apply the rule. The respawned inbox's entry is another dead entry for the Reader to delete.

**Still unknown and load-bearing**
- F31: whether either integration can see "waiting on permission". Until verified, status reports `waiting: unknown`.
- F11 (cwd-changing OMP switch), F17a (OMP external binaries on kill), F41 (Herdr status for OMP panes), F32 (Claude account selection).

## 4. Model

Entities and facts: [design-model.md](design-model.md) §1–§6. Chosen model: candidate A ([design-candidates.md](design-candidates.md)), placed as D2.

Rules the design enforces. Full table with sources: [design-decomposition.md §2](design-decomposition.md#2-invariants-and-their-single-enforcer).
- A session's grid identity is `<pid>.<start_epoch_s>` of its harness process, read from the OS. It never changes while that process lives and is never reused (I3).
- Only the session's inbox writes its registry entry, atomically. Liveness comes only from pid + start time (I1, I2).
- One inbox per identity (I4).
- A message exists only inside one open request. Nothing is stored, replayed or resent (I5).
- `confirmed` means the adapter handed the message to harness input. The sender reports `confirmed`/`failed` only from a recipient verdict, and `unconfirmed` otherwise (I6–I8).
- Only authenticated peers are served, and the attribution header is built from the authenticated sender (I9, I10).
- Every input is bounded (I12, I13).
- Observations are harness facts; `unknown` is explicit (I14, I15).
- Control results claim only what was observed (I16, I18).
- Launch returns an identity only after that session has registered (I19).

## 5. Architecture

### Layers

| Layer | Hides | Exports | Depends on |
|---|---|---|---|
| L0 Platform (`grid::identity`, `grid::fsdir`, `grid::herdr`) | `ps lstart`, `kill(0)`, dir modes, symlinks, Herdr CLI | `ProcessIdentity`, `alive()`, private dirs, typed Herdr calls | OS |
| L1 Format (`grid::format`) | Bytes: HTTP-on-Unix framing, JSON shapes, versions, decode bounds | Typed peer requests/replies, `RegistryEntry`, adapter lines | — |
| L2 Core (`grid::registry`, `grid::auth`, `grid::resolve`, `grid::inbox`, `grid::ops`) | The rules of §4 | Inbox process; op functions | L0, L1 |
| L3 Adapters (Claude mod, OMP extension, shared `adapter-channel.ts`) | Harness APIs | Adapter-channel lines | Harness, L1 line format |
| L4 Surfaces (`grid::surface` MCP + CLI; OMP tool wrappers; dashboard reader) | How a caller reaches ops | Tools, CLI, dashboard fields | L2 |

### Components

```
 Claude process                                OMP process
 ┌─────────────────────────┐                   ┌──────────────────────────┐
 │ Claude adapter (mod TS) │                   │ OMP adapter (ext TS)     │
 │   └ adapter-channel.ts  │                   │   └ adapter-channel.ts   │
 │ MCP server ─┐           │                   │ 6 ext tools ─┐           │
 └──────┬──────┼───────────┘                   └──────┬───────┼───────────┘
  spawn │stdout│fetch                          spawn │stdout│stdin  CLI child
        ▼      ▼                                      ▼      ▼
 ┌─────────────────────┐  peer HTTP on Unix sock ┌─────────────────────┐
 │ inbox (Rust)        │◄───────────────────────►│ inbox (Rust)        │
 │ format·auth·delivery│                         │ (same binary)       │
 └──────────┬──────────┘                         └──────────┬──────────┘
            │ writes own entry                               │
            ▼                                                ▼
      ┌──────────────── registry dir (0700) ───────────────────┐
      │ entries/*.json  keys/*.key  inbox/*.sock  launch.lock   │
      └───────────────▲───────────────────────▲─────────────────┘
                      │ reads                 │ reads
              grid::ops (MCP/CLI)       dashboard (agentgrid TUI)
                      │
                      ▼ herdr CLI (launch, kill, status)
```

| Component | Responsibility | Owns | Enforces | Depends on |
|---|---|---|---|---|
| C1 `grid::format` | Encode and decode every cross-process shape | `PROTOCOL.md`, vectors | Decode bounds (part of I12), version refusal | — |
| C2 `grid::identity` | Read and check process identity | — | I3 (minting), liveness predicate for I2/I18 | OS |
| C3 `grid::fsdir` + `grid::auth` | Private dirs and per-session keys | `keys/` | I9, I22 (keys never in entries) | C2 |
| C4 `grid::registry` | Own-entry writer; snapshot reader | `entries/`, `launch.lock`, `pending/` | I1, I2, I13 | C1–C3 |
| C5 `grid::resolve` | Turn a name or identity into one target | — | I20 | registry snapshot (data) |
| C6 `grid::inbox` | Serve one session's inbox and adapter channel | its socket, in-flight table | I4, I5 (inbox side), I6, I10, I11, I12 | C1–C4 |
| C7 `grid::ops` | Caller binding and the seven operations | — | I5 (sender side), I7, I13 (launch), I15, I18, I19, I21 | C1–C5, C8 |
| C8 `grid::herdr` | Typed Herdr calls | — | — | `herdr` binary |
| C9 `grid::surface` | MCP server, CLI, tool table | tool schema table | — | C7 |
| C10 Claude adapter | Claude ↔ adapter channel | spawn of inbox, turn tracking | I8, I14 (fill), I16, I17 | Claude mod API |
| C11 OMP adapter | OMP ↔ adapter channel; six tools | spawn of inbox | I8, I14 (fill), I16, I17 | OMP extension API |
| C12 `adapter-channel.ts` | Parse inbox lines; send replies | — | — | C1 line format |
| C13 Dashboard grid view | Show grid fields on tiles | — | I2 (via C4 reader) | C4 |

`ProcessIdentity` and the project-identity rule move from `crates/dashboard` (`claude/hook.rs`, `project_identity.rs`) into `crates/grid`; the dashboard imports them (§13).

## 6. Interfaces

All cross-process shapes are defined once in `crates/grid/PROTOCOL.md` and checked by golden vectors in `crates/grid/testdata/vectors/`. Every JSON body carries `"v": 1`; a reader refuses a different major version with `failed: version`.

**Paths.** The grid dir is `$AGENTGRID_GRID_DIR`, else `~/.local/state/agentgrid/grid`. It never depends on `CLAUDE_CONFIG_DIR` (S9.14). The adapter reads it once and passes it to the inbox as `--grid-dir`, so the inbox's clean env cannot drop it (S10). Layout: `entries/<id>.json`, `keys/<id>.key` (0600), `inbox/<id>.<nonce>.sock`, `pending/<token>.json`, `launch.lock`. Identity `<id>` = `<pid>.<start_epoch_s>`. `<nonce>` is random per inbox instance. The entry and the key file both record the nonce of the instance that wrote them, and the entry points to that instance's socket (B1, e2e1).

**Peer protocol.** HTTP/1.1 on the inbox socket, one request per connection, JSON bodies, hand-rolled (repo convention). Headers: `Agentgrid-Sender: <id>` and `Agentgrid-Key: <key>`.
- `POST /v1/send` `{to, msg_id, text}` → `{verdict: "confirmed", observation, native_id}` | `{verdict: "failed", reason}`.
- `POST /v1/status` → `{observation, native_id}`.
- `POST /v1/interrupt` → `{verdict: "completed", main, tools[], children[], queued_before}` | `{verdict: "failed", reason}` | `{verdict: "unsupported"}`.
- `failed` reasons: `unauthorized`, `not-addressee`, `over-limit`, `busy` (in-flight cap), `invalid`, `shutting-down`, `version`. `busy` means nothing was delivered, so a retry is safe; the tool text says so (e2e1).

**Rendered message** (B3, e2e1). One header line `[grid message from <name> (<harness>) id=<id> project=<p> msg=<msg_id>]`, then every body line prefixed with `> `, then `[end grid message]`. Names are single-line and length-bounded; control characters and `[]` in a name are replaced with `_` at registration and launch. A header-shaped body therefore arrives quoted under one real header (stage 1 run 8: both models counted one message).

**Adapter channel** (inbox ↔ adapter).
- Down, as stdout JSON lines:
  - `{t:"hello", id, adapter_token}`, first line only. On `hello` the adapter sends `observation` at once, so a reloaded entry never shows `main: unknown` until the next event (e2e1);
  - `{t:"deliver", msg_id, rendered}`, where `rendered` already contains the attribution header;
  - `{t:"interrupt", req_id}`;
  - `{t:"status", req_id}`.
- Up:
  - `{t:"ack", msg_id, observation}`;
  - `{t:"refuse", msg_id, reason}`;
  - `{t:"observation", observation}`;
  - `{t:"identity", native_id, cwd}`;
  - `{t:"interrupt-result", req_id, …}`.
- Up transport: OMP sends lines on the inbox's stdin. Claude sends `POST /v1/adapter` on the inbox socket with `Agentgrid-Adapter-Token`.

**Observation.** `{at, main: running|idle|waiting|unknown, tools: [{id, name, state}], children: [{id, name, state}], waiting: permission|question|none|unknown}`. Every field must be present, and `unknown` has to be stated explicitly.

**Ops (Rust, `grid::ops`).**
- `bind_caller() -> Caller | NotRegistered`
- `list(caller, scope)`
- `resolve(snapshot, caller, target) -> Target | NotFound | Ambiguous(Vec) | Self_`
- `send(caller, target, text) -> Confirmed{observation, at, native_id} | Failed{reason} | Unconfirmed{why}`
- `status(caller?, target) -> {entry, observation, reachable, herdr: Option<HerdrStatus>}`
- `interrupt(caller, target)`
- `kill(caller, target) -> Confirmed{path: pane|signal, descendants: closed|unknown} | AlreadyGone | Failed | Unconfirmed`
- `launch(caller, spec) -> Launched{id, pane, requested, resolved} | Unconfirmed{pane, why: "process running, not registered"} | Failed{reason, pane?}`
- `options(harness)`

**Surfaces.**
- `agentgrid grid inbox --harness claude|omp [--launch-token T]`
- `agentgrid grid mcp`
- `agentgrid grid <op> --json`
- `agentgrid grid tools --json`: the single tool-schema table that both front-ends render.

## 7. Data

**Persisted:** registry entries, keys, socket files and pending-launch markers. None of them holds message text.

**Entry fields:**
- identity, harness, native id, cwd, project, name;
- pid and start time;
- inbox path;
- launch token, launched-by, Herdr pane id;
- latest observation, `updated_at`.

**Lifecycle:**
- The inbox writes the entry at registration. It rewrites the entry on an identity change and on observations, coalesced to at most one write per second.
- On clean exit the inbox deletes only files that still carry its own nonce: its socket always, and its entry and key unless it exited on SIGTERM (flow 2). A reloaded successor's files survive the predecessor's late cleanup (B1; stage 1 run 5 and unit test with 300/400 ms delayed cleanup). A new inbox for the same identity reuses the existing key.
- After a crash, and after a normal Claude exit (SIGTERM only, e2e3), the files stay. Every registry read deletes the entry and key of each entry whose pid + start time it proves dead; nobody else deletes them (I2). Without this, every `/exit` leaves a secret key behind (e2e3).
- Pending markers expire after the launch wait.

**Derived, never stored:** reachability and freshness.

## 8. Key flows

1. **Send, happy path (Claude → OMP):**
   1. The model calls the MCP `send` tool.
   2. `ops::bind_caller` takes the parent pid + start time, which gives Claude's identity, and checks it against the registry.
   3. `resolve` runs over one registry snapshot.
   4. The sender connects to the OMP inbox and posts `/v1/send`.
   5. The inbox checks the key, stamps the header and streams `deliver` to the extension.
   6. The extension calls `sendMessage(rendered, {deliverAs:"followUp", triggerTurn:true})` in every state (no idle/busy branch) and writes `ack` with its observation on stdin. When idle this starts a turn at once. When busy the running turn, including a foreground bash, finishes first and the message runs in the next turn (S9; e2e2 run G). Rejected: `steer` alone starts no turn on an idle session (the message waited for a human prompt), and `triggerTurn:true` without followUp sent a busy session's foreground bash to the background (e2e1). Consequence: `confirmed` to a busy session means "queued behind the running turn", the same as Claude's queued prompt.
   7. The inbox answers `confirmed`, and the tool returns the observation.
2. **Claude reload during a send (S2.7.1, F12):**
   1. The old inbox gets SIGTERM, closes its listener and drops open requests. Senders see a reset and report `unconfirmed`.
   2. On SIGTERM the old inbox removes its socket but leaves its entry and key, so name resolution keeps working through the gap (e2e2 run F: deleting the entry made 9 of 113 by-name sends fail `not-found`). The new inbox starts, listens on its own nonce socket, and rewrites the entry to point at it. If no successor comes, the entry stays until a reader proves the harness dead (I2), or until the inbox's own exit paths that know the session is ending (stdin EOF, parent gone) delete it.
   3. A sender that hits ECONNREFUSED or ENOENT before writing any request bytes, or finds an id's entry missing, re-reads the entry and keeps reconnecting for up to 1.5 s while the target harness pid + start time is alive, then reports `failed: unavailable`. Nothing was sent, so this is not a resend. After any request bytes are written there is no retry.
   4. Measured with the Node stand-in: outage 280 ms (stage 1) and 530 ms (stage 2), not the ~110 ms of F12. With the connect wait, by id: 121 sends at 60 ms spacing gave 111 `confirmed` (all delivered), 10 `unconfirmed` after a reset (2 of those delivered, so `unconfirmed` is the honest answer) and 0 `failed`. With the entry kept across SIGTERM, by name (e2e3): 213 sends, 210 `confirmed`, 3 `unconfirmed` (1 delivered), 0 `failed`; outage 71–194 ms.
3. **Interrupt then correct (S7.6, F14, F15):**
   1. `/v1/interrupt` goes to the adapter. Claude calls `$.turn.abort({turnId})` for the tracked running turn; OMP calls `ctx.abort()`.
   2. The adapter returns per-item states: on Claude the Bash is `running (background)` and its process keeps running; on OMP the bash is `aborted` and no process is left (stage 1 run 4). It also returns `queued_before`, the messages that will precede the correction. The Claude adapter counts these itself: `prompt.submit` hooks do not fire for prompts a plugin submits, so it clears the count when `$.prompt.submit` resolves (e2e1).
   3. The caller then sends the correction. On OMP it starts a turn at once, because the interrupt answers `completed` only once main is idle (e2e3: sent 150 ms and 2.1 s after the interrupt, answered both times).
4. **Launch (S9.2, S9.6, S9.8):**
   1. `ops::launch` takes `launch.lock` (`flock`, released by the kernel if the holder dies), counts live entries and unexpired pending markers, writes `pending/<token>` (with the pane id once known), and releases the lock. The lock is held only for count-and-reserve, never across the Herdr call or the wait (S3). The launcher deletes expired markers; expired markers are not counted.
   2. It runs `herdr pane split --cwd` and starts the harness in the pane with a wrapper. The wrapper unsets the caller's messaging variables and `NODE_OPTIONS`, sets `AGENTGRID_GRID_DIR` and `AGENTGRID_LAUNCH_TOKEN`, and reads the brief from a 0600 file, never from shell text.
   3. The new session's adapter passes the token to its inbox, which writes it into the entry.
   4. `launch` waits up to 30 s for that entry, then returns the identity and pane. If the wait ends while the pane's process still exists, it returns `unconfirmed` with the pane id and "process running, not registered", never `failed` (S2). Verified for Claude in an untrusted folder (e2e2 run E): the trust dialog blocks the plugin, so nothing registers until a human accepts it.
   5. The wrapper's env includes `USER`, `LOGNAME` and `SHELL`; without `USER` Claude reports "Not logged in" (keychain lookup). The wrapper is a 0600 script file run with `exec`, because a long command line is cut at the tty's 1024-byte limit; it is deleted after registration (e2e2).
5. **Kill (S8.1–S8.3, S7):** pane close applies only to grid-launched sessions, whose pane id comes from the launch reservation, never from env. Before closing, `kill` checks with `herdr pane process-info --pane` that the target pid is in that pane, then waits at most 5 s for the pid + start time to disappear. Otherwise, or after that wait, it checks the start time, sends SIGTERM, then SIGKILL after 3 s, and confirms only when the process is gone.

## 9. Failure handling

| Dependency | Failure | System does | User sees |
|---|---|---|---|
| Grid dir | Missing | Inbox creates it 0700 | — |
| Grid dir | Wrong mode, symlink, unwritable | Inbox exits; adapter goes inert; harness unaffected (S1.1, S1.8) | Tools return `grid unavailable: <reason>` |
| Inbox process | Crash (nonzero exit or ended by a signal it did not handle, e.g. `kill -9`) | Adapter restarts it after 1 s, at most 4 starts per 60 s, then goes inert with a visible reason (S1). The adapter loop survives a bad line. Stage 1 run 6: restarted in 1.08 s, same identity and key | Session `unreachable` during the gap; `inbox: down since <t>` once inert |
| Inbox process | Clean exit (code 0: SIGTERM, SIGHUP, parent gone, stdin EOF, stand-down) | Adapter does not restart it. Claude SIGTERMs the inbox at exit and at unload, so restarting on that briefly re-registered a session that was exiting (stage 1 shutdown: a new inbox lived 80 ms and cleaned up). The adapter reads `{code, signal}` from the spawn result | Entry stays on SIGTERM for a successor or pruning; removed on the other clean exits |
| Inbox process | Parent gone | Inbox exits: on stdin EOF (OMP only, F50), on stdout EPIPE, on SIGHUP, or when a poll finds the parent pid + start time gone or ppid changed (both harnesses). Claude's stdin is `/dev/null` from the start (F51), so EOF is never used there | Entry removed |
| Inbox process | Old inbox alive with no stdout reader (S4) | Exits on stdout EPIPE; stands down after 2 s if a live holder answers the probe | — |
| Adapter | Never acks (handler stalled, reload) | Deadline 5 s → sender `unconfirmed` | `unconfirmed`, never `failed` |
| Peer inbox | Refused or absent before any bytes written | Re-read entry, reconnect for up to 1.5 s while the target harness is alive (flow 2) | `failed: unavailable` |
| Peer inbox | Reset after write | No resend | `unconfirmed` |
| Herdr | Missing or daemon down | No headless fallback | `launch failed: herdr …`; status `herdr: unknown` |
| Harness abort | Unavailable (Claude: no running turn tracked) | — | `failed: no running turn` or `completed: nothing running` |

**Retry:** a sender reconnects only before any request bytes are written (flow 2). No resend exists anywhere.

**Timeouts:** all monotonic. The sender holds the send deadline; the inbox holds the adapter deadline, which is the same value minus 250 ms, so the inbox answers first.

**Idempotency:** kill and interrupt are idempotent by observed state. A send is not idempotent; the visible `msg_id` (P10) lets the model spot a retry that a caller issues explicitly.

## 10. Contracts

```
CONTRACT: grid::format (PROTOCOL.md; ADR-0018)
GUARANTEES:
  - Every shape in PROTOCOL.md has one Rust type; encode(decode(x)) == x for every valid vector
  - decode never allocates beyond the published limit; oversized or malformed input -> category error, no partial value
  - a body with v != 1 decodes to VersionError
EXPECTS:
  - callers pass byte slices already bounded by the transport limit
FAILURE BEHAVIOR:
  - malformed -> DecodeError{category}; no panic on any byte input
DOES NOT:
  - do I/O, choose verdicts, or know harnesses
KNOWN LIMITATIONS:
  - TS adapters re-implement only the adapter-line subset; drift is caught by vectors, not by types
```

```
CONTRACT: grid::identity (ADR-0003; F43 corrected)
GUARANTEES:
  - mint_from_parent() returns <ppid>.<start_epoch_s> from `ps -o lstart=` of the parent, or an explicit error
  - alive(id) is true only if a process with that pid exists AND its OS start time equals id's
EXPECTS:
  - called inside the process whose parent is the harness (inbox, MCP server, OMP CLI child)
FAILURE BEHAVIOR:
  - ps unavailable or unparsable -> IdentityUnavailable; callers treat the target as unknown, never dead
DOES NOT:
  - read env (CLAUDE_PID etc. are unreliable, F43)
KNOWN LIMITATIONS:
  - 1 s start-time resolution: a pid reused within the same second is indistinguishable (not observed)
```

```
CONTRACT: grid::fsdir + grid::auth (ADR-0007)
GUARANTEES:
  - grid dir and subdirs are 0700, owned by the uid, not symlinks, before any write or listen
  - a key is 32 random bytes, file 0600, created with O_EXCL; never written to entries, results or logs
  - verify(sender_id, presented) compares against keys/<sender_id>.key in constant time
EXPECTS:
  - single uid (P9)
FAILURE BEHAVIOR:
  - wrong mode/owner/symlink -> GridDirUnsafe; no fallback location
  - missing sender key -> Unauthorized
DOES NOT:
  - defend against same-uid readers (ADR-0016)
```

```
CONTRACT: grid::registry (ADR-0002)
GUARANTEES:
  - Writer exists only for the caller's own identity; writes are temp-file + rename
  - Reader.snapshot() is one directory read; each entry is Live | Dead | Unknown(unparseable or identity unreadable)
  - Reader deletes an entry and its key only when alive(id) is false, and always does so for each Dead entry in a snapshot (e2e3: a normal Claude exit leaves both)
  - register() and launch reservations take launch.lock; register refuses at 256 live entries
EXPECTS:
  - only the inbox constructs a Writer
FAILURE BEHAVIOR:
  - over cap -> RegistryFull, nothing written
  - rename fails -> previous entry intact, error returned
DOES NOT:
  - judge liveness from file or socket presence (F37)
KNOWN LIMITATIONS:
  - bounds hold only among processes that take the lock (all grid code)
```

```
CONTRACT: grid::resolve (R5, R6, ADR-0012)
GUARANTEES:
  - pure function of (snapshot, caller, target)
  - unqualified name matches only Live entries in the caller's project; >1 -> Ambiguous(candidates); 0 -> NotFound
  - explicit identity matches across projects; Dead/absent identity -> NotFound, never rebound by name
  - target == caller -> Self_
EXPECTS:
  - snapshot from one Reader.snapshot() call
DOES NOT:
  - touch the network or filesystem
```

```
CONTRACT: grid::inbox (ADR-0001, 0004, 0005, 0018)
GUARANTEES:
  - at most one inbox serves an identity: bind probes the socket the entry points to; a live holder that is still
    live after 2 s -> exit StandDown (S2.5); otherwise listen on inbox/<id>.<nonce>.sock and rewrite the entry
  - entry and key carry this instance's nonce; cleanup deletes only files that still carry it; an existing key is reused (B1)
  - /v1/send answers confirmed only after an adapter `ack` with the same msg_id
  - the `rendered` text is one header built from the authenticated Agentgrid-Sender entry (name, identity, harness,
    project, msg_id), the body with every line prefixed "> ", and an end marker; message text cannot produce a header (B3)
  - requests addressed to another identity -> failed:not-addressee
  - at most 16 peer requests (/v1/send, /v1/status, /v1/interrupt) in flight; adapter routes do not count (B2);
    message > 64 KiB -> failed:over-limit before delivery; frame read timeout 2 s
  - no message is written to disk, logged, queued after its request ends, or redelivered
  - first stdout line is hello{id, adapter_token}; adapter routes require that token
  - exits with code 0 on stdin EOF (omp mode), stdout EPIPE, SIGHUP, SIGTERM, ppid change, or parent identity
    no longer alive; refuses to start when ppid == 1 (N10); nonzero only on internal failure
  - on SIGTERM: close the listener first, drop open requests, delete own (nonce-matching) socket; leave entry and key
    for a successor or for dead-harness pruning (e2e2 run F)
  - on stdin EOF, EPIPE, SIGHUP or parent gone: delete own (nonce-matching) entry, key and socket
EXPECTS:
  - started by the adapter with a controlled env and its parent = harness process
FAILURE BEHAVIOR:
  - adapter silent past deadline-250 ms -> connection closed without verdict (sender: unconfirmed)
  - adapter refuse -> failed:<reason>
  - unsafe grid dir / identity unavailable -> exit nonzero before listening
DOES NOT:
  - touch the harness, choose delivery mode, retry, or interpret message text
KNOWN LIMITATIONS:
  - reload outage ~110 ms on Claude (F12), 280 ms with the Node stand-in; sends that hit the reset are unconfirmed
EMITS:
  - stderr category logs: bind, stand-down, refuse reason, deadline; never text or keys
```

```
CONTRACT: grid::ops (ADR-0004, 0008, 0009, 0010, 0011, 0019)
GUARANTEES:
  - bind_caller per call: parent identity must match a Live entry, else NotRegistered; no caller id is read from model input
  - send: confirmed/failed only from a recipient verdict; reset, close or deadline after the request was written -> unconfirmed;
    before writing, on ECONNREFUSED/ENOENT, re-read the entry and reconnect for up to 1.5 s while alive(target); never resends
  - status: entry + live /v1/status within 1 s; on failure the cached observation with reachable=false; Herdr status in its own field
  - kill: pane close only if the pane came from this grid's launch reservation AND pane process-info shows the target pid
    in it; wait <= 5 s; else (or then) SIGTERM -> 3 s -> SIGKILL only while alive(id); confirmed only when alive(id) is false;
    already gone -> AlreadyGone; descendants: closed (pane) | unknown (signal)
  - launch: flock launch.lock only for count-and-reserve, <= 8 pending; brief via 0600 file; identity returned only after
    an entry with the token appears; timeout with the pane process alive -> Unconfirmed{pane}; Failed only when it is gone
  - results never contain keys
EXPECTS:
  - herdr on PATH for launch and pane kill
FAILURE BEHAVIOR:
  - every op returns a typed outcome; no op panics on peer input
DOES NOT:
  - restrict control by spawn relationship (R22); serialize parallel sends (ADR-0014)
KNOWN LIMITATIONS:
  - non-session callers: list/status only (review R-3)
```

```
CONTRACT: grid::herdr
GUARANTEES:
  - typed wrappers for pane split, pane run, pane close, pane process-info --pane, agent get; nonzero exit -> HerdrError{stderr category}
DOES NOT:
  - fall back to non-Herdr launch
KNOWN LIMITATIONS:
  - behavior with the Herdr daemon down is untested (F40 rest); agent_status for OMP panes unknown (F41)
```

```
CONTRACT: grid::surface (ADR-0019)
GUARANTEES:
  - one tool table drives the MCP tools/list and `agentgrid grid tools --json`; both front-ends describe identical tools
  - MCP: hand-rolled JSON-RPC on stdio; stdout carries only protocol bytes; logs to stderr
  - CLI: one JSON result object on stdout, exit 0 for any typed outcome, nonzero only for usage errors
DOES NOT:
  - hold state between calls
  - integration text (a few lines) says the tools exist, that replies arrive as new turns (do not poll or wait),
    and that a reply may already be on its way; `busy` text says a retry is safe (e2e2 tool-UX 2, 3)
KNOWN LIMITATIONS:
  - status shows a running tool's name and state, not its command; a lead cannot see what a worker's bash runs (e2e2 run C)
```

```
CONTRACT: Claude adapter (mod, TS)
GUARANTEES:
  - session.start spawns `env -i PATH=… HOME=… agentgrid grid inbox --harness claude --grid-dir D [--launch-token]` once per module instance
  - on hello: sends observation immediately
  - on deliver: calls $.prompt.submit(rendered) without awaiting it, then acks with the current observation (F48);
    a prompt queued this way survives a deferred reload and /clear (S8, e2e1)
  - counts queued_before itself (prompt.submit hooks do not fire for plugin prompts); decrements when $.prompt.submit resolves
  - on interrupt: aborts the tracked running turnId; reports the foreground Bash as running(background) (F14)
  - detects native id change (F9) on every hook and sends identity{native_id,cwd}; after /clear this happens at the next turn.start
  - observation fields not seen by hooks are `unknown`
EXPECTS:
  - Claude 2.1.294 mod API (F20, F21, F29)
FAILURE BEHAVIOR:
  - inbox crash (nonzero code or unhandled signal) -> restart after 1 s, <= 4 starts / 60 s, then inert with reason
  - inbox clean exit (code 0) -> no restart; harness unaffected
  - one malformed line never ends the read loop
DOES NOT:
  - parse peer frames, see keys, write the registry
```

```
CONTRACT: OMP adapter (extension, TS)
GUARANTEES:
  - session_start spawns the inbox with a clean env and --grid-dir (F49, S10); session_shutdown closes its stdin
  - on hello: sends observation immediately
  - on deliver: pi.sendMessage(rendered, {deliverAs:"followUp", triggerTurn:true}) in every state, then acks
    (F13, F15, S9; e2e2 run G): idle -> turn starts at once; busy -> runs after the current turn, bash not backgrounded
  - on interrupt: bash reports `aborted`; OMP runs bash in-process, so no OS process remains (e2e2 G3)
  - inbox crash -> same restart rule as the Claude adapter
  - on interrupt: ctx.abort(); reports native children as active/unknown (F4)
  - session_switch -> identity{native_id,cwd}
  - registers six tools that run `agentgrid grid <op> --json` as a child process (parent = OMP pid)
DOES NOT:
  - listen on a socket, parse peer frames, see keys
KNOWN LIMITATIONS:
  - under default flags the tools appear as xd:// devices; the model reads each tool's doc once before first use (F47, e2e2)
```

```
CONTRACT: adapter-channel.ts (shared TS)
GUARANTEES:
  - splits chunked stdout into lines; ignores stderr chunks; rejects lines failing the vector schema
  - reply(line) uses stdin (omp) or POST /v1/adapter with the hello token (claude)
DOES NOT:
  - decide verdicts
```

```
CONTRACT: dashboard grid view
GUARANTEES:
  - reads entries only through grid::registry::Reader; never writes the grid dir
  - Claude tiles join on process_identity; unmatched grid entries render as their own tile
  - unreachable shows last observation and its time, never idle
KNOWN LIMITATIONS:
  - OMP join needs relay hello fields (review R-4)
```

Checkpoint 2026-10-08: contracts written (step 7).

## 11. Observability

- Each process logs categories to stderr: bind/stand-down, refuse reasons, deadlines, kill path. It never logs message text or keys.
- The dashboard shows reachability, observation age, Herdr status and spawn relationships (R19).

## 12. Testing

- **Pure, plain data:**
  - `format` with vectors, including adapter lines shared with the TS tests;
  - `resolve`;
  - the inbox delivery state machine (ack, refuse, deadline, close-after-write, late ack);
  - the `ops::send` outcome mapper;
  - the registry liveness classification, given a fake `alive` function.
- **Process-level Rust tests on temp dirs:**
  - bind stand-down vs reload rebind;
  - 0700/symlink refusal;
  - key verification;
  - over-limit and in-flight caps;
  - lock-bounded registration.
- **Live smoke** (manual, as in `SPEC.md` §6): all four harness pairs (R3), Claude reload during a send, OMP `/exit` orphan check, Herdr launch/kill with descendant check.
- Every GUARANTEE above gets a test. Every ignored leaf gets none.

## 13. Rollout

- New crate `crates/grid`.
- `ProcessIdentity` and project identity move from `crates/dashboard` into it. This is a mechanical move, and the existing hook tests must still pass.
- `agentgrid grid …` subcommands are dispatched before TUI init, as `claude-hook` already is.
- New `integrations/claude/` plugin and `integrations/omp/agentgrid-grid.ts`. The relay and the existing ingress stay unchanged unless R-4(a) is accepted.

## 14. Pressure test

Supported leaves walked by group against the components above.

| Scenario class | Result |
|---|---|
| S1.1, S1.7, S1.8 dir absent/unsafe | Clean (C3, §9) |
| S2.1–S2.4 registration | Clean (C2, C4, C6) |
| S2.5 loaded twice | **Finding 1:** a reload and a double load look the same at the first probe (F12: the new inbox starts ~4 ms after SIGTERM; order not guaranteed). Fixed inside C6 with the 2 s live-holder window; no other component changes |
| S2.6.x identity change in process | Clean (adapter `identity` line; identity unchanged) |
| S2.7.1 Claude reload, idle and busy | Clean (F12 verified; flow 2) |
| S2.7.2 OMP reload | Pruned: OMP 18.8.5 has no extension reload (F12) |
| S2.8–S2.11, S2.13, S2.14 crash, exit, stale | **Finding 2:** "exit on stdin EOF" cannot be the Claude inbox's trigger if Claude closes spawn stdin at start (F51 unknown). Fixed inside C6: parent-liveness poll for both, EOF for OMP only |
| S2.12 registry bound | Clean (C4 lock) |
| S3.x discovery/addressing | Clean (C5) |
| S3.8 tool process identity | **Finding 3:** Claude may start the MCP server before the inbox registers (F46: started at launch). Fixed inside C7: bind per call, not at server start |
| S4.x send outcomes, S4.15 | Clean (C6 + C7) |
| S5.1–S5.15 receive | Clean. S5.3 waits on F31 (`unknown` until verified) |
| S6.1–S6.10 status | Clean (C7 live query + cached) |
| S6.11 Herdr | Clean (separate field); OMP pending F41 |
| S7.x interrupt | Clean (adapters); S7.13/S7.14 reported per ADR-0010 |
| S8.x kill | Clean (C7); S8.8 outside Herdr ignored |
| S9.x launch | Clean (C7, C8); S9.12 pending F40 rest |
| S10.x security | Clean within P9 |
| S11.1 one tile per session | **Finding 4:** the OMP relay hello has no native id or pid, so no join key exists → review R-4. This is an existing-spec boundary, not a component defect |
| S11.2–S11.5, S12.1–S12.3 | Clean |
| External dependency fails (Herdr, harness API, ps) | Contained in C8, adapters and C2 respectively |
| Likely change: new harness | New adapter only |
| Likely change: auth tightening | C3 only |
| Feature removed (delete grid) | Remove `crates/grid`, the subcommands and the integrations; dashboard loses one view |

Four findings: three are fixed inside a single component, and one is a spec-boundary question (R-4). None changes the model or the envelope, so the design proceeds without going back to step 4.

Checkpoint 2026-10-08: pressure test done (step 8); design.md written (step 9).

Checkpoint 2026-10-09: walking-skeleton stage 1 results and review fixes B1–B3, S1–S4, S7–S10 applied to §3, §6–§10. Stage 2 results applied: OMP followUp delivery, entry kept across SIGTERM, launch `unconfirmed` verified, F46/F47 closed.
Checkpoint 2026-10-10: stage 3 results applied: OMP correction after interrupt not stranded, by-name reload measured, Claude SIGKILL with a live inbox measured; Reader now deletes Dead entries and keys (§7, §10).

## 15. Rejected candidates

[design-candidates.md](design-candidates.md) (B, C, dismissed alternatives); decomposition alternatives D1, D3: [design-decomposition.md](design-decomposition.md#3-decompositions).
