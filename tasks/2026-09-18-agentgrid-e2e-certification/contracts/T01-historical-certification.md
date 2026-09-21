# T01 — Add the failing historical-session certification gate

**Contract version** — 1

**Context** — goal: preserve a real production-binary regression for historical
OpenCode sessions appearing live after REST metadata observation · who uses it:
maintainers running the manual release gate · scale: one isolated two-session
fixture · criticality: release-blocking correctness evidence, intentionally red
until a later production fix

**Delivery profile** — `tasks/2026-09-18-agentgrid-e2e-certification/delivery-profile.md`
version 2 · task override: none

**Boundaries** — owns: `dev/e2e/historical_session.py`, the new
`e2e-historical` target and related `.PHONY` entry in `Makefile`, and
`tasks/2026-09-18-agentgrid-e2e-certification/evidence/T01-pre-fix-red.md` ·
must not touch: production Rust, existing Make targets, user state, or any
other task/run files except the named evidence file

**Conventions** — follow `CLAUDE.md`: production build is
`cargo build -p dashboard --bin agentgrid`; live smoke tests are manual; no
unjustified dependencies; all subprocess diagnostics go to stderr or evidence,
not protocol stdout. Use Python 3 standard library only. The shipped binary
pairs through `OPENCODE2_BIN pair`; the shim must return `URLs`, `Username`, and
`Password` fields and the fixture must serve the client paths under `/api`.

**Skills to read and apply** — `code-quality`, `writing-unit-tests`, and the
repository's existing dashboard specifications as needed for wire shapes.

**Acceptance — done when** —

- `make e2e-historical` is discoverable and launches the production binary in a
  fixed-size tmux PTY with isolated HOME/XDG/temp state.
- The fixture serves the startup `/api/event` stream, one
  `/api/session?limit=500` response containing exactly one fresh and one
  historical session, required empty message/permission responses, and both
  detail responses with distinctive titles; unexpected requests fail fast.
- The runner observes both detail responses and a fresh detail marker in the
  PTY before asserting.
- The independent oracle requires the fresh title, forbids the historical title,
  and requires live count `1`; it does not calculate truth with production code.
- Against the current binary, the command exits nonzero for the intended
  historical-session visibility/count assertion, not setup, timeout, or cleanup.
- The runner records request ledger, PTY output, assertion result, and cleanup
  status in `evidence/T01-pre-fix-red.md` and leaves no owned resource behind.
- The complete pre-fix execution reproduces the intended red result without
  leaked resources.
- No production fix, Rust test seam, real OpenCode state, Claude state, or new
  CI infrastructure is added.

**Gate** — report-only (refine-loop)

**Dependencies** — none

## Review Frame

**As of** — contract version 1

**Context** — Review this as a narrow, intentionally red manual release gate,
not as a general harness or production fix.

**Expectations** — Assess the delivered production-binary PTY slice against
contract version 1 and delivery profile version 2 without expanding their
acceptance boundary.

**Depth** — Apply focused, high scrutiny because the evidence is
release-blocking. Treat broader protocol coverage, additional scenarios,
framework extraction, CI automation, and the production fix as deferred unless
implementation evidence invalidates the scoped approach.
