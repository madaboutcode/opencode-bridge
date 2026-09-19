# T03 — Live $PPID test

**Contract version** — 1

**Context** — goal: determine whether Claude Code's hook `$PPID` identifies
the Claude process itself, or a shell/tmux intermediary that outlives it ·
who uses it: gates Milestone 5 (Claude PID liveness, `kill(pid, 0)`) in
full — per the advisor's scoping concern, a negative finding is a fork point
(redesign-or-descope), not a soft spot to patch around · scale: one factual
finding, high leverage · criticality: must be a live test against a real
running Claude Code process — inspection alone was already tried
(`tasks/2026-09-14-invariant-rebuild/design-model.md` F8) and is not
sufficient to close this.

**Delivery profile** — `tasks/2026-09-19-invariant-rebuild-completion/delivery-profile.md`
version 1 · task override: none.

**Boundaries** — owns: a live, reversible experiment — invoke Claude Code's
hook path (or a minimal faithful reproduction of how it's invoked today) and
observe `$PPID` against the real process tree at hook-fire time; produces
`evidence/T03-ppid-live-test.md`. If a throwaway script is needed, follow the
user's global convention: `uv run` with inline PEP 723 deps, written under
`tmp/`, deleted after use. must not touch: no changes to `crates/`.

**Conventions** — this is a live experiment, not a code change; no
build/test/clippy/fmt gate applies to the experiment itself.

**Skills to read and apply** — none.

**Acceptance — done when** — `evidence/T03-ppid-live-test.md` states, with
actual observed PID/process-tree output (not inference from documentation or
prior fact-checks), whether `$PPID` in the hook payload resolves to the
Claude Code process itself or an intermediary (name what — `sh`, `tmux`,
etc.) — and if an intermediary, whether it reliably terminates when Claude
Code does (test by killing Claude Code and checking whether the intermediary
PID also dies).

**Gate** — artifact-read (bare)

**Dependencies** — none.
