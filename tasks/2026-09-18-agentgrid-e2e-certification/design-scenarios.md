# Agentgrid E2E Certification — Scenarios

dtree slug: `20260918-agentgrid-e2e-certification-design`

## Tree

The decision tree searched five dimensions: certification claims, stimulus
trust boundary, activity oracle, time control, and release policy.

```text
Certification target
├── Activity truth
│   └── fresh / boundary / historical / metadata-only refresh
├── Lifecycle truth
│   └── running / completed / permission / subagent / no further events
├── Transport truth
│   └── startup / REST failure / SSE loss / restart / reconnect / replay
├── Integration truth
│   └── real OpenCode / real Claude hooks / protocol drift
└── Process truth
    └── normal quit / SIGTERM / child exit / bind conflict / cleanup

Stimulus trust boundary
├── real service only                 (pruned: nondeterministic seeding/faults)
├── deterministic fixture only        (pruned: cannot prove wire compatibility)
└── hybrid two-lane                   (chosen)

Activity oracle
├── source-authoritative ledger       (chosen)
├── REST timestamps only              (pruned: misses metadata reactivation)
└── TUI-only                          (pruned: no independent truth)

Time control
├── historical source timestamps      (chosen)
├── production virtual clock          (pruned: test timing seam)
└── long real waits                   (pruned for fast lane; retained for bounded lease lane)

Release policy
├── pinned real lane required         (chosen for advertised integrations)
├── deterministic-only gate           (pruned: real regressions can ship)
└── silent conditional skip           (pruned: false green)
```

## Semantic oracle contract

The independent ledger keeps `source_activity_at` and
`presence_freshness_at` separately.

- REST `SessionInfo.time.updated` advances both only when valid and newer.
- Receipt-timestamped lifecycle, tool, and permission events advance both.
- Metadata, usage, listing, reconcile receipt, and transcript rereads advance
  neither.
- A heartbeat advances presence only while an already-evidenced bounded lease
  is valid; it never advances semantic activity or renews the lease.
- A REST-only open turn cannot acquire a heartbeat lease.
- Child activity can keep a parent present; child metadata cannot.
- A duplicate/replay or late event cannot reopen a terminal session. A newer
  genuine start can begin a new turn.
- Missing, unparsable, or more-than-five-minutes-future source timestamps do
  not advance freshness and do not fall back to receipt time.
- Lifecycle events require durable sequence or stable nested upstream identity.
  Identity-less lifecycle frames are an explicit compatibility failure, never a
  guessed fresh event.

## Envelope

| Scenario | Status | Reason | Re-entry condition |
|---|---|---|---|
| Empty isolated startup and pairing | Supported | Proves no user-state dependency and clean startup. | Never remove. |
| Fresh plus historical inventory in default 15m window | Supported | Release-blocking regression scenario. | Never remove. |
| Repeated metadata sweeps over mixed fresh/old inventory | Supported | Directly catches the reproduced metadata-reactivation bug. | Never remove. |
| Old REST-observed incomplete/open turn | Supported | Proves REST observation cannot acquire a heartbeat lease. | Never remove. |
| Recent completed versus old completed session | Supported | Separates visibility age from running/actionable state. | Never remove. |
| Running to completed lifecycle | Supported | Prevents false-running after terminal. | Never remove. |
| Child presence inheritance | Supported | Required by the existing R3.3 contract. | Never remove while subagents are advertised. |
| Duplicate, replay, decreasing sequence, and conflicting payload | Supported | Prevents reconnect from reopening or duplicating sessions. | Never remove. |
| Metadata/replay after completion | Supported | Catches terminal-state resurrection. | Never remove. |
| REST failure, SSE disconnect, service restart, recovery | Supported | Proves health and state recovery without dashboard restart. | Never remove. |
| Permission/needs-you lifecycle | Supported if advertised | User-facing attention path has separate event correlation. | Remove only if permission support is explicitly withdrawn. |
| Lost completion/source-process death and lease expiry | Supported | Bounds synthetic liveness; prevents infinite heartbeat. | Never remove for a liveness release. |
| Real Claude hook lifecycle | Supported if advertised | Only a real CLI/hook run proves this integration claim. | Remove only if Claude support is withdrawn. |
| Metadata title/model/usage accuracy | Supported | Independent oracle catches display drift and metadata/liveness coupling. | Never remove. |
| Normal quit and SIGTERM cleanup | Supported | Prevents leaked processes, sockets, ports, or terminal modes. | Never remove. |
| Exact timestamp equality at the 15m boundary | Ignored by wall-clock E2E | Exact equality is controlled-clock/unit territory; E2E uses guard bands. | Re-enter if a deterministic clock boundary lane is added. |
| Random chaos and arbitrary packet corruption | Ignored | Not needed to establish the supported protocol/failure contract. | Re-enter when a chaos/reliability claim is made. |
| Model-quality or answer-quality behavior | Ignored | Dashboard certification observes harness state, not model correctness. | Re-enter if agent behavior becomes a product claim. |
| Unpinned upstream drift | Ignored for release pass | Scheduled canary evidence cannot be a deterministic release gate. | Re-enter when an upstream version is pinned and supported. |
| Developer's existing live database/service | Ignored as a gate | Useful diagnosis only; it is not isolated or reproducible. | Re-enter only as manually attached evidence. |
