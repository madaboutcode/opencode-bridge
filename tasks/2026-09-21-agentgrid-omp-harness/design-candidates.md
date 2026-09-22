# Agentgrid omp Harness — Candidates

Supported envelope rows: 6 policy sets (covering the explicitly supported mapping/isolation cases); Ignored: 7; Unresolved: 11 policy questions covering protocol compatibility, identity/incarnation, reconnect ordering, freshness/terminal ownership, resource bounds, trust, shutdown, and approval verification. Open questions: see [`design-model.md`](design-model.md) and the unresolved scenario rows in [`design-scenarios.md`](design-scenarios.md). Facts still assumed: protocol version negotiation is absent; connection-to-session cardinality is not a safe identity rule.

Decision criteria, in order: (1) no false identity or lifecycle claims, (2) deterministic recovery under disconnect/reconnect and malformed input, (3) containment of external failures and bounded resources, (4) fit with the existing `SessionSnapshot`/`HarnessAdapter` boundary, (5) implementation complexity, (6) operational and distribution burden. Hard constraints: core must not see raw omp wire data; a client failure cannot terminate other harnesses; a late record must not resurrect a completed session without an explicit rule.

## Candidate A — Thin push adapter (POC-shaped)

The listener parses bounded JSONL and maps each accepted full snapshot directly to `SessionSnapshot`; a small map tracks session freshness while core receives `Snapshot`/`Gone`. Pattern: bounded ingress plus last-write-wins cache. Special cases: unresolved collision, incarnation, terminal, clock, and backpressure rules remain outside the model. It is viable only if the protocol supplies authoritative source ordering/incarnation or the product relaxes the hard no-resurrection invariant. Without that evidence it is eliminated, not an acceptable fallback.

## Candidate B — Adapter-owned normalized session state machine

The listener owns transport bounds; a versioned decoder produces typed relay records; a pure omp state machine owns identity admission, source incarnation/connection membership, terminal status, accepted ordering evidence, freshness observation, and complete snapshot construction. The adapter emits only provider-neutral upserts/tombstones. Pattern: single writer per session plus explicit lifecycle state machine and authoritative full-snapshot resync. It still needs explicit rules for protocol evidence, core observation ownership, bounds, trust, and tombstone GC; ownership alone does not solve them.

## Candidate C — Generic core observation/reconciliation layer

The omp adapter remains a transport decoder and forwards a normalized observation stream; a new harness-neutral core reconciler owns connection loss, freshness, terminality, and resurrection prevention for all harnesses. Pattern: centralized reconciliation and lease/observation state machine. It handles cross-harness consistency best if the same trust/order model is shared, but currently widens the core beyond its complete snapshot/tombstone contract and risks leaking harness-specific evidence into generic state. It gives up adapter isolation and makes this feature depend on changes to existing harness semantics.

## Candidate D — Protocol-augmented thin ingestion

Change the relay contract first: every message carries protocol version, a source-issued `incarnation_id`, and a fencing `generation` that is monotonic across incarnations for a native session, plus a monotonic per-incarnation sequence and explicit hello/bye ordering and connection membership. The durable provider identity becomes `(HarnessKind("omp"), session_id, generation)`; reconnect retains the same generation, while a legitimate id reuse receives a higher generation. The adapter remains thin because source evidence makes duplicate, reconnect, and late-record handling deterministic; core still receives complete snapshots/tombstones keyed by the chosen durable identity. It handles ordering and ID reuse best, but requires coordinated extension/adapter rollout, mixed-version negotiation, and distribution/update ownership before any adapter code ships.

## Common scenario scorecard

| Criterion / scenario family | A: POC thin | B: adapter state machine | C: core reconciler | D: protocol-augmented thin |
|---|---|---|---|---|
| Clean mapping, concurrent roots/children | follows | follows | follows, with core changes | follows after rollout |
| Malformed/oversized/slow client isolation | follows with bounded listener | follows with bounded listener | follows, but core sink pressure is coupled | follows with bounded listener |
| Two connections / id reuse / old bye | fails without new source evidence | requires explicit local/source policy; can isolate but cannot invent chronology | requires generic policy and source evidence | follows from incarnation + sequence |
| Disconnect vs terminal vs reconnect | special cases, ambiguous | one owner, policy still required | central policy, affects all harnesses | source sequence plus explicit terminal contract |
| Timestamp skew/equality | fails if timestamp-only | can refuse to use untrusted timestamps, preserving uncertainty | same | sequence is authoritative; timestamp display-only |
| Core boundary preservation | yes | yes | no, changes core contract | yes |
| Mixed-version rollout/distribution | weak | explicit decoder/version gate required | coupled across all adapters | highest burden; protocol change required |
| Implementation/operational cost | lowest | medium | highest cross-cutting cost | medium-high coordination cost |

The decisive hard constraint is no silent stale resurrection. A is eliminated without new source evidence. B can preserve the existing core boundary only by refusing ambiguous competing incarnations and publishing observation uncertainty rather than claiming terminality; D removes the ambiguity at the source. The existing core's adapter-local absence/tombstone ownership makes B viable as a conservative first release, while D is stronger if protocol rollout is in scope.

## Dismissed

| Alternative | Reason | Reason status |
|---|---|---|
| File-scraping fallback as the first implementation | Explicitly deferred by handoff; changes active-source ownership and adds historical reconciliation before push semantics are safe. | verified from handoff; impact inferred |
| Connection identity as session identity | The protocol explicitly keys multiplexed records by `session_id`; reconnect and independent connections make connection identity unstable. | verified from protocol |
| Timestamp-only last-write-wins with no terminal/epoch state | Timestamps do not distinguish old connections, clock skew, duplicate records, or a late snapshot after bye. | verified protocol gap + design inference |

## Recommendation (preliminary, not selected)

Keep Candidate B as the leading boundary direction, but withhold selection until the user answers the explicit scope gate: **accept a relay protocol change and coordinated mixed-version rollout (choose D)**, or **reject that scope and choose B with conservative ambiguity behavior**. B best contains omp-specific uncertainty and preserves the existing core boundary; D is technically stronger when the source can issue a fencing generation across incarnations. Candidate A is eliminated under the hard constraint. Candidate C is not justified until a second push harness proves that observation reconciliation is truly shared without harness-specific trust semantics.

The recommendation changes if: (a) verified generation/sequence can be added and rollout is acceptable — favor D; (b) native ids may be reused without a source generation — reject any design claiming permanent terminality; (c) core already owns observation leases/retention — reshape B into a mapper-only adapter (current inspection instead shows adapter-local absence/tombstone eligibility); (d) multiplexing is mandatory and per-connection epochs are insufficient — use source generation; or (e) same-user socket trust is not acceptable — add an authentication/authorization boundary before ingestion.

Found by the search, not predicted at the start: the central choice is protocol evidence versus adapter-local state ownership; missing source chronology cannot be made true merely by naming an adapter state machine. `session_bye`, reconnect, and heartbeat silence are distinct evidence classes.

## Decision

Pending user choice — advisor sign-off withheld. No implementation decomposition, contracts, or ADRs until the user accepts or redirects the candidate model.

