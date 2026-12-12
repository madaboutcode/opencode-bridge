# Agentgrid coordination bus — decomposition (step 6)

Date: 2026-10-08. Inputs: [design-model.md](design-model.md), [design-scenarios.md](design-scenarios.md) (envelope plus addenda), [design-candidates.md](design-candidates.md) (A chosen), ADRs `docs/adr/0001`–`0017`. No contracts or design.md yet.

Checkpoint 2026-10-08: step 1 done. Decision line appended to design-candidates.md; F12, F29, F30, F40 updated and F43–F48 added in design-model.md; follow-up #2 addendum in design-scenarios.md (144 leaves, 139 supported, 5 ignored, 10 pending a fact).

Checkpoint 2026-10-08: step 2 done. ADRs written in `docs/adr/`: 0001–0012 (rules and mechanisms; 0012 records the recommended preference defaults as defaults), 0013–0017 (the five ignored scenarios: S1.5, S4.7.2, S8.8 outside Herdr, S10.3, S12.4).

## 1. Layers

Each layer absorbs one kind of complexity and exports a model the layer above uses without knowing what is beneath.

| Layer | Absorbs | Exports |
|---|---|---|
| L0 Platform | Unix sockets, 0700/0600 checks and symlink refusal, pid + birth-token sampling and liveness (existing code: `crates/dashboard/src/claude/hook.rs` `ProcessIdentity`), the Herdr CLI | `ProcessIdentity`, `is_alive(identity)`, private-dir handles, `herdr` calls with typed results |
| L1 Grid format | Wire frames, registry entry, adapter-channel lines; versioning; bounds on decoded input | Typed frames and entries; decode either succeeds or returns a category |
| L2 Grid core | The rules of A: outcome mapping, attribution, inbox bounds, single-writer registry, name resolution, kill/launch/interrupt semantics | Per-session **inbox** role; **ops** (`list`, `resolve`, `send`, `status`, `interrupt`, `kill`, `launch`, `options`) as caller-side functions |
| L3 Harness adapter | One harness's API: hand a message to harness input, abort a turn, observe activity, notice native-id and cwd changes | The adapter channel: `ack`, `observation`, `identity`, `interrupt-result` |
| L4 Surfaces | How a caller reaches ops: model tools, a CLI, the dashboard | Six tools plus launch options (R3, R10); registry view for the dashboard |

No forwarding-only layer: L1 exists because three runtimes (Rust, Claude mod TS, OMP TS) must agree on bytes; L3 exists because only it can touch a harness.

## 2. Invariants and their single enforcer

Enforcers named for the recommended decomposition (D2, §4). The last column shows where D1 would need a second implementation.

| # | Invariant | Source | Enforcer (D2) | D1 |
|---|---|---|---|---|
| I1 | One writer per registry entry; atomic replace; key in a separate 0600 file, never in the entry | ADR-0002, ADR-0007 | `grid::registry::Writer`, run only inside the session's inbox process | Rust + OMP TS |
| I2 | Liveness only from pid + birth token; reader cleanup never deletes a live entry; unparseable = `unknown` | ADR-0002 | `grid::registry::Reader` | same |
| I3 | Identity = harness pid + birth token; stable across clear/switch/reload; never reused | ADR-0003 | `grid::identity::mint`, called once by the inbox at start | Rust + OMP TS |
| I4 | One inbox per identity; rebind only after connect-probe ECONNREFUSED; a second instance stands down | ADR-0005 | `grid::inbox::bind` | Rust + OMP TS |
| I5 | A message exists only inside one open request; no store, replay or resend; sender re-reads the registry at most once before connecting (S4.15) | ADR-0001, R13 | Inbox: no queue type exists. Sender: `grid::ops::send` | Rust + OMP TS (inbox side) |
| I6 | Recipient verdict `confirmed` only after the adapter's ack for that message id | ADR-0004 | `grid::inbox::delivery` (pure state machine, one per message) | Rust + OMP TS |
| I7 | Sender returns `confirmed`/`failed` only from a recipient verdict frame; transport loss after write or deadline → `unconfirmed`; late verdicts ignored | ADR-0004, R14 | `grid::ops::send` | same |
| I8 | Adapter acks only after handing the message to harness input; never awaits the model; Claude does not await `$.prompt.submit` | ADR-0004, F48 | Each harness adapter (inherently per harness) | same |
| I9 | Only authenticated connections are served; dirs 0700; wrong mode or symlink refuses | ADR-0007 | `grid::auth` (bind-time dir check, accept-time key check) | Rust + OMP TS |
| I10 | Attribution header is built from the authenticated sender, never from message text | ADR-0007, R24 | `grid::inbox` stamps it before the line reaches the adapter | Rust + OMP TS |
| I11 | Inbox refuses a message addressed to an identity it does not hold | S5.10 | `grid::inbox` | Rust + OMP TS |
| I12 | Inbox bounds: message size, requests in flight, frame read timeouts; over-limit fails visibly, other inboxes unaffected | R25 | `grid::inbox::limits` | Rust + OMP TS |
| I13 | Registry size and concurrent-launch bounds | R25, S2.12, S9.10 | `grid::registry::Writer` and `grid::ops::launch`, both under one advisory lock file in the registry dir (count live entries plus pending-launch markers) | same |
| I14 | Observation states are harness fact; unknown is explicit, never idle; reachability separate from freshness | R16, R17 | `grid::observation` type (no implicit default) + adapter fills it; `grid::ops::status` adds reachability | same |
| I15 | Herdr status shown beside, never merged | ADR-0011 | `grid::ops::status` (two labeled fields) | same |
| I16 | Interrupt `completed` only after the harness reports the turn stopped; per-item stopped/active/unknown | ADR-0010 | Adapter | same |
| I17 | Delivery mode: OMP `steer` busy / `triggerTurn:true` idle; Claude `$.prompt.submit` | ADR-0010 | Adapter | same |
| I18 | Kill: pane close when a pane is recorded, else signal only after birth-token match; `confirmed` only on observed absence | ADR-0009 | `grid::ops::kill` | same |
| I19 | Launch: Herdr only, controlled env, correlation token, identity returned only after the registration appears | ADR-0008 | `grid::ops::launch` | same |
| I20 | Name resolution: one registry read, caller's project, ambiguity fails with candidates, gone identity never rebound | R5, R6, ADR-0012 | `grid::resolve` (pure, over a registry snapshot) | same |
| I21 | A tool process acts only as its own session; if it cannot bind, tools fail `not registered` | S3.8 | `grid::ops::Caller::bind` at MCP-server / CLI start | same |
| I22 | Keys and message text never appear in results or logs | R10, R25 | Result types carry no key field; logging categories only (existing convention) | Rust + OMP TS |

No invariant is left without an enforcer. I13 is enforced only among processes that take the lock; that is every grid writer, so it holds within scope. Same-UID bypass is out of scope (ADR-0016).

## 3. Decompositions

### D1 — Layer-first, honoring ADR-0006 (OMP listens directly)

- `crates/grid` (new lib): L0–L2 in Rust. The Claude inbox is a Rust subcommand (`agentgrid grid inbox`), spawned by the mod.
- OMP: `agentgrid-grid.ts` extension re-implements L1 + the inbox half of L2 (I1, I3–I6, I9–I12, I22) in TypeScript.
- Adapter channel: Claude only (stdout lines down, `$.http.fetch` up).
- Drift control: `crates/grid/PROTOCOL.md` + golden vectors (`crates/grid/testdata/vectors/*.jsonl`: frames, entries, expected verdicts) run by Rust tests and by a Bun test against the OMP codec.

### D2 — By trust boundary: everything that speaks the wire, holds a key or writes the registry is one Rust component

- Same `crates/grid` as D1, but **both** integrations spawn `agentgrid grid inbox`. Harness code never parses a peer frame, sees a key, or writes a registry file. It speaks only the adapter channel.
- One wire implementation (Rust, server and client). The two TS adapters share one small adapter-channel module (`integrations/shared/adapter-channel.ts`, copied into each package at install) tested against the adapter-channel vectors.
- Supersedes ADR-0006 if adopted: one extra process per OMP session; the OMP spawn-and-stream path is unverified (the Claude one is, F29).

### D3 — By failure isolation: one per-session Rust process serves both the inbox and the model tools

- The plugin-listed MCP server (`agentgrid grid mcp`) is the inbox holder; Claude's mod reaches it through `$.mcp.call` (F45) instead of a mod-spawned helper, so a mod reload would not take the inbox down.
- Rests on unverified facts: MCP servers survive mod reload, OMP can host the same MCP server (F47), the server can learn its harness pid (F46). Mixes two lifetimes (tool server restarts drop the inbox and vice versa).

## 4. Comparison on likely 12-month changes

| Change | D1 | D2 | D3 |
|---|---|---|---|
| Add a protocol field or op (e.g. capability flag, new status field) | Rust + OMP TS + vectors | Rust (+ adapter only if the harness must act) | Rust |
| Harness API drift (mod API, OMP events) | one adapter | one adapter | one adapter, plus MCP lifecycle risk |
| New harness (this repo already drives opencode2) | new inbox implementation or adopt Rust inbox — i.e. becomes D2 | new adapter only | new adapter, needs MCP host |
| Auth tightening (S10.3 re-entry: peer-pid binding) | two places | one | one |
| Registry schema change for the dashboard | Rust writer + TS writer + reader | Rust only | Rust only |
| Bounds / deadline tuning (R12, R25 numbers) | two places | one | one |
| Tool UX changes | MCP server (+ OMP wrappers if F47 says no MCP) | same | same |
| Herdr changes | `grid::ops::{launch,kill}` | same | same |

D2 keeps every listed change inside one component except harness-API drift, which is inherent to adapters. D1 spreads four of eight across two languages. D3 matches D2 on change containment but is built on three unverified facts to solve a problem (reload outage, ~108 ms, F12) that is already handled honestly.

## 5. Where code lives (D2)

| Path | Contents | Shared / per harness |
|---|---|---|
| `crates/grid/` (new lib, lib name `grid`) | `format/` (L1, `PROTOCOL.md`, `testdata/vectors/`), `identity`, `registry`, `auth`, `inbox`, `resolve`, `observation`, `ops/{send,status,interrupt,kill,launch,options}`, `herdr`, `mcp` (hand-rolled JSON-RPC, repo convention). Pure core (`format`, `resolve`, `inbox::delivery`, outcome mapping) testable with plain data | Shared |
| `crates/dashboard` | `main.rs` dispatches `agentgrid grid {inbox,mcp,<op>}` before TUI init (precedent: `claude-hook`). Dashboard reads the registry through `grid::registry::Reader` and joins tiles on harness + native id (S11.1). `ProcessIdentity` moves from `claude/hook.rs` to `grid::identity` and the hook imports it (one implementation of the birth token) | Shared binary; existing ingress unchanged (S11.5) |
| `crates/opencode-client`, `crates/opencode-bridge` | Untouched. opencode2 has its own HTTP API; nothing here fits | — |
| `integrations/claude/` (new; plugin dir) | Manifest: hooks + `mcpServers: agentgrid grid mcp` (F45). Mod: spawn inbox with controlled env in `session.start` (F44); adapter channel; `$.prompt.submit` without await; `$.turn.abort`; observation from hook events; native-id change detection (F9) | Per harness |
| `integrations/omp/agentgrid-grid.ts` (new; separate from `dev/omp-extension/agentgrid-relay.ts`) | Spawn inbox; adapter channel; `pi.sendMessage` steer/triggerTurn; `ctx.abort()`; observation; `session_switch`. Tools: the same MCP server if OMP takes MCP config, else six thin extension tools that run `agentgrid grid <op> --json --as <own identity>` (F47) | Per harness |
| `integrations/shared/adapter-channel.ts` | Line parser + ack/observation poster; copied into both packages by `make install` | Shared TS |

The relay stays a separate extension so the monitoring path (omp.md R19–R24) and the grid path fail independently. Cost: the OMP grid adapter keeps its own small activity fold beside the relay's.

**Defined once.** `crates/grid/PROTOCOL.md` is the single definition of the wire frames, registry entry and adapter-channel lines, each carrying a version; readers refuse an unknown major version. Golden vectors in `crates/grid/testdata/vectors/` are checked by Rust tests and, for the adapter channel, by the TS tests of both adapters. Under D2 the peer wire has one implementation, so drift is possible only on the adapter channel, which is small and vector-tested.

**Tool exposure.** All six tools plus launch options are one Rust MCP server. The caller identity is bound at server start (I21) by finding the registry entry whose harness pid is an ancestor of the server process (F46, unverified). Claude reaches it through the plugin manifest. OMP reaches it through MCP config or extension wrappers (F47). A human or the dashboard uses the same ops through the CLI without an inbox; ADR-0004 makes that possible.

## 6. Recommendation

**D2.** Deciding scenario: **S4.5 under R3** — a recipient disconnects mid-delivery and the sender must see `unconfirmed`, identically whether the recipient is Claude or OMP. In D1 that timing edge (with S4.4.1 late ack and S2.5 double-load stand-down) is implemented twice; golden vectors check bytes, not timing, so the two inboxes can disagree exactly where tests are thin, and R3 makes any disagreement a spec violation. D3 is the wrong cut because it couples tool-server and inbox lifetimes and rests on F45–F47, which are unverified.

Adopting D2 needs a superseding ADR for ADR-0006 (Ajeesh's decision that the OMP extension listens directly). If he keeps ADR-0006, use D1 with the vector suite and accept the duplicated enforcers listed in §2.

Facts to verify before contracts: F43 (harness pid source for the inbox; both D1 and D2), F46 (tool-process caller binding), F47 (OMP tool exposure), the OMP spawn-and-stream path (D2 only), F12 rest (reload while busy, OMP reload).
