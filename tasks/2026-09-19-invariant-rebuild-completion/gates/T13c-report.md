# T13c — gate report

**Conformance:** yes — the reviewer’s final pass-2 verdict is conformant against all nine acceptance criteria. The unavailable observation is explicit in the model, TUI, and JSON; known-running observations remain Running; ordering reuses the existing fences; and the selective-failure lifecycle remains unchanged.

**Calibration:** delivery profile version 1, including the approved unavailable per-session observation amendment; contract version 2; Review Frame version 1 (advisor v1). The v2 boundary re-cut adds producer outcome plumbing without changing the Review Frame.

**Passes:**
- **Pass 1:** found and fixed four findings. Withheld the fabricated Unknown duration; cleared the marker on current lifecycle/tool evidence while retaining it for metadata and permission-only events; amended the governing JSON requirements R22/R28/R29 and bumped `SCHEMA_VERSION` from 1 to 2 with all test pins updated; added the permission negative test.
- **Pass 2:** verified those fixes and performed a fresh scan. One residual was found: a ghost `ToolProgressed` could clear the marker. Guarded clearing on membership in the existing open-tool set and added the regression assertion. The reviewer then returned a conformant verdict.

**Residuals:** none above the line. The reviewer noted one P3 cosmetic issue below the profile line: Unknown cards can retain bold freshness styling because their internal `age_secs` basis is zero while the displayed duration is withheld; this is deferred, not a state-truth defect.

**Challenges:** none. The reviewer raised no challenge to delivery profile v1 or Review Frame v1. The pre-coding producer-boundary concern was resolved by the contract v2 re-cut before implementation.

**Contested:** none.

**Deferred:** Unknown-card emphasis — scenario: an unavailable-observation card has an internal zero age while its displayed age is withheld, so the Unknown state block may remain bold; consequence: the card is truthful and distinct but less visually restrained; assumption: the `unknown` word/glyph/detail line remains unambiguous; promotion trigger: visual review shows bold treatment makes Unknown resemble a confirmed active state; source task: T13c. Appended to `deferred.md`.

**Skipped:** none.

## Verification

- Focused marker tests: `cargo test -p dashboard --lib unavailable_observation` — 4 passed.
- Focused ghost-progress regression: `cargo test -p dashboard --lib tool_progressed_never_mutates_state_known_or_unknown_id` — 1 passed.
- Criterion 9 exact gate: `make build && make test && make clippy && make fmt` — clean, exit status 0. Workspace build, all workspace tests (790 dashboard unit tests plus integration targets), clippy with `-D warnings`, and format check all completed successfully.
- The final reviewer pass-2 scan confirmed criteria 1–9, including both falsification directions, JSON `unknown` plus `counts.unknown`, existing fence ordering, T13b isolation, and unchanged `is_running`/global health behavior.

**Known limitation:** while Unknown is displayed, the true current turn is genuinely unknown; a session that starts running during a persistent endpoint failure remains visibly Unknown until newer harness evidence establishes its state. This is the approved cost of not guessing.
