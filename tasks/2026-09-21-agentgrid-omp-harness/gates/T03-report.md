# T03 — gate report

**Conformance:** yes — the sealed binding's verdict is **YES on the fixed revision, and its verdict for the committed HEAD was `partial` because of one High finding (F8) it raised and I fixed**. Its words: committed HEAD `8b902aa` "fails the forbidden-content criterion due to F8"; the amended working-tree candidate is "yes, contingent only on the described `wire.rs` sanitizer fix being committed exactly and the final 102-check evidence remaining tied to that revision. On that candidate, the implementation gate criteria and T03 acceptance evidence are met; I found no remaining release finding."
**Calibration:** delivery profile version 1 · contract version 3 · Review Frame version 3 ("As of: contract version 3")
**Passes:** 2 loop passes under a substitute binding (pass 1 `partial` with seven findings — one Medium, six Low — all fixed; pass 2 `YES`), then the **definitive review by the sealed binding** `luna-high`, which raised one new High finding (F8) missed by the substitute, plus one repair-and-verification round with that same binding. Every finding from every round was triaged `Correct now`, fixed, and verified.
**Residuals:** none — the definitive reviewer found "no remaining release finding" after the F8 fix.
**Challenges:** none to delivery-profile v1 or the Review Frame. The definitive reviewer independently assessed every prior finding and both contested readings, agreed with all of them, and added F8.
**Contested:** two preserved under the substitute review (F1 remedy timing, F4 approval allowlist narrowing) plus one ruled-on tradeoff from the definitive review (`input.content`, which it ruled legitimate prompt evidence). Both original readings remain on the record below.

## Reviewer identity and binding

| | |
|---|---|
| Definitive reviewer (this revision) | `T3Implementer.T03ReviewerDefinitive` — agent `luna-high`, the sealed PLAN §10 reviewer role (transcript `history://T3Implementer.T03ReviewerDefinitive`) |
| Reviewer-reported route | "Session exposes `openai-codex/gpt-5.6-luna`; the task binding specifies `openai-codex/gpt-5.6-luna:xhigh` (the `xhigh` suffix is not separately exposed in-session)." |
| Earlier substitute reviewer | `T3Implementer.T03ReviewerMimo` — `mimo-pro` (MiMo V2.6 Pro via OpenCode Go), used during the provider outage; its two passes and seven findings stand as history below |
| Implementer | `T3Implementer` — `deepseek-flash` (distinct instance from both reviewers; never reviewed its own work) |
| Lens | `code-quality`, read and applied by both reviewers |
| Binding sources given | contract file path and delivery-profile path only — no re-inlined text, no suspected defects, no checklist. The definitive reviewer was additionally given the prior gate report as an explicit *input to check*, not as authority |
| Workspace | `/Users/ajeesh/Library/Application Support/workspace-manager/79671c27-omp-t3`, branch `omp-t3` (source checkout never edited) |

### Binding history (preserved as evidence, not erased)

The run config binds the reviewer to `luna-high`. The first spawns failed with no verdict at all:
`[openai-codex-2/gpt-5.6-luna] Codex error event: The usage limit has been reached
(code=usage_limit_reached)` — twice for the `luna`-named reviewer, once for the dedicated `reviewer`
agent, each failing within ~1.5s and producing no assistant turn. Blocking the gate on that outage
would have discarded a finished deliverable, so the two loop passes were taken from `mimo-pro` on a
different provider, at identical calibration and depth, with the substitution disclosed in this
report and to Main mid-run.

**Root cause, found after the outage report:** `task.agentModelOverrides` in
`~/.omp/agent/config.yml` pins the agent *names* `luna` and `reviewer` to
`openai-codex-2/gpt-5.6-luna`, the exhausted provider, while `modelRoles.luna` is exactly
`openai-codex/gpt-5.6-luna:xhigh`. The agent name `luna-high` carries no override entry, so it
resolves through `modelRoles.luna` to the exact selector and the working provider — which is what
the user switched it to. A raw model selector is not an agent name: `task` preflight rejects
`openai-codex/gpt-5.6-luna:xhigh` and `@luna` with `Unknown agent "…"`, so the registered agent is
the launch path. The definitive review then ran to completion on:
`luna-high` → `openai-codex/gpt-5.6-luna` (selector `:xhigh`), reported by the reviewer itself as
above. No third binding was substituted at any point.

Frame checked before coding: the contract declares **contract version 3** and its Review Frame
declares **"As of: contract version 3"** — they match. The profile the contract names is
`delivery-profile.md` **version 1** and was read directly by both reviewers.

## Findings and dispositions

### From the definitive review (sealed binding `luna-high`)

| # | Severity | Finding | Disposition |
|---|---|---|---|
| F8 | **High** | The committed decoder could retain excluded content in `OmpRawEvent::fields`: a native `message_end`/`message` with `role:"toolResult"` kept its text content, and a text block whose `text` was an object or array could carry nested `payload`/`thinking`/signature data through — a hostile or malformed relay line could cross the typed ingress with tool-output or renamed body content, violating R22.2/R23 forbidden-content exclusion (and the decoder's own guarantee). | **Correct now — fixed** in `wire.rs` only. The content path is now shape-aware and role-gated: a known `message` field is carried only as an object (an array or a scalar `message` is dropped, so the message rules cannot be skipped by shape); a message carries `content` only when its `role` is the string `user` or `assistant` (covering every native `OmpMessage` role whose content is conversation text, while `toolResult`, unknown, absent, and non-string roles carry none); that content is a block array or it is dropped; a block contributes only the string it carries in `text` (any other type there is a body wearing the text slot and drops with its block); and the message rules apply only to the `message` field of `message_start`/`message_end`/`turn_end`, so a tool-`args` object containing `role`/`content` keeps its facts. The reviewer re-read the fix, ran its own checks, and confirmed "no remaining release finding". |

The definitive reviewer also **ruled** on the one deliberate retention rather than leaving it implicit:
a top-level string `content` on a record (the `input` prompt convention) is legitimate prompt
evidence — "T01 explicitly folds `input` as `text ?? content ?? message`, and T5 owns its
500-character bound" — so it is kept, and the intent is documented in the module guarantee.

It independently assessed every earlier finding: F1–F7 all "agree with Correct now", F4 "agree with
the narrowed fix: removing `approved` prevents an uncaptured approval verdict; retaining neutral
`toolCallId`/`toolName` is harmless because T5 drops approval records", and it accepted both
preserved contested readings. It noted plainly that F8 was "one new, substantive F8 that the
substitute pass-2 report missed".

### From the substitute loop (passes 1–2, `mimo-pro`)

Pass 1 produced seven findings and a `partial` verdict; all seven were triaged `Correct now`, fixed,
and re-verified on pass 2, which returned `YES` with a clean fresh scan. No finding was skipped,
deferred, or rejected.

| # | Severity | Finding | Disposition |
|---|---|---|---|
| F1 | Medium | An over-bound line closed the connection on first excess, where the source authority (`omp.md` R23, the `spec-delta.md` amendment's "repeat-oversize → close", and the sealed QA plan's TC-41) drops the over-bound line and closes only on *repeated* excess. | **Correct now — fixed.** `read_line` consumes an over-bound line to its newline (keeping the bytes that followed it) so the connection stays framed; `handle_connection` drops the first excess line and closes on the next (`MAX_OVERSIZED_LINES = 1`). The first revision of this fix was itself wrong — it returned on the first buffered newline without checking *where* that newline was, so an over-long line whose newline arrived in the same read (the ordinary case) was accepted and delivered; the throwaway caught it (3 failures), and the classification is now by the newline's position, with the bytes after it compacted in place. The definitive reviewer verified the current behaviour and agreed. |
| F2 | Low | Closed-ingress propagation gap: the accept loop's permit acquisition was not selected against `sender.closed()`, and a connection that only produced decode failures never observed a closed receiver. | **Correct now — fixed.** The permit wait is a `select!` arm against `sender.closed()` (ending the loop and running socket cleanup), and every line boundary checks `sender.is_closed()` before decoding. |
| F3 | Low | The admission-cap refusal logged the generic pre-hello drop category. | **Correct now — fixed.** `gate_record` returns `Gate::{Pass, NotAdmitted, AtCapacity}`, and the capacity refusal logs its own `omp dropped (admission bound)` category. |
| F4 | Low | `TOOL_APPROVAL_FIELDS` retained `approved` — an approval verdict from a payload shape R22.2 declares uncaptured, and the opposite of its own comment. | **Correct now, narrowed — fixed.** `approved` is gone; the neutral `toolCallId`/`toolName` pair is kept rather than emptying the list as the reviewer proposed, because the finding's substance is the *assumed verdict* and the ids are not approval results. The definitive reviewer assessed and agreed with the narrowed fix. |
| F5 | Low (comment honesty) | The content-exclusion guarantee was stated more broadly than it was enforced: `FORBIDDEN_KEYS` matched native spellings exactly, where the relay strips signatures by suffix. | **Correct now — fixed.** `is_forbidden_key` applies the relay's signature-suffix rule alongside the native names, and the guarantee now states what is enforced. F8 later strengthened the same area substantially. |
| F6 | Low | `sanitize`'s shape caps (32 items) truncated allowlisted facts the relay deliberately kept (64) without buying any bound the 64 KiB line does not already impose. | **Correct now — fixed.** `MAX_RAW_ITEMS` is the relay's 64 and `MAX_RAW_DEPTH` its 4, so neither side reshapes a value the other kept. |
| F7 | Low (hot-path waste) | `read_line` zero-filled up to 64 KiB per read through `Vec::resize`. | **Correct now — fixed.** Reads land in a per-connection 8 KiB scratch buffer and are appended, so no read zero-fills the line capacity. |

Nothing was appended to `deferred.md` — the delivery profile's deferral posture requires a concrete
bounded scenario with an assumption and a promotion trigger, and every finding in every round was
fixable inside T03's two files or was a deliberate narrowing of a fix. `deferred.md` is therefore
unchanged by this task and is not staged.

### Contested classifications (preserved, not downgraded)

- **F1.** The substitute reviewer recorded the alternative explicitly: if the gate reads the
  contract's framing bullet ("Oversize … closes/drops only that connection") as delegating remedy
  timing to the implementer, the pass-1 verdict becomes **yes** with the R23 divergence recorded as
  a `decisions.md` amendment. I did not take that route, and T03 could not have: its Boundaries
  clause owns `listener.rs`/`wire.rs` and forbids touching any other file, so no amendment could
  have been written by this task. The contract's own Source authority names `omp.md` R23, PLAN
  resolves spec conflicts for `omp.md`, and the sealed QA plan's TC-41 exercises the repeated-excess
  tier — so F1 was triaged **Correct now** and the behavior fixed. The definitive reviewer examined
  the same evidence and agreed with `Correct now`.
- **F4.** The substitute reviewer proposed `TOOL_APPROVAL_FIELDS = []`; I removed only `approved`.
  The definitive reviewer examined both readings and agreed with the narrowing. Both views remain
  recorded; no observable difference exists today because T5 drops these records whole.
- **`input.content` (ruled, not merely accepted).** A top-level string `content` on a record is
  retained. The definitive reviewer ruled it legitimate prompt evidence under the T01 fold and R22's
  prompt allowance, so it is a *ruled* retention rather than an unresolved tradeoff.
- **Not contested, but stated rather than implied:** name-only filtering applies to objects nested
  inside arbitrary tool `args` (producer parity with the T01 relay). Message-shaped content is
  filtered by shape and role, so the native body shapes are excluded by construction; the residual
  renamed-key class is ruled out by the boundary itself — only documented keys are rendered
  downstream and `OmpRawEvent::fields` never reaches the core.

## Evidence

Throwaway only — no project-wide build, test, lint, or format was run at any point, and no test file
was committed. Both files contain zero `#[cfg(test)]` modules.

**Final-revision evidence (the amended, rebased commit):**

Both harnesses were re-run after the final rebase onto `bda57e2…`; the results below are from that
run (the patch is identical to the pre-rebase revision, per `git range-diff`).

1. **Decoder harness** (`/tmp/t03-leak-check`): compiles the real `wire.rs` alone (serde_json only)
   and prints the decoded `OmpRawEvent::fields` for **29 cases**: `cases=29 hostile_retained=0
   documented_retained=1`. Every hostile shape retains no marker — `toolResult` message content,
   non-object known `message` fields (array and scalar), `role:"system"`, absent role, non-string
   role, non-array message content, non-string `text` in a block, nested `payload`/`thinking` inside
   a text slot, deep text object, text array, `input` content with a hostile object, `payload` beside
   a text block, thinking blocks, `turn_end` `toolResults` — while every legitimate fact survives:
   assistant text, user text, tool-arg `content`, `toolResult` identity, the ruled `input` prompt
   string (the single `documented_retained=1`), block-level text, approval identity without its
   verdict, and the relay-aligned array caps (40 kept, 70 bounded to 64).
2. **End-to-end harness** (`/tmp/t03-final-check`): compiles the real `wire.rs`, `listener.rs`, and
   T02's `path.rs` through `#[path]` with stand-ins for `health`/`logging` (the stand-in `OmpReporter`
   exposes exactly the `set_alive` surface `listener.rs` uses), and drives real Unix sockets:
   **RESULT PASS (102 checks)**, ~75s.

| Area | Demonstrated |
|---|---|
| Four classes | `session_hello`, `snapshot`, native raw, `session_bye` each decode to their typed record with the skeleton's exact fields |
| No alias, no fifth class | `hello`, `checkpoint`, `message_update`, `tool_execution_update`, `tool_result` → `UnknownLineClass` |
| Malformed shapes | garbage JSON, invalid UTF-8, missing `type` → `MalformedJson`/`MissingField`; empty relay id, oversized relay id, oversized cwd, blank identities rejected category-only |
| Checkpoint start facts | an open turn without `turn_started_fact` rejects the whole checkpoint; one open tool without its `started_fact` rejects the whole checkpoint *including its valid siblings*; missing/mistyped usage or prompt rejects it; a closed turn's supplied start is not turned into an open turn |
| Forbidden content | `result`, `payload`, `systemPrompt`, `images`, `toolResults`, `cost`, and signature spellings dropped; the six hostile content shapes of F8 all empty; no `SECRET` marker survives anywhere; depth and array caps at the relay's own numbers |
| Exact line boundary | a line of exactly 64 KiB is accepted with its text intact; one byte over is dropped and the connection keeps framing and delivers the next line |
| Over-bound lines | one over-bound line is dropped while its connection survives; a second closes it; an independent client continues throughout |
| Line-level drops | malformed JSON, invalid UTF-8, an unknown class, and an unadmitted relay id dropped while the connection continues |
| Idle deadline | silent client released at the 30s line deadline (29–45s wall window) with nothing delivered; a client trickling bytes every 5s inside one unfinished line released at the same deadline |
| Per-line reset | three lines delivered across 34s of quiet in 17s gaps |
| Hello gate and admission bound | pre-hello records dropped; 32 distinct ids admitted, a 33rd refused with none evicted |
| Connection bound and isolation | 32 concurrent clients admitted, a 33rd waits with no eviction, a freed slot admits it, every connection has its own `ConnId` |
| Ingress channel | a one-slot channel loses nothing — capacity is awaited, nothing is buffered past the bound |
| Sink and cleanup | dropping the receiver ends the listener task and removes the owned socket; a path replaced by a regular file survives the listener's drop; binding failures are `BindFailed` / `EndpointRefused` / `NoUserScopedPath` with a refused endpoint preserved |

**Earlier rounds' evidence, with its provenance stated exactly:** the substitute loop's runs were
`RESULT PASS (146 checks)` against the revision that existed then, followed by `RESULT PASS (102
checks)` and the 17-case decoder harness after F1's framing correction. The definitive reviewer
independently re-ran the 102-check harness itself ("RESULT PASS, 102 checks, including bounds,
oversize two-strike framing, 30-second deadlines, 32-connection bound, hello gate, backpressure,
sink closure, isolation, and cleanup") and its own decoder checks against the F8 fix. `listener.rs`
is byte-identical across the last two revisions — the F8 fix touched `wire.rs` only — so the
listener evidence from the 146-check run still stands; the decoder claims are re-covered by the
29-case and 102-check runs at the amended revision.

All harnesses ran under `/tmp` and were removed before the amend; the only repository files they
compiled were the two under review plus T02's landed `path.rs`. Neither `wire.rs` nor `listener.rs`
produced a warning or a clippy finding when compiled through the throwaway crate.

## Import, structure, and behavior checks

- **Skeleton match** — every symbol the sealed skeleton declares exists with the declared shape and
  visibility. `wire.rs`: `MAX_LINE_BYTES`, `MAX_RELAY_ID_BYTES`, `MAX_CWD_BYTES` (`pub const
  usize`); `ConnId`; `OmpHello`, `OpenToolFact`, `UsageTotals`, `OmpCheckpoint`, `OmpRawEvent`,
  `OmpRecord`, `ReceivedRecord` with the skeleton's exact fields; `DecodeError` with its five
  variants; `pub fn decode_record(line: &[u8]) -> Result<OmpRecord, DecodeError>`. `listener.rs`:
  `MAX_CONCURRENT_CONNECTIONS: usize = 32`; `LINE_IDLE_TIMEOUT: Duration = 30s`;
  `ListenerError { NoUserScopedPath, EndpointRefused, BindFailed }`; `OmpListener`; `pub fn bind() ->
  Result<Self, ListenerError>`; `pub fn run(self, Sender<ReceivedRecord>, crate::health::OmpReporter)
  -> JoinHandle<()>`; `async fn handle_connection(stream, ConnId, permit, sender)`.
- **Two added symbols, both unavoidable integration seams** — `ConnId::new(u64)` is `pub(crate)`
  (the skeleton fixes `ConnId`'s field as private inside `wire.rs` while the listener, a sibling
  module, must construct one per accepted connection), and `DecodeError::as_str()` with `Display`
  supplies the category-only label the listener logs, exactly as `claude/wire.rs` already does.
  Every other addition is private.
- **Bound ownership (exactly one owner per R23 transport bound)** — 64 KiB line: the listener's
  framing only (its declaration lives in `wire.rs` because the skeleton puts it there, and the
  decoder deliberately does not re-check it); 30s per-line deadline: `LINE_IDLE_TIMEOUT`; 32
  concurrent connections: the permit semaphore; relay id ≤128 bytes and cwd ≤4096: `wire.rs` only.
  The 500-character content bounds, the 16-entry action ring, and the 64-open-tool / 1,024-session
  capacities are owned by T5 and the shared reducer, not implemented here.
- **Failure isolation and diagnostics** — `ListenerError` and `DecodeError` variants carry no field,
  and the only strings logged are fixed identifiers or `DecodeError::as_str()`: never a path, id,
  payload, or OS error text. Accept/read/deadline/oversize/gate failures end or reject only the
  connection that caused them, demonstrated with an independent client continuing across a hostile
  one.
- **No forbidden scope** — no mapping, reducer, `SessionEvent`, lifecycle owner or tombstone,
  attention/display derivation, core staleness, periodic work, or parent linkage. The listener
  reaches the filesystem only through T02's seams.
- **Files touched** — `git status --porcelain` shows only the workspace's pre-existing copied dirt
  (`docs/specs/CLAUDE.md`, `docs/specs/README.md`, `PLAN.md`, untracked
  `docs/specs/dashboard/omp.md`, the two `tasks/spike-*.py` scripts) plus this task's two files. The
  amend carries `wire.rs`, `listener.rs`, and this report; nothing else. No committed test, spec,
  PLAN, profile, contract, T02 file, or other harness file was modified.

## Readings worth recording for downstream owners

1. **A rejected line drops that line; a repeated over-bound line, a stalled line, or a mid-line
   close ends the connection.** R23 is explicit — "a line over 64 KiB is dropped; a connection that
   repeatedly exceeds it is closed" — so the first over-bound line costs exactly one line and the
   next ends that client; malformed JSON, invalid UTF-8, an unknown class, and an unadmitted record
   reject one record and keep reading.
2. **Over-bound framing is classified by the newline's position, not by whether a newline was
   found.** The first revision of that fix accepted any buffered newline as the end of a line, so an
   over-long line whose newline arrived with the following line was delivered instead of dropped;
   the throwaway caught it.
3. **Bytes arriving after a line's newline are preserved for the next line.** The first draft of the
   framing discarded them: a read carrying `hello\nsnapshot\n` — the ordinary case — delivered only
   the hello.
4. **Content is filtered by shape and role at the one field whose schema the wire knows.** The
   native body shapes (`toolResult` content, non-array message content, non-string text in a block)
   are excluded by construction; tool `args` keep their facts because an args object is never
   treated as a message. F8 is the reason this is stated as a rule rather than assumed.
5. **`timestamp` is retained in a raw record's fields and never read** — the relay's display
   metadata; ordering stays local receipt time (R20/R22.1).
6. **The per-connection admission set is bounded at 32 ids and refuses rather than evicts**, so a
   hostile hello flood cannot grow per-connection state and a refusal never strands an
   already-published session.
7. **Approval and agent lifecycle kinds decode as raw records**; T5 drops them (R22.2), so the drop
   is a mapping decision T03 must not make, and no approval verdict is transported.
8. **`run` reports liveness only.** Endpoint-bound reporting belongs to T07; a failed `bind()`
   claims no health field and the T06 reporter keeps deriving `Unavailable`.
9. **`decode_record` does not enforce the 64 KiB line bound** — that bound has exactly one owner,
   so a future caller must frame before decoding.
10. **A checkpoint's closed-turn start fact is discarded, not carried**, and no timestamp is ever
    derived or synthesized.

## Final verdict

**PASS.** The sealed reviewer binding produced the definitive verdict: `partial` at committed HEAD
because of F8, and **YES on the fixed revision** contingent on committing exactly the described
`wire.rs` sanitizer fix with evidence tied to it — which is what the amended commit does. It found
no remaining release finding, verified the fix itself, independently agreed with all seven earlier
findings and both contested readings, and ruled the `input.content` retention legitimate. All three
implementation gate criteria are met, all nine acceptance-evidence items are demonstrated, and the
only residual is the boundary statement above, which is a documented rule rather than a gap.

## Commit

**Commit:** `pending bookkeeper reconciliation`

One T03 commit on `omp-t3` with message `T03: add bounded omp ingress`, **amended once** to carry
the F8 fix and this report revision, and then **rebased** onto the run branch. It stages exactly
three paths: `crates/dashboard/src/omp/wire.rs`, `crates/dashboard/src/omp/listener.rs`, and this
report. `deferred.md` is unchanged by this task and is not staged; nothing else was staged (`git add`
was path-scoped, never `-A`/`-u`), and the workspace's pre-existing copied dirt is left uncommitted.

Because this revision exists to record the definitive review, the report describes that amend
rather than claiming the commit was never amended: the commit history for `omp-t3` holds one T03
commit, and the report field names its commit as pending reconciliation rather than embedding a
self-hash.

**Rebase onto the run branch.** The ref moved twice while this task ran, so it was re-resolved
immediately before each rebase. The first check saw `32c0d44` (T06 only); the first rebase used
`ee63fad5912adeee2ea47c8acd4633fdd6cc27f4` (`T08: add omp header status` on top of
`32c0d44 T06: add isolated omp health lane`); the final rebase — on the instruction that the ref now
also carries T4A — used
`bda57e29d7d88a6adebc6c0a65364ca71850b37c`: `T04A: add atomic checkpoint observation` on top of
`ee63fad` (T08) and `32c0d44` (T06), which is the current tip of `conductor/agentgrid-omp-harness`.
All three tasks were verified present as ancestors before anything was touched (T6's report was
added by `32c0d44`, T8's report and the `omp`/`omp_state` header code by `ee63fad`, T4A's report by
`bda57e2`), and T04A's own commit touches only `session_state/*` and its gate report, so it never
overlapped this task's paths.

Each rebase replayed the single T03 commit with **no conflict and no resolution**: `git range-diff`
reports `1: <pre-rebase> = 1: <rebased>` on both occasions, so the patch is unchanged and only its
parent differs — which is why the definitive verdict carries over to the rebased revision (the
reviewed file content is identical). The two harnesses were re-run after the final rebase, and their
results are in the evidence section. The pre-existing copied dirt was autostashed and restored
untouched each time.

The throwaway harnesses were removed before the amend, and the committed bytes were mirrored
byte-for-byte to the source run-dir gate path
(`tasks/2026-09-21-agentgrid-omp-harness/gates/T03-report.md`). No code or report edit followed the
final commit.
