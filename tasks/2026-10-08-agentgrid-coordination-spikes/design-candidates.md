# Agentgrid coordination bus — candidate models

Date: 2026-10-08. Steps 4–5 of `software-design`. Inputs: [design-model.md](design-model.md) (facts F…, preferences P…) and [design-scenarios.md](design-scenarios.md) (tree, envelope, and the 2026-10-08 addendum). This file contains no components, contracts or ADRs.

Checkpoint 2026-10-08: facts updated (F13–F16, F21 verified; F36–F42 added; P3, P4, P9 answered; tree revised to 139 leaves). Candidates follow.

## Context for a cold reviewer

- **Scenarios:** 139 leaves; 134 supported, 5 ignored (S1.5, S4.7.2, S8.8, S10.3, S12.4). 8 supported leaves wait on an unverified fact and 7 on a preference.
- **Settled:**
  - no hub process (P3);
  - launched sessions are interactive Herdr panes (P4);
  - same-UID processes are out of scope (P9);
  - local only;
  - ack-or-fail delivery with no retention, replay or retry;
  - one Agentgrid interface;
  - interrupt and kill are separate operations;
  - no ownership restriction on control.
- **Facts verified live or by inspection that the candidates rest on:**
  - F1, F2: busy receive works on both harnesses.
  - F13: OMP idle needs `triggerTurn:true`.
  - F14: Claude abort works but leaves the Bash running.
  - F15: queued-input order after an abort.
  - F16: OMP extension abort.
  - F20: the Claude mod has no socket API.
  - F21: Claude `http.fetch` reaches arbitrary Unix socket paths.
  - F36: Claude's own registry has no hub.
  - F37: stale socket files exist.
- **Assumed and load-bearing:**
  - F29: a mod-spawned child's stdout reaches the mod during busy turns. Only the Biztier source shows this.
  - F42: the Claude `$.fs` API cannot rename or set file modes. Known from declarations only.
  - F39: Herdr behavior, known from docs and use.
- **Open preferences:** P1 worktrees, P2 omitted account, P5 identity after clear, P6 permission mode, P7 ambiguity, P8 unsupported selection, P10 visible message id, P11 delivery while a human is active, P12 naming.

## Rules every candidate shares

These follow from settled answers and verified facts. They are not choices between candidates.

- **Registry:** each session's integration is the only writer of that session's registry entry.
  - The entry holds the grid identity, harness, native id, cwd, project, name, pid with birth token, inbox address, and the latest activity observation with its time.
  - Liveness is decided from pid + birth token, never from file or socket presence (F37, S2.13).
  - The dashboard reads the registry.
- **Launch:** launch goes through Herdr (`pane split`/`tab create` with an explicit cwd and env) and passes a launch-correlation token. The launched integration registers with that token, and launch returns its identity (S9.2). The env is controlled (S9.8).
- **Interrupt:** interrupt is a request to the target's integration, which calls the harness abort (F14, F16). The result lists the main turn, tools and native children as stopped, active or unknown. On Claude the Bash shows as still running (S7.13).
- **Kill:** the caller checks pid + birth token, signals the process, or closes the Herdr pane when the session is in one, and reports `confirmed` only when the process is gone (S8.1–S8.3).
- **Harness input:** OMP uses `triggerTurn:true` with `steer` while busy (S5.14, S7.14). Claude uses `$.prompt.submit` (F3, F15).
- **Herdr status:** Herdr `agent_status` is a second, separate source. It is shown beside the integration's observation and never merged into it (S6.11).

The candidates differ in three ways:
- who owns a message in flight;
- what carries the grid identity;
- how the Claude side receives.

## Candidates

### A — Per-session socket inbox, process-scoped identity

Each session owns a private Unix-socket inbox; a message lives only inside one open request, so ack, refusal or deadline decides the outcome on the connection. Identity is minted per harness process (pid + birth token), so clear, switch and reload keep it. OMP's extension listens directly (F2). Claude's mod spawns a helper that serves HTTP on a Unix socket, streams messages to the mod, and takes the ack back through `http.fetch` (F21). Pattern: actor mailbox plus registry directory (F36). Special cases: 2. Worst: Claude reload kills the helper. Gives up: one extra process per Claude session.

### B — Filesystem mailbox with atomic claim, process-scoped identity

Each session owns a spool directory. The sender renames a message file in; the recipient's claim-rename or the sender's take-back at the deadline wins, so the sender knows exactly whether it was taken. Identity as in A. Both integrations poll on a timer; Claude's poll is the verified receive path (F1), with renames and modes done through `$.process.run` (F42). Pattern: Maildir, claim by rename. Special cases: 4. Worst: non-atomic status writes from Claude. Gives up: polling latency; message text briefly on disk.

### C — Ride Claude's native peer messaging, native-id identity

Claude recipients are reached through Claude's own registry and socket (F36), with the mod's `session.receive` hook intercepting and acking; OMP gets an inbox as in A. Identity is the harness native id. The ack returns as a separate message correlated by id. Pattern: adapter over two native transports. Special cases: 9. Worst: clear changes the native id (F9), breaking remembered addresses without an alias table; depends on Claude's unpublished `peerProtocol` and unverified sender attribution (F38). Gives up: one transport and stable identity, in exchange for reusing Claude's inbox.

### Dismissed before comparison

- **Hub/broker process.** Ruled out by P3. No supported scenario forces one:
  - S1.4 (split brain) cannot happen without a hub.
  - S9.10 (launch bound) can be enforced approximately by counting live registry entries before launch.
  - Ordering is required only per sequential sender (S4.7.1), and the recipient's inbox gives it.
- **Registry derived from Herdr and harness registries.** User-opened sessions outside Herdr would not be discoverable, which violates R2 (S2.1, S2.2). Herdr status for OMP panes is unknown (F41). Herdr remains a launch and process tool and a second status source.
- **Claude receive by mod polling, combined with A's socket inbox for OMP.** This is A and B mixed. It is kept as A's fallback if F29 fails (see the recommendation), not presented as a separate model.

## Branch-by-branch check against the supported set

- **F**: follows from the candidate's rules.
- **S**: needs a special case.
- **—**: same handling as the other candidates, not counted.

| Scenario group (supported leaves) | A | B | C |
|---|---|---|---|
| Registry and discovery: S1.1, S1.8, S2.1–S2.4, S2.12, S2.13, S3.x | F | F | **S**: two registries, and discovery must scan several `CLAUDE_CONFIG_DIR`s (S9.14) |
| Identity change in a process: S2.6.1–S2.6.3, S2.6.5, S3.4.2, S5.10 | F: identity tied to the process | F | **S**: native id changes, so an alias chain is needed |
| Resume in a new process while the old one is alive: S2.6.4 | F: the pid differs, so it is a new identity | F | **S**: two processes have one native id |
| Integration loaded twice in one process: S2.5 | **S**: second helper detects a live inbox and stands down | **S**: two pollers are safe through the rename claim, but two registry writers conflict | **S** |
| Reload, crash, reconnect: S2.7–S2.9, S5.11, S4.15 | **S**: Claude helper dies on module unload, then respawns and rebinds; senders see unavailable or re-resolve | F: nothing to rebind | F for Claude (Claude owns its socket); OMP as in A |
| Send outcomes: S4.1–S4.5, S4.4.1, S4.9, S4.10, S4.14, S5.13 | F: outcome decided on the connection | F, with exact taken/not-taken certainty | **S**: ack arrives later on a separate channel; deadline and correlation logic needed |
| Receive into the model: S5.1, S5.2, S5.4–S5.7, S5.14 | — | — | — (Claude side assumes native inbox queueing, F22) |
| Attribution: S5.8, S10.4 | F: integration stamps the sender from its own registration | F | **S**: sender identity in native frames is unverified (F38) |
| Bounds and bursts: S4.8, S5.9, S5.12, S9.10, S10.6 | F: accept and in-flight bounds at one listener | **S**: spool count is checked before writing, which is racy | **S**: Claude's native inbox bounds are not ours |
| Status and observation: S6.1–S6.11 | F: one writer publishes atomically and answers live queries | **S**: partial writes, or one `mv` subprocess per update (F42) | **S**: same F42 problem on the Claude side |
| Interrupt: S7.1–S7.3, S7.5–S7.14 | F: control request on the inbox | F: control file | **S**: a control request on Claude's native channel must be swallowed by `session.receive` so it never reaches the model |
| Kill: S8.x | — | — | — |
| Launch: S9.x | — | — | — (S9.14 is already counted above) |
| No retention after crash: S4.3, S4.9 | F: nothing is stored | **S**: orphaned spool files need an expiry rule | F |
| Dashboard join: S11.x | F: entry carries the native id | F | F |
| Waiting on a human: S5.3, S9.7 | — | — | — |
| **Special-case count** | **2** | **4** | **9** |

Worst-handled scenario:
- **A:** S2.7.1, a Claude mod reload. It depends on F12 (unknown): the declarations say a module unload kills spawned children.
- **B:** S6.1/S2.14, atomic status publication from Claude.
- **C:** S2.6.1 with S3.4.2, clear changing the native id.

## Recommended defaults for open preferences

| P | A and B | C (where it differs) |
|---|---|---|
| P1 worktrees | Each worktree is its own project, matching the dashboard's git-toplevel identity | same |
| P2 omitted account | Target harness default; the result reports the resolved account or unknown (F19, F32) | same |
| P5 identity after clear | Same grid identity, which falls out of process-scoped identity; the registry shows the new native id | **New identity**, because the native id changed; same identity needs an alias table |
| P6 permission mode | Harness default; the human is present in the Herdr pane (P4) | same |
| P7 ambiguous name | Fail and list the candidates | same |
| P8 unsupported selection | Fail visibly; report requested and resolved | same |
| P10 message id | Visible id line in the delivered text | Id inside the native message text |
| P11 human active | Deliver, with an Agentgrid attribution header | Claude decides, through its native inbox |
| P12 naming | Launch sets the name. Otherwise use the harness's own name (Claude `name`, F36), else `<harness>@<cwd basename>` | Claude's native name for Claude sessions |

## Recommendation

**Candidate A.**

**Deciding scenarios:** status publication and bounded receive (S6.1, S2.14, S5.12), together with honest send outcomes (S4.4–S4.5). A puts one long-lived owner per session in charge of the inbox, the bounds and atomic registry writes. B cannot do that from inside a Claude mod without a subprocess per write (F42). C splits ownership with Claude's unpublished protocol and loses identity stability across clear.

**Assumption that would flip it:** F29, that a mod-spawned helper's stdout reaches the mod promptly during busy turns, and that the helper can be respawned after a reload (F12). If either fails, use B's verified polling receive for Claude only, keeping A's socket inbox for OMP and A's identity rule. The worst case then becomes polling latency on Claude, not a change of model.

**What the search found that the starting understanding did not predict:**
- **Interrupt, then correct, cannot be clean on either harness.** Claude's abort leaves the shell running and later wakes the model with a task notification (F14). On OMP a queued pre-interrupt message precedes the correction or is stranded (F15).
- **The Claude mod cannot hold a socket or write files atomically** (F20, F42), so every candidate needs either a helper process or a subprocess per write.

## New fact gaps raised by this step

- F29 runtime: can a mod-spawned helper stream stdout during busy turns, with what latency, and does it respawn on `session.start` after a reload? This decides A versus the fallback.
- F42 runtime: is `$.fs.write` atomic? If it is, B loses one special case.
- F40: Herdr pane lifetime after the launcher exits, and whether `pane close` kills the pane's processes.
- F38: matters only if C is chosen.

## Decision

2026-10-08 — **Chosen: A** (Ajeesh). Why: fewest special cases (2); one long-lived owner per session for inbox, bounds and atomic registry writes; the flip assumption F29 and the reload path F12 were then verified live (`claude-control/report.md` "Follow-up 1"). Recommended defaults for P1, P2, P5–P8, P10–P12 stand as defaults, not as explicit choices. Ack path (lead's decision, open to override): the outcome returns on the send's own connection, after the recipient's mod or extension has taken the message (ADR-0004). ADRs: `docs/adr/0001`–`0017`.
