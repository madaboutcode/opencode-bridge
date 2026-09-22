# T01 — gate report

**Conformance:** yes — the reviewer's explicit verdict was **YES**: the contract's acceptance criteria are satisfied, within (a) the scoped throwaway capture and (b) source review.
**Calibration:** delivery profile version 1 · contract version 2 · Review Frame version 2 ("As of: contract version 2")
**Passes:** 2
**Residuals:** none
**Challenges:** none
**Contested:** none

## Reviewer identity and binding

| | |
|---|---|
| Reviewer agent | `T1Implementer.T01Reviewer` (transcript `history://T1Implementer.T01Reviewer`) |
| Reviewer binding | `luna` — OpenAI GPT-5.6 Luna, high depth (PLAN §10 names this binding `luna-high`) |
| Implementer | `T1Implementer` — `deepseek-flash` (distinct instance; never the reviewer) |
| Spawn timing | Spawned before implementation; first reply was exactly `READY FOR REVIEW` and carried no finding |
| Lens | `code-quality`, read and applied by the reviewer |
| Binding sources given at spawn | contract file path and delivery-profile path only — no re-inlined text, no suspected defects, no checklist |
| Workspace | `/Users/ajeesh/Library/Application Support/workspace-manager/79671c27-omp-t1`, branch `omp-t1` (source checkout never edited) |

Frame checked before coding: the contract declares **contract version 2** and its Review Frame declares **"As of: contract version 2"** — they match. The profile referenced by the contract is `delivery-profile.md` **version 1** and was read directly. The reviewer was told the frame governs disposition and budget only and may not suppress discovery; it raised no profile or Frame challenge.

## Evidence

Throwaway only — no project-wide build, test, lint, or format was run, and no committed test was added (T09 owns committed tests).

`/tmp/t01-capture.ts` (Bun, since removed) binds real unix sockets, imports the real module, and drives it through a fake `ExtensionAPI` whose registered handlers are fired directly. It reports **PASS** with 19 main-stream lines across 2 connections. After `omp-t1` was rebased onto `conductor/agentgrid-omp-harness` (T00 landed), the same capture was re-run unchanged and reported **PASS** again — same line and connection counts. What it demonstrates, with the assertion names it used:

| Area | Demonstrated |
|---|---|
| Path precedence (R19) | no env at all → monitoring off, no error, no subscriptions, zero connections; `HOME` only → `$HOME/.local/state/dashboard/omp.sock`; `XDG_RUNTIME_DIR` + `HOME` → `$XDG_RUNTIME_DIR/dashboard-omp.sock` wins; `AGENTGRID_OMP_SOCKET` → used even though it is a `/tmp` path |
| Initial sequencing | first line `session_hello`, second line `snapshot`, exactly one checkpoint before any raw line |
| Fold-before-forward | wired kinds arrive in observation order under their native names and nothing else appears |
| Allowlist / dropped at source | `message_update` and `tool_execution_update` are never subscribed; no alias line class (`tool_start`, `tool_end`, `user_input`, `approval_requested`) is ever emitted |
| Stripping | `before_provider_request` forwards `model` only (no request body, no system prompt); `tool_execution_end` loses `result`; message content keeps text blocks only; `textSignature`/`signature` are stripped; `toolResult`-role message content is dropped entirely; `usage.cost` is stripped while native usage fields survive; `turn_end` loses `toolResults`; a 200-level nesting bomb and a cyclic `args` object stay far under the transport bound instead of recursing |
| No derived state | no line carries `parent_session`, `attention`, or a rendered display field; no periodic or per-change checkpoint (exactly one `snapshot` before reconnect) |
| Outage folding | after the server drops the connection, 2 events are neither queued nor written; the fold continues |
| Reconnect | the reconnect lands in the 10 s retry window (measured from session start); line 1 is `hello`, line 2 is exactly one `snapshot`; the checkpoint carries the outage turn (`turn_open`, numeric `turn_started_fact`), the outage tool fact with its start fact, the outage action in `recent_actions`, the folded prompt/final text/usage/model/title; no missed raw line is replayed; raw forwarding resumes on the new connection |
| Independence | two invocations on the same socket produce two `hello`→one `snapshot` streams with distinct relay ids |
| Shutdown | `session_shutdown` writes one `session_bye` carrying the relay id, and nothing follows |

Inspection ties this to R19 (resolution and wire shape), R22 (checkpoint fields and raw mapping), R22.2 (dropped kinds and bodies), R23 (bounds, isolation), and R24/R24.1 (loss without replay, honest silence).

## Findings and dispositions

All five findings were raised in pass 1, classified **Correct now** against the delivery profile's release bar, fixed, and confirmed landed by the pass-2 scan. None was skipped, deferred, or contested.

| # | Sev | Finding | Disposition |
|---|---|---|---|
| F1 | high | `boundValue` stripped the literal `signature` key but a text block carrying `textSignature` survived, disclosing a signature — a non-deferrable (excluded content) against R19/R22.2 | **Correct now** — replaced the literal set with `isStrippedField()`, which rejects any key ending in `signature`/`Signature`, used at both the field copy and the top level of `stripRawEvent` |
| F2 | high | `boundValue` guarded array depth but not object depth, so nested or cyclic objects recursed without a ceiling before serialization — defeating the body/transport isolation the contract requires | **Correct now** — object branch now returns `{}` at `MAX_RAW_DEPTH`, so nesting and cycles terminate |
| F3 | medium | `before_agent_start` refreshed the folded last prompt only when it was empty, so a later turn observed only through that event left a stale prompt in the reconnect checkpoint | **Correct now** — a non-empty string prompt now always refreshes `last_user_prompt` |
| F4 | medium | the content filter ignored message `role`, so a `toolResult` message forwarded its tool output text — there must be no `tool_result` body stream (R22/R22.2) | **Correct now** — the content-bearing object's `role` is read; a `toolResult` message's `content` is dropped while the line still forwards as an activity signal |
| F5 | low | `catch` blocks swallowed failures without citing the requirement that sanctions the swallow (`code-quality`) | **Correct now** — transport failures cite R23, the title fallback cites R19 ("never guessed"), the args-serialization fallback cites R22 |

## Import, structure, and behavior checks

- **Import boundary** — one statement, `import type { ExtensionAPI } from "@oh-my-pi/pi-coding-agent"`; erased at runtime, so the module needs no installed packages and no other extension, Rust, spec, or test file is touched. No `node:*` import.
- **Structure** — the file exposes exactly one fold (`foldEvent`), one fold-before-forward path (`accept`), and one checkpoint builder (`checkpoint`); the legacy `snapshot()` serializer, `deriveAttention`, `renderAction`, display `action_label`, `HEARTBEAT_MS`, the heartbeat timer, `pending_approval`, `parent_session`, `files_touched`, `current_tool`, and the `/tmp` socket default are gone. Every skeleton symbol is present with its declared shape (`ompSocketPath`, `truncate`, `extractText`, `stripRawEvent`, `OpenToolFact`, `SessionState`, `freshState`, `checkpoint`, `foldEvent`, `RelaySocket.connect/write/end/connected`, the default export); `RECONNECT_MS`/`MAX_RECENT_ACTIONS`/`MAX_TEXT_CAPTURE` keep their values. Additions beyond the skeleton (`boundValue`, `isStrippedField`, `actionOrArgsFact`, `pushRecentAction`, `factTime`) are private helpers, not protocol surface.
- **Skeleton step 1** — one invocation-local fold plus one relay id: the id is `crypto.randomUUID()` (36 bytes, ≤128), generated once per invocation; two invocations produce two independent streams.
- **Skeleton steps 2–5** — connect writes `hello` then one fresh `snapshot` synchronously (`announce`); every subscribed event folds first, strips second, forwards third (`accept`); disconnection keeps folding and retries at a 10 s interval with no queue; `session_shutdown` attempts one `session_bye`, clears the retry timer, and closes.
- **Wire shape** — native names and native field names are preserved on raw lines; the checkpoint is `type: "snapshot"` with `turn_open`, `turn_started_fact`, `open_tools[].{tool_call_id,name,action_or_args_fact,started_fact}`, `recent_actions`, `usage_totals`, `last_prompt`, `final_text`, `model`, `title`; `turn_open: true` always carries a numeric start fact (both are set together in one `turn_start` arm), so the decoder's whole-record rejection path cannot be triggered by this producer; no parent, attention, liveness, files, cost, body, thinking, signature, image, or display field is serialized anywhere.
- **Failure behavior** — a connect or write error clears connection state and returns `false`; nothing is buffered, so nothing can be replayed; a missing optional title/model/text is `null` or `""`, never guessed; `null` is never turned into an inferred value.
- **Scope** — `dev/omp-extension/PROTOCOL.md`, Rust, specs, QA plan, and tests are untouched; the only changed file in the commit is the owned relay.

### Two readings worth recording for downstream owners

1. The contract's Fold clause says the checkpoint carries "relay id/cwd/created-at identity", so the checkpoint serializes `cwd` and `created_at` in addition to the neutral facts. T03's decoded `OmpCheckpoint` enumerates only the neutral fields and explicitly permits unknown extra fields to be ignored, so these two extras are tolerated by the decoder rather than needed by it. This is the contract's requirement, not an invented protocol addition.
2. `turn_end` clears the observed open-tool map. This is the turn boundary (no tool executes after its turn ends) and keeps the fold from reporting a phantom open tool forever; it is not a capacity rule — the relay has no 64-tool cap or eviction, which stays T04A/shared `SessionMachine`'s.

## Final verdict

**PASS.** Pass 1 found five defects (all Correct now) and a `partial/no` conformance verdict; all five were fixed and the pass-2 scan of the changed areas, with a re-run of the capture, confirmed the fixes landed with no remaining contract-level defect and returned an explicit conformance verdict of **YES**. No residual above the line, no deferred or rejected finding, no profile or Frame challenge, no contested classification.

## Commit

**Commit:** `pending bookkeeper reconciliation`

The single T01 commit on branch `omp-t1`, rebased onto `conductor/agentgrid-omp-harness`. A commit cannot contain its own hash, so this field deliberately records no pre-amend hash and promises nothing: the bookkeeper records the landed hash at reconciliation, and this report is not edited after the commit is created. No other path was staged — the workspace's pre-existing `docs/specs/`, `PLAN.md`, `omp.md`, and spike-script dirt was left untouched and uncommitted.
