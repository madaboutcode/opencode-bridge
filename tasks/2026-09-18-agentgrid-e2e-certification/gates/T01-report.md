# T01 gate report — escalation

## Conformance

**Partial — implementation and runtime evidence are present, but the refine-loop gate did not complete.**

The checked-in candidate is limited to the T01 owns-list and the current
production binary reproduces the intended semantic red result. The runner's
own exit status is `1` (`semantic assertion`), while `make` propagates the
failed recipe as its normal nonzero status. The evidence records both detail
responses, the fresh detail title in the fixed-size PTY, the historical title
and `2 live` observed on the broken binary, the request ledger, and cleanup.

## Verification performed

- `python3 dev/e2e/historical_session.py --help` — passed.
- `make help` — `e2e-historical` is discoverable.
- `python3 -m py_compile dev/e2e/historical_session.py` — passed.
- `make e2e-historical` — repeated three times after stabilization; each run
  reached the SSE/list/detail barriers, failed the independent historical
  visibility/count assertion, and cleaned up its tmux session, fixture server,
  temporary state, and port.
- No production Rust files were changed.

## Refine-loop status

- **Passes used:** 0 formal review passes.
- The requested nested `functions.subagent` implementer invocation was rejected
  by the runtime (`Subagent depth limit reached (1)`). A direct `opencode run`
  fallback could not start the named `muse` agent: the installed CLI rejected
  the repository config's `subagent_depth`/`permissions` keys, and an isolated
  retry had no usable named agent/provider. Consequently no independent
  `muse` implementation pass or `luna-high` review pass exists to report.

## Escalation

Do not commit T01 from this runner. The implementation needs the requested
independent refine-loop review before the fixed commit protocol can be
completed. The parent runner should either enable nested agents and rerun the
two-pass loop or explicitly adjudicate this execution-environment block.

There is also a scoped protocol note for that review: the current production
adapter only issues REST detail requests when an accepted SSE lifecycle frame
triggers them. The literal fixture therefore emits two lifecycle frames after
startup REST dependencies, while the frames are not used as the oracle's
activity truth. The reviewer must decide whether this is an acceptable
observable barrier for the contract's required REST detail path or whether the
profile's “SSE only for startup connectivity” wording requires a recut. No
production workaround was added.

## Deferred / skipped

- `deferred.md` was reconciled and has no new bounded deferral entry.
- Broader OpenCode compatibility, CI infrastructure, additional scenarios, and
  the production freshness fix remain deferred exactly as specified by the
  delivery profile.

## Artifacts

- Runner: `dev/e2e/historical_session.py`
- Make entry point: `Makefile` (`e2e-historical`)
- Pre-fix evidence: `tasks/2026-09-18-agentgrid-e2e-certification/evidence/T01-pre-fix-red.md`
- Commit: **none (escalated; commit protocol not reached)**
