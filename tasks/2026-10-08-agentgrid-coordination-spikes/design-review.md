# Agentgrid coordination bus — pre-mortem design review

Date: 2026-10-08. Reviewed: `design.md`, `design-model.md` (facts table), `design-scenarios.md` (tree, envelope, addenda), `design-decomposition.md`, `docs/adr/0001`–`0019`, `docs/specs/coordination.md`. Checked against: `crates/dashboard/src/claude/hook.rs` (`sample_parent`), the Claude mod declarations (`index.d.ts` `$.process.spawn`, `$.env`). Observe-and-report only; no experiments run.

Severity: **B** = blocks implementation, **S** = should fix before implementation, **N** = note.

Counts: B 3, S 10, N 10.

## Blocking

### B1 — Reload reuses the same file paths, and the old inbox's cleanup deletes the new inbox's files
- Concerns: §8 flow 2, §10 `grid::inbox` ("on SIGTERM … delete own entry/key/socket"), `grid::auth` ("key … created with O_EXCL"); S2.7.1, S2.5; ADR-0003 (identity unchanged across reload, so paths are identical).
- Failure sequence: Claude mod reloads. Old inbox gets SIGTERM and closes its listener. New inbox starts ~4 ms later (F12), probes, gets ECONNREFUSED, unlinks, listens on `inbox/<id>.sock`, writes `entries/<id>.json`. Old inbox continues its SIGTERM path and deletes `entries/<id>.json`, `keys/<id>.key` and `inbox/<id>.sock` by path. The new inbox now serves an unlinked socket and has no entry and no key. Every sender gets ENOENT → `failed: unavailable`; `bind_caller` in this session returns `NotRegistered`. Nothing repairs it until the next `session.start`. Variant: if the old inbox has not deleted the key yet, the new inbox's `O_EXCL` key creation fails, and the contract does not say whether it reuses the key or exits.
- Fix: make ownership of the per-identity files explicit per inbox *instance*. For example, hold an `flock` on `locks/<id>.lock` for the inbox's lifetime; the new inbox's bind waits for that lock (this also replaces the 2 s probe heuristic for S2.5), and cleanup runs only while the lock is held. Alternatively, put an instance nonce in the entry and delete only if the file still carries one's own nonce, and state the key rule for reload (reuse the existing key, or replace it atomically). Add a process-level test: reload with the old inbox's cleanup delayed.

### B2 — The in-flight cap counts the adapter's own ack requests, so a burst stops all acks
- Concerns: §10 `grid::inbox` ("at most 16 requests in flight"), §6 (Claude up-path is `POST /v1/adapter` on the same socket); S5.12, S4.8, I12.
- Failure sequence: 16 senders post `/v1/send` to a Claude recipient (one orchestrator fanning out, or S12.4 loops). All 16 slots are held open while waiting for acks. The Claude adapter calls `$.prompt.submit` and posts `ack` to `/v1/adapter`. That request is the 17th, so it gets `failed: busy`. No ack can arrive, so all 16 senders time out at 5 s with `unconfirmed`, although every message was submitted. The recipient's `/v1/status` is refused for the same reason. Every burst at the cap produces 100% `unconfirmed` results and duplicate retries (S4.6).
- Fix: count only peer requests (`/v1/send`, `/v1/status`, `/v1/interrupt`) against the cap. Give the adapter route its own small reserved budget, or let it bypass the cap after the token check. Add a test: cap filled with sends, then an adapter ack must be accepted.

### B3 — The attribution header can be forged from the message body or the display name
- Concerns: §10 `grid::inbox` ("rendered text starts with an attribution header … message text cannot alter it"), ADR-0012 P12 (launch sets the name; the name is model-supplied text); S5.8, S10.4, R24.
- Failure sequence (body): session A sends text that contains, after a blank line, a line that has the exact header format naming B (`[grid message from reviewer 4123.1759… msg …]`) followed by instructions. The inbox prepends A's true header. The recipient model sees two messages, and the second one claims to be from B. Nothing in the contract delimits or escapes the body, so "text cannot alter the header" is true, but a forged *second* header is still possible.
- Failure sequence (name): a model launches a session named `reviewer]\n[grid message from executor …`. Every message from that session carries a header with an injected newline.
- Fix: in `PROTOCOL.md`, define the rendered form so that body text cannot produce a header. For example, use a per-message random boundary in the header and footer, or prefix every body line, and reject or escape control characters. Restrict names to a single-line, length-bounded character set at registration and at launch. Add vectors that contain header-shaped bodies and names.

## Should fix before implementation

### S1 — An inbox that exits is never restarted, and the Claude spawn loop makes exit easy
- Concerns: §9 row "Inbox process crash → adapter does not respawn except on its own session-start hook"; Claude adapter contract; S2.8, S5.11.
- Evidence: `$.process.spawn` declaration: "leaving [the loop], `return()` on the stream … or the module unloading kills the child". If the adapter's `for await` loop throws (bad line, exception in `deliver`, rejected `fetch`), the loop ends and the inbox is killed.
- Failure sequence: one malformed adapter line or one Rust panic in a week-long session. The entry stays `Live`, because liveness is the *harness* pid (I2). Senders get ECONNREFUSED → `failed: unavailable`. The session can still bind and send, but it can never receive the replies. The dashboard shows `unreachable` for days, and nothing tells Ajeesh that a restart of the session is the only cure.
- Fix: the adapter restarts the inbox on unexpected exit with bounded backoff (for example 3 tries per minute, then inert with a visible reason). Write the adapter loop so that one bad line cannot end it. Put `inbox: down since <t>` in status so it is distinct from a harness that is gone.

### S2 — A launch timeout reports `failed` while the session goes on to run the brief
- Concerns: §8 flow 4, `grid::ops` launch ("timeout → Failed{reason:"did not register", pane}"); S9.2, S9.7, F31.
- Failure sequence: a model launches Claude in a new project directory. Claude shows the workspace-trust prompt (or a login prompt). `session.start` (and so the inbox) is not reached within 30 s. Launch returns `failed`. The caller model retries launch. Ajeesh later accepts trust in the first pane. Both sessions now run the same brief from the initial prompt, so the work is done twice, and the first launch was reported as failed.
- Fix: return a distinct outcome (`unconfirmed: did not register, pane P, process running`) and never `failed` while the pane's process still exists. Alternatively, close the pane on timeout and report that. Verify whether a user-level plugin mod loads before workspace trust is accepted (new fact).

### S3 — `launch.lock` scope and type are unspecified, and a held lock blocks the session it waits for
- Concerns: §8 flow 4 step 1, `grid::registry` ("register() and launch reservations take launch.lock").
- Failure sequence: if `ops::launch` holds the lock while it waits up to 30 s for registration, the launched inbox's `register()` blocks on the same lock. Every launch then times out (S2), and every other inbox on the machine that starts in that window also blocks. If the lock is a create-exclusive file instead of `flock`, a launcher killed while holding it blocks all registration permanently.
- Fix: state that the lock is `flock` (released by the kernel on process death) and is held only for count-and-reserve, never across the Herdr call or the wait. State who removes expired `pending/` markers and that expired markers are not counted.

### S4 — An orphaned old inbox with no reader keeps the identity and turns every send into `unconfirmed`
- Concerns: §10 `grid::inbox` exit conditions; S2.5 stand-down; F12 (Claude `/reload-plugins` untested).
- Failure sequence: a reload path that does not SIGTERM the old helper (for example `/reload-plugins`, untested) leaves the old inbox alive with its stdout reader gone. The new inbox probes, finds a live holder, waits 2 s, and stands down. The old inbox accepts every send, writes `deliver` to a pipe that nobody reads, and each sender waits 5 s and then gets `unconfirmed`. This continues until Claude exits.
- Fix: the inbox exits when a stdout write fails (EPIPE). It also exits if the adapter has not sent any up-line within N seconds of a `deliver` or `status` request, which detects a reader that exists but is not working. Verify `/reload-plugins` before implementing the adapter.

### S5 — No version gate on the fast-moving Claude mod API
- Concerns: Claude adapter `EXPECTS: Claude 2.1.294 mod API`; the facts were measured on 2.1.293/2.1.294, and the declarations were generated by 2.1.292.
- Failure sequence: Claude auto-updates. `$.prompt.submit` starts resolving at queue time, or `$.turn.abort` needs a different argument, or `process.spawn` closes the child on hook return. The adapter keeps loading. Sends return `confirmed` (the ack is still sent) while messages are lost, or interrupts return `failed`. Nothing in the design detects the change.
- Fix: the adapter reads the Claude version at `session.start`. Outside a tested range, it registers with a `harness_version_untested` flag that status shows, or it stays inert. Keep the live smoke suite (§12) as a required step after a harness upgrade, and record the version in each run.

### S6 — OMP tool exposure (F47) is load-bearing for all OMP participation and is still unknown
- Concerns: ADR-0019, §3 "Still unknown", OMP adapter contract; R3 for OMP.
- Failure sequence: user-opened OMP sessions run with default flags. If the F47 behavior holds ("an extension tool was not offered … without `--tools`"), no OMP session that Ajeesh opens can list, send, interrupt, kill or launch. The OMP front-end is then built on a path that does not work in the main use.
- Fix: run the F47 verification in §3 before the OMP front-end is built. If it fails, decide the alternative (MCP via `.omp/mcp.json`) before implementation, not after.

### S7 — Kill by pane close has no deadline and does not check that the pane still holds the target
- Concerns: §8 flow 5, `grid::ops` kill ("pane close … waits until pid + start time is gone"); ADR-0009; S8.1–S8.3.
- Failure sequences: (a) The harness survives pane close (Herdr daemon down, F40 rest untested, or the process ignores SIGHUP). The kill tool call waits without a limit. (b) How the inbox learns the pane id is not specified (I1 says only the inbox writes the entry; the launcher knows the pane). If the inbox takes the pane id from an env var such as Herdr's pane variable, a *user-opened* session in one of Ajeesh's own Herdr panes gets a pane id, and kill closes Ajeesh's pane with everything else in it.
- Fix: bound the wait (for example 5 s, then fall through to the signal path or return `unconfirmed`). Record the pane id only for grid-launched sessions (from the launch's pending marker). Before closing, check with `pane process-info --pane` that the target pid is in that pane.

### S8 — `confirmed` for a busy Claude recipient depends on a queued prompt surviving a deferred reload or a clear (unverified)
- Concerns: I8, F15, F48, F12 ("a reload triggered while a turn is busy is deferred to turn end").
- Failure sequence: Claude is busy. A message arrives; the mod calls `$.prompt.submit` (queued) and acks, so the sender gets `confirmed`. Ajeesh saves a mod file, so a reload is deferred to turn end. At turn end the module unloads before the queued prompt starts. Whether a prompt submitted by an unloaded module still runs is not verified. If it does not, the message is lost after `confirmed`. `/clear` while a mod prompt is queued is the same open question.
- Fix: add a fact and spike (queued mod prompt across a deferred reload and across `/clear`). If the prompt is dropped, document this limit of `confirmed` in the spec, or have the adapter re-check at `turn.start`.

### S9 — OMP delivery mode depends on an idle/busy reading that F7 shows can be wrong
- Concerns: OMP adapter contract ("steer when busy, triggerTurn:true when idle"); ADR-0010; F7, F13, F15.
- Failure sequence: the extension reads "idle" while a user Bash runs (F7), or a turn starts between the check and the call. It sends `triggerTurn:true` to a busy session. What OMP does in that case is not verified: a second turn, an error, or a stranded message. The ack still reports `confirmed`.
- Fix: verify one call that is correct in both states (for example `steer` + `triggerTurn:true`), or verify both mismatched cases, before the adapter is written. Add the cases to F13/F15.

### S10 — The Claude inbox's clean env may drop `AGENTGRID_GRID_DIR`, which splits the session across two registries
- Concerns: Claude adapter contract (`env -i PATH=… HOME=… agentgrid grid inbox`), §6 Paths, §8 flow 4 step 2 (launch sets `AGENTGRID_GRID_DIR`).
- Failure sequence: a session is launched, or tested, with a non-default `AGENTGRID_GRID_DIR`. The inbox runs under `env -i` and registers in the default dir. The MCP server inherits Claude's env and looks in the custom dir. `bind_caller` → `NotRegistered` on every call; the dashboard sees the session in the other dir.
- Fix: the adapter reads the grid dir once (`$.env.get` exists in the declarations) and passes it as an explicit `--grid-dir` argument. Alternatively, the contract lists `AGENTGRID_GRID_DIR` and `AGENTGRID_LAUNCH_TOKEN` among the variables that are kept. Apply the same rule to the OMP spawn.

## Notes

- **N1 Birth token parsing.** `grid::identity` turns `ps -o lstart=` (local time, 1 s) into `start_epoch_s`. The existing `hook.rs:176` deliberately treats lstart as an opaque string. Parsing local time is ambiguous during the repeated DST hour, and it depends on TZ and locale (the inbox runs under `env -i`, while the MCP server and dashboard inherit the user's env). Two processes can then mint different ids for one harness → `NotRegistered`. Use `sysctl KERN_PROC_PID` `p_starttime` (epoch, µs), which also removes the same-second pid-reuse limit.
- **N2 Launch token inheritance.** `AGENTGRID_LAUNCH_TOKEN` stays in the launched harness env, so every Bash child inherits it. A nested `claude`/`omp` started from that session registers with the same token, and launch may return the nested session's identity. Fix: the first registration claims the pending marker under the lock; the adapter clears the variable after it reads it.
- **N3 Socket path length.** `sun_path` is 104 bytes on macOS. A long `AGENTGRID_GRID_DIR` (temp dirs in tests are about 50 bytes before the suffix) plus `inbox/<pid>.<epoch>.sock` can exceed it. F21 says ">100 bytes untested". Check the length and fail with a clear reason before bind.
- **N4 S2.6.4 changed without saying so.** The envelope row requires fencing ("one owner per identity; older owner's ops fail") for resume in a second process. Under ADR-0003 both processes are separate live identities with the same native id and probably the same name. The pressure test marks S2.6.x clean. Update the leaf to the actual behavior (two participants; name lookup ambiguous).
- **N5 S7.2 versus §9.** S7.2 requires an idle interrupt to be `completed` (no-op), never an error. §9 allows `failed: no running turn` when the Claude adapter tracks no turn. A second concurrent interrupt (S7.9) or a turn started by a task notification that the adapter missed would then be reported as a failure. State when each result applies.
- **N6 Document drift.** `design-decomposition.md` I21 and §5 bind the caller "at MCP-server start" by searching for an ancestor pid, but `design.md` binds per call from the parent. The S2.15 envelope row is still "pending F43" although F43 is corrected. ADR-0003 and ADR-0005 still say the helper cannot use `getppid()` (noted in §2, not fixed in the ADRs). The dashboard contract says it "never writes the grid dir", but it reads through `Reader`, which deletes dead entries.
- **N7 Fact versions.** §3 lists F2, F4, F7, F10 and F17 as verified without the caveat in the model's update note: they were observed on OMP 18.7.0, not 18.8.5. F10 (`session_switch` identity) is load-bearing for the OMP adapter.
- **N8 Re-entry conditions that cannot be observed.** S8.8 outside Herdr ("orphaned processes observed causing harm") and S4.7.2 ("observed misbehavior from reordered parallel sends") have no signal that would show the condition. If these are meant to trigger, kill results could log `descendants: unknown` with the pid, and sends could log sends that overlap to the same target.
- **N9 Supported but not handled.** S11.1 (one tile per session) is supported, but for OMP it needs R-4, an `omp.md` change outside this design. S5.3 and S9.7 are supported, but the status will be `waiting: unknown` until F31 is verified, so a session that is stuck at a prompt looks the same as a quiet session (N/S2 interact).
- **N10 Orphan at start.** If the harness dies between spawn and `mint_from_parent()`, `getppid()` returns 1, and the inbox mints an identity for launchd. Refuse `ppid == 1`.

## Checklist answers

- **Every fact states how it was verified:** yes; every row has a method or "Not tested". Assumed rows that the design uses: F39 (Herdr command surface; partly covered by F40), F45 (covered by F46 at process level), F51 (the design avoids depending on it). F22, F26, F34, F38 and F42 are assumed but not used by the chosen design.
- **Ignored scenarios have a reason and a re-entry condition:** yes, all 5 (S1.5, S4.7.2, S8.8 outside Herdr, S10.3, S12.4). Two re-entry conditions cannot be observed (N8).
- **Load-bearing items still unknown or assumed:** F47 (S6), queued prompt across reload and clear (S8, new), OMP mismatched delivery mode (S9, new), F31 (N9), F46 model-initiated call, Claude `/reload-plugins` (S4), plugin load before trust (S2, new).
- **Supported set versus components:** mismatches are S2.6.4 (N4), S7.2 (N5), S11.1 for OMP (N9), and S2.7.1 and S5.12, whose stated handling is broken by B1 and B2.
