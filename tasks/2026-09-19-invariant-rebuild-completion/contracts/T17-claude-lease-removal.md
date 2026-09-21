# T17 — Remove Claude's lease and synthetic heartbeat; PID probing becomes the reaper (Milestone 4b, step two)

**Contract version** — **6** (sealed; v5 text retained below). **v5→v6 (advisor ruling, 2026-09-22,
after T21 landed):** T21 (`2e2185b`, approved posture amendment) bounds the *visible* `Unknown`
state by the active window `W` in the one shared effective classifier — stale **unattested**
observations become `Idle` at and beyond `W`. This task requires the opposite outcome for a
different provenance class: a **loss-blind but live** Claude ambiguity must remain **visibly
`Unknown` past `W`**. That is now load-bearing context and a material requirement:
- T17 must use the **same shared classifier** — no harness-name branch, no second predicate. If the
  shared surface cannot express both outcomes together, **escalate before implementing** (this task
  already required escalation rather than retention; the condition now names this case).
- Acceptance must prove **both directions together**, in one test set: (a) stale unattested OpenCode
  evidence → `Idle` at `W`; (b) loss-blind-but-live Claude ambiguity → visible `Unknown` past `W`.
- The advisor's 4a revalidation (`decisions.md`, 2026-09-22) records that Milestone 6's whole-run
  review must verify T21 did not make this outcome impossible. The Review Frame is reissued with T21
  as context before dispatch.
Everything below is v5 text, unamended.

**Contract version** — 5 (sealed). **v4→v5 (advisor ruling, 2026-09-21, on the same report that
produced T19 v3):** T17 must **consume** the authority/provenance model T19 v3 establishes rather
than duplicate it, and the distinction is sharper than v4 wrote it. Claude's hook stream is
push-only and **not loss-detecting**, so *even an event-started ordinary turn* with a live PID
becomes the visible `Unknown` state after `W` without newer hook evidence — a live process is
process evidence, never proof that the last turn is still open. OpenCode's **loss-detecting** SSE
keeps an event-attested turn `Running` beyond `W` until a terminal event or a disconnect-triggered
authoritative resync; that difference lives in the shared basis, not in a harness-name branch.
Active permission waits stay `NeedsYou` while matching liveness holds; closed verdicts age out.
**T17 stays undispatched until T19 v3 gates**, and its frame names the shared authority distinction
as load-bearing. **v3→v4 (advisor ruling, 2026-09-21, raised by Ajeesh): material
contract change, correct now.** Ajeesh asked whether removing Claude's heartbeat is safe given
Claude's sparse event stream ("while the model is generating output, nothing at all happens in
terms of events"). Reading the code to answer him established three facts. (i) The heartbeat does
not cover that case today: `heartbeat_eligible` is `blocking_turn || blocking_tool_exists` and
`blocking_turn` is itself lease-bounded (`machine.rs:452-460`, `:470-480`), so at ten minutes of
silence the session stops being eligible, the lease demotes it, and `W` hides it at fifteen — a
Claude turn generating for more than ten minutes with no hook traffic is *already* hidden while
its process is alive. (ii) v3 never said what Claude's liveness basis becomes after the lease is
deleted; the natural reading (plain untimed, as OpenCode uses) is **insufficient**, because …
(iii) … PID liveness proves the process exists, not that the last turn is still open: a lost
`Stop` is unobservable on a push-only transport, which is the lease's own documented purpose
(`registry.rs:210-214`). Plain-untimed Claude would trade a bounded false negative for an
**unbounded false positive** (a finished session shown running until process exit), failing the
same no-false-state bar the lease's removal must meet. Transcript-derived terminal evidence was
rejected as an inadequate replacement (not guaranteed to run after the lost event; risks
reintroducing polling) and is to stay out unless a separate design proves a reactive authoritative
trigger. v4 therefore replaces the lease's *truthfulness* function rather than only deleting it:
see **Liveness authority** below. **v2→v3 (advisor ruling, 2026-09-21, from T19's escalation):**
behavior 5 was written for an "already-open turn" only and explicitly excluded `Idle`/`NeedsYou`,
which leaves a permission-waiting Claude session — the primary Claude attention case — unprotected
once the lease and heartbeat are gone. v3 replaces behavior 5 with the attention-inclusive
statement below, adds the tests that acceptance requires for it, and names the shared surface this
task **consumes** from T19 rather than defining a second predicate. **v1→v2, decomposition
correction (advisor ruling, 2026-09-21):** v1 was written on a false premise — that Claude was the
heartbeat's only caller — inherited from T15's correct finding that Claude is the only
`Some(lease)` caller. **Those are different inventories.** The 30-second synthetic heartbeat lane has a
**live OpenCode caller** today (`opencode/mod.rs:460` spawns `run_heartbeat_loop`, listed
in that module's doc at `:426-430`), so v1's criterion-6 escape ("delete the heartbeat
scheduler unless the inventory shows a named caller") would have let the implementer
retain the shared scheduler and leave Invariant 4 open. v2 corrects this: an
OpenCode heartbeat-removal task (**T19**, Milestone 4a) is now a **prerequisite**, any
remaining runtime caller of the shared machinery is an **escalation/blocker** rather than
permission to retain, and T17 still must not touch the OpenCode adapter. Root cause of the
miss, recorded in `decisions.md`: T15's lease-caller inventory was generalized to
ownership of the shared heartbeat scheduler.

**Review Frame (advisor, v5 — reissued with the shared authority amendment)** — Context: T17
removes Claude's ten-minute lease and synthetic heartbeat and must not duplicate the visibility
model T19 v3 establishes: PID liveness proves only process existence, and Claude's hook stream is
push-only and **not loss-detecting**, so a live PID can never prove the last turn is still open.
Expectations: delete every lease/heartbeat component; make PID death authoritative for retirement
without treating a live PID as perpetual turn proof; consume T19 v3's shared open-assertion
authority/provenance fact rather than inventing a second predicate; keep a matching-live open turn
`Running` through `W`, then — **even when the turn was event-started** — surface prolonged silence
as the visible `Unknown` state rather than `Idle` or indefinitely `Running`, because this authority
is loss-blind; keep active-human-wait `NeedsYou` visible while liveness holds; age out closed
verdicts; clear uncertainty only on new harness evidence; preserve one-shot identity/tombstone
ordering. Depth: full—process-versus-turn evidence, lost-terminal behavior, the loss-detecting
versus loss-blind authority distinction as a load-bearing shared fact, `W` boundary, both
projections, wait/closed-verdict distinction, identity races, caller inventory, spec truthfulness
and both false-negative/false-positive rollback directions are load-bearing.

## Liveness authority — the distinction that must be modelled

Claude and OpenCode are **not** the same kind of authority, and the model must say so
harness-neutrally (no harness-name branch in `shell/reclassify.rs`):

- **OpenCode:** the SSE transport has loss detection plus a reconnect-authoritative resync, so an
  untimed open turn is genuinely authoritative — it stays `Running`/visible with no time bound.
- **Claude:** hooks are push-only, so a matching-live PID is **process evidence, not turn-terminal
  evidence**. It can prove the route may stay visible; it can never prove the last turn is still
  open.

Required semantics: after the lease and heartbeat are deleted, a route whose process identity is
verified live keeps its attention visible, but an **ordinary open `Running`/tool state with no new
hook evidence past `W`** classifies as the **existing visible `Unknown`/degraded state** — not
`Idle`/hidden, and not indefinitely `Running`. **This applies even when the turn was event-started**:
Claude's authority is **loss-blind**, so openness cannot be sustained by the absence of a terminal.
The uncertainty is *stated*, because long generation and a lost `Stop` are observationally
identical. A new authoritative hook re-establishes the concrete evidenced state;
`PID_DEAD`/`RECYCLED_PID` produces exactly one retirement; `INCOMPARABLE` is `Unknown` immediately.
No timer-driven publication and no refreshed freshness, in any case.

**Consume, do not duplicate:** the authority/provenance fact is **T19 v4's shared open-assertion
model** (which kind of evidence attests an open turn, whether that authority is loss-detecting, and
how a child's effective classification rolls up to a parent). T17 populates it for Claude's
producers and reads it; it must not add a second predicate, a harness-name branch, a
Claude-specific visibility rule, **or a second promotion rule** — Claude subagent hierarchies
consume T19 v4's attestation-aware R6 rollup unchanged. If T19's surface cannot express
"loss-blind authority" for this case, that is an **escalation**, not a local widening.

**Attention is the exception, and it is load-bearing:** an active human wait remains `NeedsYou` and
visible while the matching process identity is live, **even past `W`** — the user obligation itself
is the signal (T19's shared `NeedsYou` basis). A closed-verdict `NeedsYou` still ages out. The
`W`→`Unknown` ambiguity rule applies to ordinary open `Running`/tool state lacking new hook
evidence; it is never a route to hiding or downgrading an unresolved permission wait.

T17 owns the necessary shared-model surface for this distinction (the basis must be able to say
*which kind* of liveness authority it carries). The exact representation is implementation design;
these semantics are sealed. **If the existing model cannot express them, that is an escalation.**

**Specs must state that PID liveness is process evidence, never turn-terminal evidence.**

**Preconditions** — T16 landed (98150f1): process identity crosses the hook
boundary and the read-only PID checker is proven zero-write. **T19 landed
(OpenCode heartbeat removal, Milestone 4a)**: the shared heartbeat scheduler and
its corrective publication must have no remaining runtime caller before this task
deletes them; a caller still present at dispatch time is an escalation/blocker,
not a licence to retain. Ajeesh's observation
window must show **adequate comparable coverage and zero findings of either
blocking class** — `PID_DEAD_WHILE_ATTENTION_BEARING` or
`RECYCLED_PID_WHILE_ATTENTION_BEARING` — per T16's window permission condition.

**Why this task exists** — Invariant 4b's second half. With the checker's evidence
in hand, the ten-minute lease (`MAX_LIFETIME_MILLIS`,
`session_state/machine.rs:312`) and the 30-second synthetic heartbeat stop being
Claude's liveness mechanism, and PID probing becomes authoritative. **Rollback
trigger (binding, mirroring 4a's):** any single instance of a live Claude session
being retired or demoted while its process is provably alive reverts this deletion
commit.

**Context** — goal: the second half of "zero periodic sweeps, zero synthetic
heartbeats", with no loss of the attention signal the lease currently provides ·
who uses it: Ajeesh's TUI and the `--json` consumer · scale: the Claude adapter,
the shared lease/publication machinery it was the only user of, and the
render/JSON paths that consumed its verdicts · criticality: safety-net removal —
a lost attention signal here is non-deferrable, and the removed mechanism has no
fallback.

**Boundaries** — owns:

- `crates/dashboard/src/claude/mod.rs` — remove the lease-comparison checker, its
  cross-product/coverage accounting and its routine comparison logging; convert
  the surviving PID probe lane into the **authoritative reaper** (see behavior 1);
  remove the timed lease admission, the 30-second interval and its heartbeat
  `select!` arm, and the mapper's heartbeat handoff.
- `crates/dashboard/src/claude/mapper.rs` and its `CONTRACT` block — the heartbeat
  handoff's removal and the reaper's interactions; `DESIGN.md` in the same change.
- `crates/dashboard/src/session_state/` — `machine.rs`
  (`MAX_LIFETIME_MILLIS`, lease category/eligibility, `LivenessBasis::category` as
  it serves lease expiry), `publication.rs` (the heartbeat scheduler and the
  timed-expiry corrective publication), `registry.rs` (lease/eligibility
  queries), and the snapshot/observation surfaces needed to set and clear the
  per-session Unknown for incomparable identity (T13c's marker, reused — behavior
  4).
- `crates/dashboard/src/shell/` — the render-time expiry demotion and **whatever
  active-window surfaces are required** to express "an alive process keeps an
  already-open turn visible" (behavior 5). `reclassify.rs` alone may be too
  narrow; name every file you touch and why.
- `crates/dashboard/src/json_stream/dto.rs` and the governing JSON requirements —
  if `Stale` reachability or the state enumeration changes.
- Specs: `client.md` R1.7, `overview.md` **R3.4** (not `client.md` — R3.4 lives in
  overview), `claude.md` R17, `visuals.md` R6.9.

Required behavior:

1. **The surviving probe lane is the reaper.** A matching-live probe is
   **publication-silent and never refreshes activity**; `PID_DEAD` or
   `RECYCLED_PID` drives the single terminal transition; `INCOMPARABLE`/unknown
   never retires a route. Log transitions and errors, not every healthy periodic
   probe. The lease-comparison instrument itself is deleted — the product needs
   the probe, not a permanent evidence log.
2. **The terminal is exactly one route retirement.** A confirmed death produces
   one `SessionGone`-class route retirement publication — **not** a fabricated
   turn completion — and nothing further for that route. `RECYCLED_PID` takes the
   same transition as `PID_DEAD`.
3. **Identity generation and tombstones.** Before applying a dead result, re-check
   that the route is still bound to the probed identity generation. Tombstone the
   exact dead `(pid, birth identity)` incarnation: a later envelope carrying that
   tuple cannot revive it, while a hook presenting a different, newly verified
   tuple may establish a **new incarnation** — that is not resurrection. A route
   whose identity changes during a probe must not apply the stale death result.
4. **Incomparable identity is observable.** Once the lease is gone, an
   unverifiable route must not be left silently in its prior `Running`/`Idle`
   state: reuse T13c's explicit per-session Unknown/degraded display (and its JSON
   form) while process liveness is incomparable, preserving substantive detail and
   clearing it only on verified matching identity or establishing harness
   evidence. Never emit `Gone` for it. This falls under the approved
   unavailable-evidence amendment — no new posture.
5. **Visibility follows verified liveness; ambiguity is stated, never papered over.** A matching-live
   probe preserves visibility without changing the badge, advancing `last_updated`/`activity_revision`
   or emitting a snapshot, per the **Liveness authority** section:
   - an ordinary open `Running`/tool state with a matching-live process stays `Running`/visible
     through `W`, and past `W` with no new hook evidence becomes the existing **visible
     `Unknown`/degraded** state — **even when the turn was event-started**, because Claude's
     authority is loss-blind — never `Idle`/hidden and never indefinitely `Running`;
   - an **active human wait** stays `NeedsYou`/visible while the matching process identity is live,
     even past `W`; a **closed-verdict `NeedsYou`** (T19's non-live basis) still ages out;
   - a new authoritative hook clears the uncertainty to its evidenced state;
   - `PID_DEAD`/`RECYCLED_PID` produces exactly one retirement; `INCOMPARABLE` is `Unknown`
     immediately;
   - OpenCode's untimed, **loss-detecting** event-attested behaviour is unchanged.
   T17 **consumes T19 v3's shared open-assertion authority/provenance model** — both its attention
   surface and this fact — and must not create a second predicate or a harness-specific visibility
   rule.
6. **Clean cutover of the shared machinery.** A hypothetical future adapter is not
   an owner, and neither is a caller that T19 was created to remove. T15
   established Claude as the only current `Some(lease)` caller and OpenCode as
   opted out — that is a **lease-caller** inventory, and it is **not** an ownership
   inventory of the shared heartbeat scheduler (v1's error). With T19 landed, the
   current-caller inventory for this task must show **no remaining runtime caller**
   of the 30-second heartbeat scheduler or its corrective publication: delete
   `MAX_LIFETIME_MILLIS`, the lease category/eligibility code, the heartbeat
   scheduler and its corrective publication, their APIs and their tests. **A
   discovered remaining caller is an escalation/blocker** — it means this run's
   decomposition is incomplete, not that the machinery may be retained. The
   OpenCode adapter stays untouched by this task.
7. **Tests replaced, not dropped.** Lease/heartbeat tests are replaced by
   process-liveness behavior; no test is left pinning a removed timer.

**must not touch** — the opencode adapter, its divergence checker or the sweep
deletion (T13/T14's); the permission-lane loop; `is_running`.

**Conventions** — repo `CLAUDE.md`: the adapter owns harness interpretation,
`CONTRACT` blocks stay in sync, spec R-numbers cited and never renumbered, logs to
stderr, `make build && make test && make clippy && make fmt` clean.

**Skills to read and apply** — `code-quality`, `software-design`,
`writing-unit-tests`.

**Acceptance — done when**:

1. **No lease, no synthetic publication.** A healthy long-running turn with no
   hook traffic is not expired, and no timer-driven synthetic publication is
   emitted on the Claude path.
2. **One-shot retirement.** A confirmed dead process yields exactly one terminal
   route-retirement publication (not a fabricated turn completion); a second probe
   of that route publishes nothing; `RECYCLED_PID` takes the same transition as
   `PID_DEAD`.
3. **Ordering and identity races.** A same-tuple late envelope cannot revive a
   tombstoned incarnation; a different, newly verified tuple establishes a new
   incarnation and is not treated as resurrection; an identity change during a
   probe suppresses the stale death result. Each with a race test.
4. **Unverifiable routes are visibly Unknown, never retired.** Model, render and
   JSON tests for the incomparable case; it clears only on verified matching
   identity or establishing harness evidence; no `Gone` is emitted for it.
5. **Verified visibility, attention, and the ambiguity boundary — seven directions pinned.** Tests
   prove no `last_updated` advance, no snapshot emission, no turn opening and no `Idle`/`NeedsYou`
   badge change on the live paths, and cover:
   (1) **Ajeesh's case** — an open turn with a matching-live process and zero events beyond the old
   ten-minute lease, but inside `W`, stays `Running`/visible with unchanged freshness and no
   publication;
   (2) the same case **past `W`** becomes the **visible `Unknown`/degraded** state — never
   `Idle`/hidden, never indefinitely `Running`;
   (3) a **new authoritative hook** clears that uncertainty to its evidenced state;
   (4) an **active human wait** remains `NeedsYou`/visible past `W` while the process identity
   matches;
   (5) a **closed-verdict `NeedsYou`** still ages out;
   (6) `PID_DEAD`/`RECYCLED_PID` retires exactly once and `INCOMPARABLE` is `Unknown` immediately;
   (7) **OpenCode's** untimed SSE-backed behaviour is unchanged.
   All seven are deterministic model/render tests with a fake or explicit clock on **both**
   projections; no additional live observation window is required for the long-generation scenario.
6. **The evidence instrument is gone.** The lease-comparison checker, its
   cross-product/coverage accounting and its routine comparison logging are
   deleted; the probe lane survives as the reaper and logs transitions/errors
   only.
7. **No ownerless machinery remains.** The gate report carries the explicit
   current-caller inventory, and it must conclude **no remaining runtime caller**
   for the heartbeat scheduler or the corrective publication. Every lease/heartbeat
   component without a current runtime caller is deleted; any component retained
   names its existing caller in the code. A non-empty heartbeat-caller inventory is
   the escalation in criterion 6, not a retention verdict.
8. **Specs** updated: `client.md` R1.7, `overview.md` R3.4, `claude.md` R17,
   `visuals.md` R6.9, the governing JSON contract if the state enumeration
   changed, and no dangling reference to the lease as Claude's liveness. The specs
   must additionally state that **PID liveness is process evidence, never
   turn-terminal evidence**, and document the `W`→visible-`Unknown` ambiguity for an
   ordinary open turn with no new hook evidence (with the active-wait exception).
9. `make build && make test && make clippy && make fmt` all clean.

**Gate** — report-only (refine-loop) — safety-net removal, no review-skipping.

**Dependencies** — after T16 (gated), **after T19 v3 (gated — it establishes the shared
open-assertion authority/provenance model this task consumes, and the advisor ruled T17 stays
undispatched until v3 gates; the shared heartbeat scheduler must also have no remaining runtime
caller)**, and after Ajeesh's observation window permits it; before Milestone 6 (final spec sync).
T14 (the opencode sweep deletion) is independent of this task. **T19, T14 and T17 serialize on the
OpenCode runtime and the shared `session_state` machinery — never concurrent.**
