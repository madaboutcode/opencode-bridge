# T11 — gate report

**Conformance:** yes — the reviewer's explicit pass-2 verdict is CONFORMANT against all nine acceptance criteria; criterion 7 remains for the conductor's workspace-wide validation, while this task proved its changed surface with 7 reconnect/resync tests and 133 OpenCode-module tests.
**Calibration:** delivery profile version 1 · contract / Review Frame version 3
**Passes:** 2
- Pass 1: found an above-line sweep/resync ordering race and incorrect ownership documentation for retained detail fencing. The implementation now advances an independent response generation so a pre-resync sweep cannot overwrite newer state without consuming `operation_seq`, adds the falsifying regression test, and names sweep fencing and SSE-detail fencing owners separately. The implementer's audit also made incomplete list/message resyncs retry before SSE subscription and added a control-flow test.
- Pass 2: verified all three fixes and the fresh scan found only the below-line persistent selective-fetch failure scenario recorded under Deferred.
**Residuals:** none above the line.

**Challenges:** credible Review Frame challenge — its reconnect serialization model covered REST versus the replacement SSE subscription but did not account for the still-active periodic sweep as a concurrent mutating REST writer. A sweep baseline captured before resync could previously remain valid and overwrite the resync afterward. The implementation now closes that gap with an independent response generation and a regression test, but the frame omission is preserved here for conductor disposition.
**Contested:** none. The reviewer and implementer agree that the persistent selective-fetch failure is below the T11 line while the state-mutating sweep remains active and must be promoted before T14 if observed.

**Deferred:**
- **Scenario:** One session's message-history endpoint fails persistently while session listing and SSE remain healthy. **Consequence:** reconnect resync retries as a whole and withholds SSE for every session; the still-active periodic sweep preserves state truth at T11, but deleting that sweep would turn this into a lost-attention risk. **Assumption:** opencode2's documented session message endpoint recovers; persistent selective failure has not been observed. **Promotion trigger:** any repeated selective message-fetch failure or under-reporting divergence before T14 must reopen the whole-resync retry policy before the state-mutating sweep is deleted. **Source task:** T11.
