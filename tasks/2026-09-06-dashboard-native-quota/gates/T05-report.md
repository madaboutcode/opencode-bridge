# T05 — gate report

**Conformance:** yes — t05-reviewer (independent, opus, fresh read of the code, own test run) confirmed full conformance against every acceptance line in contracts/T05-scheduler.md: per-account independent state, all six named constants exact, retry ladder formula, stale-after-4-failures timing, proactive expiry re-read every tick (not just startup), Paused/CredentialDead/Unusable/EntitlementMissing each distinct with the right recheck mechanism, ParseError counts toward backoff, staleness independent of Paused, NoDataYet stays a derived condition (five RowState variants, not six), `last_success_at == None` never treated as infinitely old.

**Calibration:** delivery profile version 2 · contract version 1

**Passes:** 1 (reviewed task, no findings required a second pass).
- t05-reviewer read scheduler.rs/scheduler_tests.rs fresh (not the implementer's diff description), re-ran `cargo check`/`cargo clippy --all-targets`/`cargo test --lib scheduler::` itself (17/17), and independently recomputed the stale-after-4-failures arithmetic from the actual constants (5.5/6.5/8.5/12.5 min for k=1..4, matches contract) rather than accepting the implementer's numbers. Confirmed the implementer's own self-caught bug (measuring elapsed-at-attempt-k instead of elapsed-to-next-attempt-after-failure-k, which differ by one retry step) was fixed correctly.

**Residuals:** none.

**Challenges:** none.

**Contested:** none.

**Deferred:** none — one judgment call resolved, not deferred: implementer gave `Unusable` accounts the same discover()-only recheck as `Paused`/`CredentialDead` (resume to Active when discover() reports a usable credential), beyond the contract's literal "never calls fetch()" line. Reviewer traced this to design §6's explicit text ("this re-discovery loop is scoped to accounts already known and Paused/Unusable") and judged it a direct implementation of stated intent, not scope creep. Accepted as-is.

**Rejected:** none.
