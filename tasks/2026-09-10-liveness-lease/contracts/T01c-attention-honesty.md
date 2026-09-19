# T01c — Honest Stale/Unknown attention (M1)

**Contract version** — 4 (revised after refine-loop escalation, 2026-09-10;
v3 → v4: narrows v3's ruling-1 wording — see "attention() and Category, v4
correction" below. v3's requirement that `attention()` "decide through" the
shared function was written too broadly: as literally stated, it required
publishing a specific non-`Running` value whenever the shared function
returns non-`Running`, which collides with the delivery profile's own
non-negotiable ("no expiry path can publish `Idle`") in a real, reachable
scenario found during implementation (a real accepted event can renew
`last_activity_at` generically while a masked, individually-expired open
tool with no open turn produces `Category::Stale` — see the escalation this
version resolves, `gates/T01c-report.md`). v4 narrows the requirement to
what actually closes the defect: `attention()` consults the shared function
only to decide whether to *keep asserting* `Running`; the non-`Running` case
falls through to `attention()`'s pre-existing branch logic, unchanged. This
does **not** eliminate the `Idle`-for-`Stale` collision — that behavior is
confirmed **pre-existing** (present before T01c, in the exact same scenario,
via the exact same fallthrough; T01c only made it visible by testing
adjacent to it) and is out of this task's scope to fix. It is accepted as a
documented known issue — user-approved 2026-09-10, deferred.md entry below,
delivery-profile amended to v4 to record the exception. v2 → v3: excludes
`NeedsYou` from the demotion explicitly, forbids a published `Category`
field, narrows the INV2 acceptance item to its display-reachable branches.
v1's draft, which proposed re-opening `publication.rs`/`shell/app.rs`, was
rejected in favor of render-time derivation — see `decisions.md`)

**Context** — goal: make an expired session's badge honest. T01b (`f3e0d0a`)
fixed *screen presence* (a silent session's tile ages off within
`max(MAX_LIFETIME, W)`) without touching `AttentionState` — its corrective
publication republishes the cached `projection` unmodified except for the
outer `freshness_at`. T01c fixes *badge honesty*: for `Window::All`, or any
session still inside `W` after its lease expires, a `Running` badge must
stop asserting Running once residue exists past `MAX_LIFETIME`.
**`NeedsYou` is deliberately excluded from this demotion** — see Design's
"NeedsYou is untouched" note; the Context above previously implied otherwise
and was wrong, fixed in this revision. This is computed at **render time**,
not published — see Design below · who uses
it: every session tile's badge; only Claude currently produces `Stale`
(opencode resyncs via REST instead of degrading, per the source design) but
the computation lives in shared `shell`/`snapshot` code, not harness-specific
code · scale: local in-process state, no external dependents · criticality:
high — four M1-tagged spike properties (CLAUDE-INV2, SCN1, SCN2, T2) are
stated in terms of `category()` reporting `Stale`/`Unknown`, and this is the
last piece needed for M1's own claim (both write sites, expiry-without-
mutation, honest display) to be true at the badge level, not just the timing
level.

**Delivery profile** — `tasks/2026-09-10-liveness-lease/delivery-profile.md`
version 3 (advisor-amended 2026-09-10 specifically for this task, rather than
let this contract reinterpret v2's wording on its own authority). v3's bar:
"No expiry path can **publish** `Idle`... Honest `Stale`/`Unknown` is the
required outcome in the data... What remains forbidden is a code path that
*records* completion [on the strength of expiry]," with the scope clause
stating explicitly that the bar governs published state, not visual
treatment. User decision (2026-09-10): `Stale` sorts and renders
**identically to `Idle`** — same tier in `session_order_key`/`state_urgency`,
same colour/glyph. No new `mosaic::State` variant, no `palette.rs` change.
The data-level distinction still must exist — per Item 2 in Design below, as
the shared function's return value and the tests that exercise it, **not**
as a published field.

## Design (advisor-approved 2026-09-10, after rejecting two other shapes)

**Rejected shape 1** (draft v1): republish an honestly-updated `attention`
from `publication.rs`'s corrective branch. Rejected because it re-opens
`publication.rs`/`registry.rs` (T01b's owned, gated files) and trips
`shell/app.rs`'s `differs_ignoring_last_updated`, un-dismissing a tile on a
synthetic tick — reopening a scoping decision already recorded and closed in
`decisions.md` ("R7.2 scope").

**Rejected shape 2** (first cut of shape 3, below): derive staleness at
render time from `AttentionState::Running`'s existing `turn_started` field
alone (`now - turn_started > MAX_LIFETIME`). Rejected: `turn_started` is
`TurnBasis`'s fixed turn-open timestamp (`machine.rs:240-251`), set once and
never renewed — it is not what `category()`'s `blocking_turn()` actually
gates on (`last_activity_at`, renewed by every accepted event, `machine.rs:
341`). Using the fixed basis for a render-time expiry decision reproduces
CLAUDE-INV4's rejected alternative at the render layer instead of the
machine layer: a turn kept alive by frequent real activity would render
falsely `Stale` once its fixed open-time alone crosses `MAX_LIFETIME`.

**Chosen shape**: `shell/reclassify.rs` already implements the pattern this
task needs, proven safe in production — it computes a time-derived
`attention` demotion (`Running`→`Idle` past window `W`) fresh every render
frame from stored snapshots, downstream of `shell/app.rs`'s
`differs_ignoring_last_updated` comparison, never written back to `self.live`
(`app.rs:263`, `reclassify(self.live.snapshots(), now, window)`). This is why
R3.4's window demotion has never broken dismissal. T01c extends this same
mechanism with a second, `MAX_LIFETIME`-driven demotion (`Running`→`Idle`,
per the user's sort/visual decision above — no new `State` needed) instead
of inventing a new one.

**`NeedsYou` is untouched by this design, deliberately (advisor ruling,
2026-09-10).** Only `Running` is demoted. Consider the session this excludes:
one blocked at a permission prompt whose harness then died — it stays
`NeedsYou` until `W` ages it off; the lease never touches it. `NeedsYou` is
the one badge where a false clear is genuinely harmful — silently demoting a
real, still-waiting permission prompt would hide the one thing the user must
act on. Ageing off under `W` on schedule is the safer failure than a
lease-driven clear. If a future task wants to demote `NeedsYou` too, that
needs its own acceptance item, its own test, and its own reasoning — not an
extension of this one by analogy.

To avoid the `turn_started` trap, `AttentionState::Running` carries a single
new opaque value — a `LivenessBasis` (name illustrative, not mandated) —
constructed only by the shared liveness function in `machine.rs`, holding
whatever raw inputs `category()`'s `blocking_turn`/`blocking_tool_exists`/
`idle_via_event` branch actually needs (the renewed `last_activity_at`, the
freshest open-tool `started_at`, `idle_via_event`). **The shell must not
destructure it** — it is machine-internal state carried through, not
shell-owned data (advisor's encapsulation ruling: three loose fields on a
shell-visible type is imported unreasoned state and reopens the same
correspondence risk this design exists to close). `reclassify.rs` passes the
opaque value plus `now` to the one shared pure function; nothing else reads
its contents.

`category()`'s branch logic (`machine.rs:385-397`) is refactored into that
one shared function, taking the opaque basis and `now`.

**`attention()` and `Category`, v4 correction.** `attention()` consults the
shared function to decide **only** whether to keep asserting `Running`:
`Category::Running` → publish `Running` (this closes the actual defect —
`attention()`'s Running branch previously never consulted `idle_via_event`
or expiry at all, so a session could be asserted `Running` forever past its
lease; it no longer can). Any non-`Running` result falls through to
`attention()`'s pre-existing branch logic, unchanged (`active_human_wait` →
`NeedsYou`, `terminal_attention` → `NeedsYou`, else → `Idle{last_semantic_
change_at}`) — this task does not also require `attention()` to publish a
value that *distinguishes* `Category::Stale` from `Category::Idle`/`Unknown`.
v3's wording required exactly that distinction ("not merely populate the
opaque basis while keeping its own separate branch logic") and was wrong:
traced through the scenario where a real accepted event renews
`last_activity_at` generically while the session's only open tool has an
independently-expired basis and no turn is open, `Category::Stale` results,
and *any* fallthrough that tries to publish something Stale-specific still
publishes `Idle` (the only remaining variant), which is a real
`Publication::Snapshot` through `apply()`'s normal path — not `reclassify`'s
render-only, never-written-back mechanism the delivery profile's Stale-
renders-as-Idle exemption was built around. No code shape available to this
task closes that collision without also either (a) inventing a new
published value for it, which the contract separately forbids, or (b)
weakening the profile's non-negotiable, which is not this task's call.
**This narrowing does not resolve that collision — it accepts it as a
pre-existing, out-of-scope, documented condition** (see `deferred.md`,
"Stale-residue session can publish as `Idle`", and delivery-profile v4).
The "one shared definition" principle still holds fully: `Category` is
still computed in exactly one place, and the specific non-`Running` badge is
still `reclassify`'s job at render time, matching the whole point of the
round-2/3 redesign — this narrowing only stops short of also making
`attention()` respect that same division for its own publish-time fallback,
which was never necessary to close the actual defect.

**Transport freshness, verified before this contract sealed (2026-09-10)**:
does a publication carrying the renewed basis actually happen on every
accepted event, including an idempotent duplicate (CLAUDE-T9), or only on
semantic change? Checked `machine.rs:632-694`. Publication is keyed on
`event.cause`: `EventCause::ExternalEvent` publishes unconditionally
(`Publication::Snapshot(self.project())`, `machine.rs:678`, regardless of
`outcome.semantic_change`); `EventCause::ExternalObservation` publishes only
if `outcome.semantic_change || freshness_advanced` (`machine.rs:679-684`).
Grepped every call site (`claude/mapper.rs:837`; `opencode/mapper.rs:1359`
for `accept_sse`'s success path, T01's OC-P1 write site): **Claude's entire
event pipeline and opencode's `accept_sse` write site both use
`ExternalEvent`** — publication is unconditional at exactly the sites that
matter for this task (Claude is the only harness producing `Stale`; opencode
resyncs instead). Some other opencode paths (permission/detail-refresh
reconcile) use `ExternalObservation`, but those are not the `last_activity_at`
write site and are outside T01c's scope. **Acceptance item below requires a
test proving this concretely** (the production counterpart to CLAUDE-T9,
which today is proven at machine level only) rather than resting on this
grep.

**Boundaries** — owns: `crates/dashboard/src/snapshot.rs` (the new opaque
liveness-basis type carried on `AttentionState::Running`, still `Serialize`;
no new `AttentionState` variant is required by the user's Stale=Idle
decision). **No `Category`-typed field is added to the published
`SessionSnapshot`/`AttentionState` — this is forbidden, not left to
implementer judgment (advisor ruling, 2026-09-10).** The distinction between
`Category::Stale` and a fabricated `Idle` lives entirely in the shared
function's return value and the tests that exercise it: the shared function
returns `Category`, `reclassify.rs` consumes that return value in production
to decide the demotion, and `attention()` decides through it too — that
satisfies the "one honest definition, both callers use it" requirement
completely, with nothing else needed. A published `Category` field would be
a second materialization of the same judgment (one at publish time, one at
render time) with nothing making them agree — exactly the failure mode this
whole design exists to close, and the fifth instance of it in this codebase
if introduced. `crates/dashboard/src/session_state/machine.rs` (refactor
`category()`'s branches into the one shared pure function; wire `attention()`
to decide through it; construct the opaque basis; remove `category()`/
`Category`'s now-stale `#[allow(dead_code)]`); `crates/dashboard/src/shell/
reclassify.rs` (the second, `MAX_LIFETIME`-driven demotion, calling the same
shared function with the opaque basis + render-frame `now`); `crates/
dashboard/src/mosaic/view.rs`'s `resolve_state` (only if the demotion isn't
fully resolved before reaching this layer — expected not to need a new arm,
since `reclassify` already demotes to `AttentionState::Idle`; confirm, don't
assume); new/extended test code. Must not touch: `crates/dashboard/src/
session_state/publication.rs`, `crates/dashboard/src/session_state/
registry.rs`, `crates/dashboard/src/shell/app.rs`, `mosaic/palette.rs`
(no new visual surface, per the user's decision) — fencing these off is as
much the point of this design as the positive list; `opencode/mapper.rs`,
`claude/mod.rs`, `claude/listener.rs`, `docs/specs/` (M4).

**Enforcement mechanism** — prefer the CLAUDE-T8A compile-time standard over
its text-scan fallback: if the opaque basis type can only be constructed by
the one shared function (private fields, no public constructor elsewhere), a
second implementation of the liveness judgment cannot compile. If that proves
impractical, a whole-crate text-scan guard (T01's CLAUDE-T8A pattern) is
acceptable — state in the gate report which mechanism was actually used, so
the reviewer checks the real one rather than assuming the stronger form.

**Conventions** — `make build && make test && make clippy -- -D warnings &&
make fmt` (repo `CLAUDE.md`; `make fmt`'s pre-existing repo-wide failure is
unrelated to this task — see `decisions.md`/T01b's gate report; a standalone
fix before M4, not this task's problem). "Don't stats-pad." "Core never sees
raw harness wire format" — nothing added here may branch on which harness
produced the event, even though only Claude exercises the `Stale` path today.
Keep `CONTRACT`/`GUARANTEES`/`EXPECTS` blocks in every touched module in
sync.

**Skills to read and apply** — `code-quality`, `writing-unit-tests`.

**Acceptance — done when**
- `category()`'s branch logic exists in exactly one place, called by both
  `SessionState`'s own machine-level property tests and `shell/reclassify.rs`
  — enforced by the mechanism named above, not merely tested where
  convenient.
- `attention()` decides whether to keep publishing `Running` through the
  shared function (v4: narrowed from v3 — see "attention() and Category, v4
  correction" above); the non-`Running` fallback is `attention()`'s
  pre-existing branch logic, unchanged. The resulting `Idle`-for-`Stale`
  publication in the masked-orphan-tool scenario is accepted as a documented
  pre-existing condition, not fixed by this task — `deferred.md` entry and
  delivery-profile v4 exception both present before this contract's gate
  closes.
- A session whose lease has genuinely expired (residue past `MAX_LIFETIME`)
  renders as `Idle` (per the user's Stale=Idle decision) through the real
  `reclassify`→render path, not by calling the shared function directly.
  Internally, this is a `Category::Stale` outcome, not a fabricated `Idle`
  publication — the distinction must exist in code/tests even though the
  two currently render identically (delivery-profile v3's bar: "no expiry
  path can **publish** `Idle`" — the bar governs published state, not this
  render-time, non-published demotion; see the profile's scope clause).
- CLAUDE-SCN1, CLAUDE-SCN2, CLAUDE-T2 (per `spike-properties.md`) each have
  a Rust test exercising the shared function through the real `reclassify`
  path, not just a machine-level unit call. **CLAUDE-INV2's reachable
  branches** (Running↔Stale, Running↔Idle-via-`idle_via_event`) get the same
  through-`reclassify` treatment; its `Unknown` branch stays a machine-level
  test only, with a one-line comment stating why (`Unknown` is unreachable
  at the display layer — see the Unknown section below) rather than silently
  dropped from coverage.
- **Transport-freshness test (required, per the Design section above):** a
  duplicate, semantically-unchanged but accepted event (CLAUDE-T9's own
  scenario) still results in a publication whose carried liveness basis is
  refreshed — the production counterpart to CLAUDE-T9, proven through the
  real `apply()`→publish path, not asserted from the `EventCause` grep alone.
- **Dismissal non-regression (required — proves the redesign's whole
  point):** a dismissed session whose lease expires produces **no** snapshot
  publication and **no** change to `self.live`'s stored value — `reclassify`
  operates only on the per-frame derived copy. Prove `differs_ignoring_
  last_updated` is never even invoked for this case (no publication occurs),
  through the real `shell/app.rs` path. This supersedes T01b's "corrective
  publication differs in `last_updated` alone" shape — T01c's mechanism
  produces no corrective publication at all.
- **R7.2 held, not reopened (required, per advisor ruling — record the
  result):** confirm and record in `decisions.md` that this design does not
  trigger `decisions.md`'s "R7.2 scope" reversal condition — no consumer of
  `differs_ignoring_last_updated` needed to change, because `attention` in
  the *published, stored* snapshot never changes on a synthetic tick under
  this design. This is a recorded result, not a restatement of the design
  intent.
- No new `mosaic::State` variant, no `palette.rs` change (user decision).
- `category()`/`Category`'s `#[allow(dead_code)]` annotations are removed —
  gate report's dead-code section states this explicitly, per the standing
  process fix.
- `CONTRACT`/`GUARANTEES`/`EXPECTS` blocks in every touched module reflect
  the above, including `shell/reclassify.rs`'s module doc (it now performs
  two distinct time-derived demotions, `W`-based and `MAX_LIFETIME`-based —
  document both and why neither publishes).
- `make build && make test && make clippy -- -D warnings` pass repo-wide
  (`make fmt`'s pre-existing gap is not this task's blocker — see
  Conventions).

**Unknown** — confirmed unreachable at the display layer (verified
2026-09-10: `registry.rs`'s `admit`/`admit_with_key` never publish; `project()`
has exactly two call sites, both inside `apply()`'s `EventCause` match —
no session is ever published before its first real event). T01c ships
`Stale` only. M4 documents `Category::Unknown` as a machine-internal value
with no display representation, unobservable by construction, and not a
violation of the "no expiry path may produce `Idle`" bar (it is not expiry).

**Gate** — report-only (refine-loop): touches a shared core type and the
render/dismissal-adjacent path, high criticality (matches T01/T01b's gate
class) — even though the design is now smaller than T01b's, the R7.2
non-regression proof is exactly the kind of claim that needs independent
verification, not self-report.

**Dependencies** — T01b (landed, `f3e0d0a`). Advisor sign-off on v3: granted
2026-09-10. v4 narrowing directed by the advisor's own escalation ruling
2026-09-10, user-approved same day (residual 1's standalone clippy fix;
residual 2 as documented known issue over a new task) — Review Frame below
carries forward unchanged, its Expectations/Depth already anticipated this
exact class of finding ("A second implementation of the liveness judgment is
a correctness finding... Rejected shapes 1 and 2 are correctness findings").
Seal v4 and commit once the standalone publication.rs fix (separate commit)
has landed.

## Review Frame

**Context** — Makes an expired `Running` badge honest by a render-time
demotion in `reclassify.rs`. Nothing new is published; T01b already fixed
screen-presence timing.

**Expectations** — One shared liveness function; `attention()` uses it only
as a `Running` gate (v4). The opaque basis is never destructured by the
shell. No published `Category` field. `NeedsYou` untouched. No synthetic-tick
publication — the accepted `Idle`-for-`Stale` case is settled, not a finding.

**Depth** — A second implementation of the liveness judgment is a correctness
finding, not style. The dismissal proof must show no publication occurs, not
that one was harmless. Transport-freshness must drive the real `apply()`
path. Rejected shapes 1 and 2 are correctness findings.
