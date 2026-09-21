# Agentgrid E2E Certification — Candidates

Supported: 15 scenarios, with 5 explicitly ignored or conditional (see
`design-scenarios.md`). Open questions: 3 (see `design-model.md`). Facts still
assumed: the release will pin supported upstream versions and provide isolated
credentials for any advertised real lane.

## Candidate A — Real-service black box

Launch isolated real OpenCode and Claude services, drive them through real CLIs,
hooks, REST, SSE, and a PTY, and use independent REST/transcript observations
as the oracle. Pattern: black-box compatibility certification. Special cases: 5
(seeding history, timing, faults, auth, cleanup). Handles best: upstream drift.
Handles worst: deterministic old timestamps, replay/order faults, and service
failure. Gives up: reliable PR speed and precise fault coverage.

### GAN critique and correction

- **Attack:** model/auth/network variance makes stale-session assertions flaky.
  **Correction:** isolate the database and use a pinned environment, but this
  still cannot deterministically create every historical/order branch.
- **Attack:** REST inventory alone can bless the exact metadata-refresh bug.
  **Correction:** add an independent source ledger and assert every card plus
  aggregate counts; this turns A into a partial hybrid.
- **Attack:** skipped unavailable services become false green.
  **Correction:** classify unavailable lanes as `BLOCKED`, not `PASS`.

## Candidate B — Deterministic protocol fixture only

Run the production binary against a small independent REST/SSE/Claude-hook
fixture that emits literal supported wire records, with barriers and scripted
faults. Pattern: deterministic protocol simulator plus black-box TUI oracle.
Special cases: 3. Handles best: the regression, event ordering, metadata-only
refresh, replay, and failure recovery. Handles worst: upstream wire drift and
real hook registration. Gives up: a direct claim that OpenCode/Claude itself
still works.

### GAN critique and correction

- **Attack:** the fixture can mirror the mapper's assumptions and self-validate.
  **Correction:** keep a separately authored ledger and ban imports of adapter,
  reducer, mapper, or timestamp code; this reduces but does not remove protocol
  drift risk.
- **Attack:** fake hooks do not prove real Claude CLI invocation or settings
  isolation. **Correction:** add a real compatibility lane; B becomes the
  deterministic half of C.
- **Attack:** a fixture-only green result could ship a broken upstream pairing.
  **Correction:** require pinned real-lane results for every advertised
  integration.

## Candidate C — Hybrid two-lane certification (recommended)

Use an independent deterministic protocol fixture as the fast behavioral gate,
and a separate pinned real OpenCode/Claude compatibility lane before release.
Both launch the production binary in a fixed PTY and produce the same evidence
schema; only the deterministic lane owns exhaustive timing/fault branches.
Pattern: independent oracle plus compatibility contract. Special cases: 2
(lane reporting and pinned-environment provisioning). Handles worst: real
compatibility and deterministic regression together. Gives up: one universal
runner and zero external prerequisites.

### GAN critique and correction

- **Attack:** the real lane becomes optional evidence. **Correction:** no silent
  skips; `FAIL`, `BLOCKED`, or `FLAKY` blocks an advertised integration claim.
- **Attack:** the fixture proves the wrong activity semantics. **Correction:**
  the ledger owns two clocks, explicit raw event rules, replay identity,
  bounded lease expiry, and future-timestamp behavior.
- **Attack:** TUI counts pass while stale cards remain. **Correction:** assert
  source inventory, every rendered card's identity/age/category, aggregate
  header/footer counts, and absence of old actionable cards.
- **Attack:** a lost terminal keeps a session alive forever. **Correction:**
  lease expiry is mandatory; the deterministic lane uses a seeded-old fast path,
  while the release lane includes the full bounded-lifetime path.

## Dismissed

| Alternative | Reason | Reason status |
|---|---|---|
| Real service only | Cannot reliably seed old timestamps or inject ordered transport faults. | verified by current live reproduction and harness constraints |
| Fixture only | Cannot certify real OpenCode/Claude wire and hook compatibility. | verified by trust-boundary analysis |
| TUI text/screenshots as sole oracle | Counts and viewport output can hide stale cards or source drift. | verified by the reproduced contradiction |
| Production virtual clock | Adds a test seam whose timing can diverge from the shipped path. | assumed risk, chosen against simpler historical timestamps |
| Silent conditional skips | Converts unavailable integration claims into false green results. | design rule |

## Recommendation

Choose **Candidate C**. The release-blocking stale-session test belongs in the
deterministic lane: seed fresh, boundary-guarded, historical, terminal, and
open-turn sessions; run repeated metadata sweeps; then assert the independent
ledger, every TUI card, and all aggregate counts. The pinned real lane proves
that the supported OpenCode/Claude protocols still reach the same production
path. The decision is driven by the incident's two simultaneous requirements:
deterministic semantic coverage and real integration truth.

The recommendation changes only if the project explicitly drops an advertised
OpenCode/Claude integration or accepts an uncertified release claim.

Found by the search, not predicted at the start: the oracle needs separate
semantic-activity and presence-freshness clocks, plus a bounded heartbeat lease;
otherwise a suite can reproduce the right-looking counts while still allowing
old sessions to remain live.

## Decision

Pending user confirmation — Candidate C recommended — 2026-09-18
