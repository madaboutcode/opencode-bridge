# T08 — Does `list_sessions()` include already-finished sessions?

**Contract version** — 1

**Context** — goal: determine whether `GET /session` (`list_sessions()`)
includes a session whose turn has already finished, or only sessions with
some active/pending state — the fact that decides whether Ajeesh's
proposed Milestone 4a design (on SSE reconnect: full REST resync via the
same call cold start uses, replacing state wholesale, "treat it exactly
like the first time") actually closes T06's admission gap (a session that
starts and finishes entirely during a disconnect window) · who uses it:
drafts M4a's real contract · scale: one factual API-shape check ·
criticality: reversible investigation, no code changes.

**Delivery profile** — `tasks/2026-09-19-invariant-rebuild-completion/delivery-profile.md`
version 1 · task override: none.

**Boundaries** — owns: a live check against the real opencode2 server
(same pairing approach T06 used — `opencode2 pair`, basic-auth creds).
Create a session, send a trivial prompt, wait for the turn to finish, then
call `GET /session` (`list_sessions()`) and confirm directly:
1. Does the finished session still appear in the list at all?
2. If it appears, what field distinguishes "finished" from "running" or
   "never run" (a `status`/`type` field, timestamps, something else)?
3. Is there any delay between the turn finishing and the session
   reflecting that in `list_sessions()`, or is it immediate?

Read `crates/opencode-client/src/opencode.rs`'s `list_sessions()` and
`SessionInfo` type for whatever fields already exist and are currently
read vs. ignored. must not touch: no code edits in `crates/`. If a
throwaway probe script is needed, follow the user's global convention:
`uv run` with inline PEP 723 deps, under `tmp/`, deleted after use.

**Conventions** — live investigation, not a code change; no build/test/
clippy/fmt gate applies.

**Skills to read and apply** — none.

**Acceptance — done when** — `evidence/T08-list-sessions-completed-shape.md`
states, with actual observed request/response evidence, whether `GET
/session` includes a session after its turn has finished, what
distinguishes its status, and whether a full resync via this call (not
`/api/session/active`) would correctly admit and state a session whose
entire turn completed during a disconnect window.

**Gate** — artifact-read (bare)

**Dependencies** — none.
