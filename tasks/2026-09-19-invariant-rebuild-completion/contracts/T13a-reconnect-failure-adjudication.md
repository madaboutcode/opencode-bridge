# T13a — Pre-demotion adjudication: can one bad session suppress all liveness?

**Contract version** — 1 (sealed)

**Gate** — bare (investigation, no code change). Verdict line goes in
`gates/bare.md`; the artifact is `evidence/T13a-reconnect-failure-adjudication.md`.

**Why this task exists** — the advisor's T11-escalation disposition
(`decisions.md`, 2026-09-19; `escalation-T11.md`) closed the deferred
"persistent per-session fetch failure" item as *defer with trigger*, but moved
the trigger to **before T13 begins**, on this reasoning: T13 demotes the sweep,
and the sweep is currently the only mutating fallback preserving state truth
while reconnect resync is withheld. T11's resync retries **as a whole** when any
one session's message-history fetch fails, and withholds the SSE resubscription
for **every** session while it retries. T13 must therefore not start until
either (a) persistent per-session failure is shown to lie outside the supported
server contract, with that assumption and a rollback trigger recorded, or
(b) reconnect failure handling changes so one bad session cannot indefinitely
suppress every session's live attention signals.

**Context** — goal: produce the evidence that decides (a) versus (b), so the
demotion of the sweep is not taken on an unexamined assumption · who uses it:
the conductor's next decomposition decision (T13's shape, or a fix task before
it) · scale: documentation and code, no runtime mutation · criticality: it
gates the removal of the last mutating safety net in the milestone.

**Boundaries** — owns: reading and reasoning only.

Answer these, each with cited evidence:

1. **Server contract.** Does the documented opencode2 contract (repo `SPEC.md`,
   `docs/`, the `opencode-client` crate's own docs/comments, anything the repo
   records about the real server's behaviour) permit a *per-session*
   message-history endpoint to fail persistently — 5xx, error payload, or
   timeout — while session listing and the SSE stream stay healthy? Quote the
   governing text. If nothing governs it, say so explicitly: the absence of a
   documented guarantee is itself the answer, and must be stated as such rather
   than inferred into a permission.
2. **Actual behaviour.** What does T11's landed reconnect resync do on such a
   failure? Name the call site and the retry/withhold logic with file:line
   (start from the resync entry point T11 added in
   `crates/dashboard/src/opencode/mod.rs` and the resync function in
   `mapper.rs`). Confirm or refute, with code, the claim that the whole resync
   retries and the SSE resubscription is withheld for all sessions; state whether
   any bound, backoff, per-session skip, or timeout exists today.
3. **Blast radius.** While one session's fetch fails persistently, what does a
   user actually see for that session and for every other tracked session?
   Distinguish "stale but truthful snapshot" from "no live attention signal",
   and say which sessions are affected.
4. **Smallest correct change, if (b) is required.** If persistent failure is
   inside the documented contract (or undocumented, hence not excluded), name
   the smallest change to reconnect failure handling that keeps one session's
   fetch failure from suppressing every session's liveness, and the test that
   would falsify it. Do not implement it — name it.
5. **If (a) applies.** State the assumption and a rollback/promotion trigger in
   the same shape `deferred.md` uses (scenario · consequence · assumption ·
   promotion trigger), for the conductor to record.

**must not touch** — no code change, no test change, no spec change. Do not run
mutating commands against the live opencode2 server: the conductor's standing
constraint is that the only real environment is the maintainer's own setup and
running processes against it is restricted to him. Read-only inspection of
files, and offline reasoning, only.

**Conventions** — repo `CLAUDE.md`: core never sees raw harness wire format;
spec R-numbers are stable identifiers, cite them, never renumber.

**Skills to read and apply** — none mandatory (investigation); `code-quality`
only if you find yourself drawing a conclusion from an implementation detail
rather than from evidence.

**Acceptance — done when** — `evidence/T13a-reconnect-failure-adjudication.md`
exists and contains:
1. A quoted, cited answer to question 1, including an explicit statement when
   the answer is "undocumented".
2. File:line-cited answers to questions 2 and 3, distinguishing what is claimed
   from what the code shows.
3. A one-line verdict of exactly one of the forms: **in contract** (persistent
   per-session failure is permitted by documentation → fix required before T13),
   **outside contract** (documentation excludes it → record the assumption and
   trigger), or **undetermined by documentation** (→ treat as needing the fix or
   an explicitly accepted risk, never as implicit permission).
4. The smallest next step the conductor should take, named.
5. No file in the working tree changed except this task's own evidence file.

**Dependencies** — none. Read-only, so it runs in parallel with T12 (T12's write
surface is `crates/dashboard/src/opencode/{mod,mapper}.rs` and the permission
reconcile seam; this task writes only its evidence file). Sequenced before T13 by
the advisor's ruling.
