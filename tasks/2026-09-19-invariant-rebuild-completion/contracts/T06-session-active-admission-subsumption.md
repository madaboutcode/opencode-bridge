# T06 — Does `GET /api/session/active` subsume new-route admission?

**Contract version** — 1

**Context** — goal: determine whether the `GET /api/session/active`
reconnect handshake (Milestone 4a's planned replacement for the reconcile
sweep's staleness/liveness role) can also replace the *same sweep's*
new-route admission role (`opencode/mod.rs:260-264`, `admit_route` for any
native session id the runtime hasn't tracked yet) · who uses it: Milestone
4a's scoping decision — whether "delete the sweep" can mean the whole
function or only its staleness-correction path · scale: one gating fact ·
criticality: reversible investigation, no code changes.

**Delivery profile** — `tasks/2026-09-19-invariant-rebuild-completion/delivery-profile.md`
version 1 · task override: none.

**Boundaries** — owns: a live check of the real `GET /api/session/active`
endpoint against the running opencode2 server — it was already confirmed
live and returning `{"data":{}}` when idle (`PLAN.md`'s "Already checked"
section), but not yet checked for what it contains once sessions exist in
different states. Specifically determine:
1. Does the endpoint's response include every session the dashboard should
   track (any known session, running or not), or only sessions with a
   turn currently in flight?
2. The concrete gap case: a session that starts and finishes entirely
   between two reconnect events (never active at either edge) — would it
   ever appear in this endpoint's response at all?

Read `crates/dashboard/src/opencode/mod.rs`'s `admit_route` and its call
site inside `run_reconcile_sweep` (`260-264`) to know exactly what
population it admits today that the dashboard wouldn't otherwise learn
about. Read `crates/opencode-client/src/opencode.rs` for any existing
client method or type touching this endpoint or session listing more
broadly, for comparison. If a throwaway script is needed to probe the live
server, follow the user's global convention: `uv run` with inline PEP 723
deps, under `tmp/`, deleted after use. must not touch: no code edits in
`crates/`.

**Conventions** — live investigation, not a code change; no build/test/
clippy/fmt gate applies to the investigation itself.

**Skills to read and apply** — none.

**Acceptance — done when** — `evidence/T06-session-active-admission-subsumption.md`
states, with actual observed request/response evidence (not inference from
the design doc's single documented example), whether `GET
/api/session/active`'s response would let a reconnect handshake admit
every native session id the sweep's admission loop currently admits, or
whether a specific, concretely-named class of session would never appear
in that endpoint's response and therefore needs a different discovery
mechanism than the reconnect handshake alone.

**Gate** — artifact-read (bare)

**Dependencies** — none.
