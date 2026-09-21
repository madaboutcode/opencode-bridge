# T13d — gate report

**Conformance:** yes — the reviewer's explicit verdict against the contract's acceptance
criteria 1–6 is **PASS**. Pass 1 confirmed acceptance 1–4 on source and tests (typed mapping,
unattested classification matrix, directional classes, coverage/basis, zero-write/stderr-only/
superseded-first) and explicitly refused to confirm acceptance 5 from its own run, which produced
no opencode divergence lines; it then verified acceptance 5 directly against the raw stderr of the
implementer's capture and stated "Acceptance-5 CONFIRMED; overall conformance PASS", with a fresh
scan finding no new above-depth issue.
**Calibration:** delivery profile version 1 · contract / Review Frame version 1
**Passes:** 1 — the reviewer found **no above-the-line defect**. The only open item was
acceptance-5 evidence, closed by handing it the raw live capture; no source change was required
between pass 1 and confirmation, so no second pass was run.
**Residuals:** none

**Challenges:** none — the reviewer stated explicitly: "No profile/Review Frame challenge."
**Contested:** none

## What changed

- `crates/dashboard/src/opencode/mod.rs` — `checker_probe_turn` now consumes the one typed
  reading, `opencode_client::latest_turn_evidence`, exactly as the ingest path does:
  `FinishedAssistant → Finished`, `UnfinishedAssistant → Running`,
  `NonAssistantMessage → Unavailable("latest-message probe: newest message is not an assistant message")`,
  `Absent → Unavailable("latest-message probe: empty history")`. The doc comment that recorded the
  pre-T19 boolean collapse as deliberate is replaced with the attestation rule. Nothing else in
  the module changed: `classify_divergence` (superseded-first, `Unavailable → Incomparable`),
  coverage accounting, `basis()` rendering, and every read-only property are untouched.
- `crates/dashboard/src/opencode/mod_tests.rs` — added `unfinished_messages()`/`user_only_messages()`
  fixtures; three existing checker tests now probe attested wire shapes instead of empty history
  (the old fixtures used the deleted collapse); `divergence_classification_keeps_all_five_classes_distinct`
  gains the directional cases; new `divergence_classification_unattested_evidence_never_attests`
  (maintained × superseded → INCOMPARABLE/SUPERSEDED); new
  `divergence_checker_probes_each_typed_reading_through_the_log` (all four readings asserted through
  the classification the checker actually logs, plus the attested/unattested coverage split).

## Acceptance evidence

1. **Four typed readings** — `divergence_checker_probes_each_typed_reading_through_the_log` asserts
   the logged lines, not source text:
   `native_session_id=finished class=UNRESOLVED maintained=unknown rest=finished basis=latest-message probe succeeded`;
   `native_session_id=open class=UNRESOLVED maintained=unknown rest=running basis=latest-message probe succeeded`;
   `native_session_id=non-assistant class=INCOMPARABLE ... rest=unavailable basis=latest-message probe: newest message is not an assistant message`;
   `native_session_id=absent class=INCOMPARABLE ... rest=unavailable basis=latest-message probe: empty history`.
2. **Classification table for unattested evidence** —
   `divergence_classification_unattested_evidence_never_attests` covers
   `maintained ∈ {Absent, Finished, Running, Unknown} × superseded ∈ {false, true}` with no path to
   `UNDER-REPORT`, `OVER-REPORT`, `AGREE` or `UNRESOLVED`.
3. **Directional classes still block/flag** — attested-open vs maintained Finished/Absent →
   `UNDER-REPORT`; attested-finished vs maintained Running → `OVER-REPORT` (unit + the
   `divergence_checker_is_read_only_and_counts_both_directions` end-to-end pass).
4. **Coverage and basis** — the four-reading test asserts `unresolved=2`, `incomparable=2`,
   `successful_comparisons=0` with per-sample `basis` provenance; the live capture below shows
   `successful_comparisons=1788` beside `incomparable=32`.
5. **Live corroboration** (read-only, authorized) — `DASHBOARD_DISABLE_QUOTA=all target/debug/agentgrid --json > /tmp/t13d-live.ndjson 2> /tmp/t13d-live.err`,
   4 divergence passes over 500 enumerated sessions. Raw stderr, verbatim:

```
[dashboard] opencode divergence summary: successful_comparisons=492 incomparable=8 superseded=0 unresolved=0 under_report=0 over_report=0 unresolved_active=0 unresolved_persisting=0 unresolved_persisting_ids=[]
[dashboard] opencode divergence summary: successful_comparisons=914 incomparable=16 superseded=70 unresolved=0 under_report=0 over_report=0 unresolved_active=0 unresolved_persisting=0 unresolved_persisting_ids=[]
[dashboard] opencode divergence summary: successful_comparisons=1406 incomparable=24 superseded=70 unresolved=0 under_report=0 over_report=0 unresolved_active=0 unresolved_persisting=0 unresolved_persisting_ids=[]
[dashboard] opencode divergence summary: successful_comparisons=1788 incomparable=32 superseded=180 unresolved=0 under_report=0 over_report=0 unresolved_active=0 unresolved_persisting=0 unresolved_persisting_ids=[]
[dashboard] opencode divergence: native_session_id=ses_f45ae0a9fffe6lt64GbF3wkX2I class=INCOMPARABLE maintained=unknown rest=unavailable basis=latest-message probe: empty history
[dashboard] opencode divergence: native_session_id=ses_f4c63275dffeclecphBQuQwFgV class=INCOMPARABLE maintained=unknown rest=unavailable basis=latest-message probe: newest message is not an assistant message
[dashboard] opencode divergence: native_session_id=ses_f4f7356c1ffecxsXaeX13sdaLd class=INCOMPARABLE maintained=unknown rest=unavailable basis=latest-message probe: newest message is not an assistant message
[dashboard] opencode divergence: native_session_id=ses_f570a9f9bffecQnzAUyMftiVNU class=INCOMPARABLE maintained=unknown rest=unavailable basis=latest-message probe: newest message is not an assistant message
[dashboard] opencode divergence: native_session_id=ses_f5f702259ffeRyO2QxD7IOnVOz class=INCOMPARABLE maintained=unknown rest=unavailable basis=latest-message probe: newest message is not an assistant message
[dashboard] opencode divergence: native_session_id=ses_f5f7d7d0fffeh6Df5BH1CWLPDL class=INCOMPARABLE maintained=unknown rest=unavailable basis=latest-message probe: newest message is not an assistant message
[dashboard] opencode divergence: native_session_id=ses_f5f7d7d10ffeYmMuqISBKilJNn class=INCOMPARABLE maintained=unknown rest=unavailable basis=latest-message probe: newest message is not an assistant message
[dashboard] opencode divergence: native_session_id=ses_f7e5bcb98ffeKPMQk2E9z8cVU8 class=INCOMPARABLE maintained=unknown rest=unavailable basis=latest-message probe: empty history
```

The eight session ids named in the contract's "Why" section all appear as `INCOMPARABLE` with an
unattested `basis` (2 × empty history, 6 × non-assistant newest message), `unresolved_persisting=0`,
`under_report=0` across 1788 attested comparisons. The same split was re-read independently from
the server (`GET /api/session/{id}/message?limit=1` for each id, read-only): two empty histories and
six newest non-assistant messages, **none** an unfinished assistant message.
Zero-write is visible in the same capture: stderr only, and stdout carried exactly six `snapshot`
records plus one `shutdown` record, no divergence content.

6. **`make build && make test && make clippy && make fmt`** — all clean. `cargo test --all`:
   dashboard lib 831 passed / 0 failed, plus every workspace integration suite green;
   `cargo clippy --all-targets -- -D warnings` clean; `cargo fmt --check` clean.
