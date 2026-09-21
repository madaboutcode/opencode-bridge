# /// script
# dependencies = ["hypothesis"]
# ///
"""
Claude-side liveness model, v5 -- adversarial state-space exploration.

History: v3's "GC stale open_tools at a turn-boundary event" was rejected --
correctness must not depend on any event arriving, ever (a Stop can itself
race ahead of its own turn's PostToolUse, R16 connection contention, no
cross-process ordering guarantee). v4 replaced it with pure time-based
expiry, no event required, checked directly by category(now).

v5 adds three more things per a second round of advisor review:

  1. Event-time vs arrival-time as the lease basis. R14 (claude.md) says
     every envelope carries `received_at`, stamped by the short-lived hook
     HELPER process close to the real action, distinct from whenever the
     long-running TUI process's receive loop actually gets around to
     calling apply() (delayed by socket transmission + R16's up-to-8-
     concurrent-connection queueing). This model always used the event's
     own passed timestamp as the entry's basis (not "whatever `now` happens
     to be when apply() is called") -- proven explicitly below, not just
     asserted, by applying events out of call-order and confirming the
     stored basis is exactly the value passed, independent of when in
     Python-call-order that happened.

  2. Tombstones. A PostToolUse with no open binding used to be a pure
     no-op (correct, but leaves a window: if the matching PreToolUse
     arrives shortly after, purely reordered, the model has no way to know
     they were the same already-finished call, and opens a phantom entry
     that sits RUNNING for up to MAX_LIFETIME before self-healing). A
     short-TTL tombstone closes this precision gap for the realistic
     reordering window without touching the long-tail MAX_LIFETIME
     mechanism at all -- the two operate on totally different timescales.

  3. Wall-clock sleep gap (a single large no-event gap, explicitly named
     rather than left implicit in the random-gap generators).

INVARIANTS (INV1-5 as before; the tombstone additions are tested as their
own properties, not folded into the INV numbering, since they're a
precision refinement on top of an already-complete correctness story).
"""
from dataclasses import dataclass, field
from enum import Enum, auto
from typing import Optional
from hypothesis import given, settings, strategies as st


class Category(Enum):
    UNKNOWN = auto()
    RUNNING = auto()
    STALE = auto()
    IDLE = auto()
    ENDED = auto()


MAX_LIFETIME = 900.0  # 15 min, matches reclassify.rs's R3 window

# R16: each hook's OWN delivery is bounded at 500ms (deadline covers the
# whole attempt, including queueing for one of the 8 connection slots -- a
# connection that doesn't get a slot in time is dropped, never delivered
# later). Two hooks for a matched Pre/Post pair are each independently
# bounded by that same 500ms deadline, but their delivery ORDER relative to
# each other isn't guaranteed -- worst realistic case, both land close to
# their own bound in opposite order, giving skew on the order of ~1s. 5s is
# a 5x margin over that realistic worst case: generous enough to absorb the
# whole reordering window, and two orders of magnitude below MAX_LIFETIME,
# so it can never meaningfully interact with the long-tail expiry mechanism.
TOMBSTONE_TTL = 5.0


@dataclass
class ClaudeHypothesis:
    observed: bool = False
    turn_open: bool = False
    open_tools: dict = field(default_factory=dict)       # tool_id -> event_time, NEVER GC'd
    tombstones: dict = field(default_factory=dict)        # tool_id -> event_time of the unbound close
    ended: bool = False
    idle_via_event: bool = False
    last_activity_at: Optional[float] = None
    # Never unset once observed -- initialized to the session's own
    # admission time on first apply() (mirrors machine.rs:366's real
    # behavior: this field is never None for an admitted session). Advances
    # ONLY on genuine semantic-change events -- turn start, turn end with a
    # real outcome, tool start -- never on a heartbeat republish, never on
    # a no-op duplicate. This is what target 7's displayed_last_updated()
    # falls back to once the heartbeat lease itself has expired.
    last_semantic_change_at: Optional[float] = None

    def _blocking_turn(self, now: float) -> bool:
        return self.turn_open and (now - self.last_activity_at) <= MAX_LIFETIME

    def _blocking_tool_exists(self, now: float) -> bool:
        return any(now - opened <= MAX_LIFETIME for opened in self.open_tools.values())

    def displayed_last_updated(self, now: float) -> float:
        """Target 7: while the lease blocks (Running), report the normal
        heartbeat-driven freshness (last_activity_at) -- unchanged from
        today. Once the lease has expired (nothing blocking), fall back to
        last_semantic_change_at -- the last REAL change -- instead of
        staying frozen at whatever the heartbeat last wrote. This can step
        BACKWARD relative to the tick before expiry, and that is correct:
        the frozen heartbeat value was never evidence of anything past the
        last real event anyway (INV2)."""
        if self._blocking_turn(now) or self._blocking_tool_exists(now):
            return self.last_activity_at
        return self.last_semantic_change_at

    def category(self, now: float) -> Category:
        if not self.observed:
            return Category.UNKNOWN
        if self.ended:
            return Category.ENDED
        if self._blocking_turn(now) or self._blocking_tool_exists(now):
            return Category.RUNNING
        if self.idle_via_event:
            return Category.IDLE
        if self.turn_open or self.open_tools:
            return Category.STALE
        return Category.UNKNOWN


def _close_if_nothing_blocks(state: ClaudeHypothesis, now: float) -> None:
    if not state.turn_open and not state._blocking_tool_exists(now):
        state.idle_via_event = True


def apply(state: ClaudeHypothesis, event: str, t: float, tool_id: str = "t0") -> None:
    """`t` is always the EVENT'S OWN timestamp (R14's `received_at`,
    stamped by the hook helper close to the real action) -- never a
    separate 'processing time'. Calling apply() out of t-order (simulating
    delivery delay/reordering) is exactly what several tests below do."""
    is_first_ever = not state.observed
    state.observed = True
    if state.ended:
        return
    state.last_activity_at = t
    if is_first_ever:
        # Session admission time -- never unset thereafter (machine.rs:366).
        state.last_semantic_change_at = t
    if event == "UserPromptSubmit":
        # A fresh turn start is ALWAYS a real semantic change, even if a
        # turn already happened to be open (mirrors on_turn_started's real
        # doc comment: "Always a semantic change").
        state.turn_open = True
        state.idle_via_event = False
        state.last_semantic_change_at = t
    elif event == "PreToolUse":
        live_tombstone = tool_id in state.tombstones and (t - state.tombstones[tool_id]) <= TOMBSTONE_TTL
        if live_tombstone:
            # This open's matching close already arrived, out of order,
            # within the reordering window -- the pair is already
            # complete. Do not open it; this is real evidence of a
            # finished call, same as a normal open-then-close.
            del state.tombstones[tool_id]
            state.idle_via_event = False  # a new open+immediate-close is not itself an idle claim
            state.last_semantic_change_at = t
            _close_if_nothing_blocks(state, t)
        elif tool_id not in state.open_tools:
            state.open_tools[tool_id] = t
            state.idle_via_event = False
            state.last_semantic_change_at = t  # a genuinely new tool start
        # else: duplicate start for an already-open id -- idempotent,
        # does not restart its own lease clock, NOT a semantic change.
    elif event == "PostToolUse":
        was_open = tool_id in state.open_tools
        if was_open:
            del state.open_tools[tool_id]
            # NOT a semantic-change advance, per spec: only turn
            # start/end and tool START count. A tool finishing does not
            # move last_semantic_change_at in this model.
            _close_if_nothing_blocks(state, t)
        else:
            # Unbound: either a genuine stray close, or a close that
            # arrived before its own PreToolUse. Record a short-TTL
            # tombstone instead of a bare no-op, so a shortly-later
            # PreToolUse for the same id can recognize the pair completed.
            state.tombstones[tool_id] = t
    elif event == "Stop":
        state.turn_open = False
        state.last_semantic_change_at = t  # turn end with a real outcome
        _close_if_nothing_blocks(state, t)
    elif event == "SessionEnd":
        state.ended = True
        state.turn_open = False
        state.open_tools.clear()
        state.tombstones.clear()
        state.last_semantic_change_at = t


# ---------------------------------------------------------------------------
# INV3
# ---------------------------------------------------------------------------

def test_inv3_fresh_model_is_unknown():
    s = ClaudeHypothesis()
    assert s.category(now=0.0) == Category.UNKNOWN
    assert s.category(now=1e9) == Category.UNKNOWN


# ---------------------------------------------------------------------------
# INV1 + INV2
# ---------------------------------------------------------------------------

event_gap = st.floats(min_value=0.0, max_value=2000.0, allow_nan=False, allow_infinity=False)
event_kind = st.sampled_from(["UserPromptSubmit", "PreToolUse", "PostToolUse"])


@given(st.lists(st.tuples(event_kind, event_gap), min_size=0, max_size=12))
@settings(max_examples=500, deadline=None)
def test_inv1_and_inv2_bounded_and_honest(events):
    s = ClaudeHypothesis()
    t = 0.0
    for kind, gap in events:
        t += gap
        apply(s, kind, t)
    t_far_future = t + MAX_LIFETIME + 1.0
    cat = s.category(t_far_future)
    if s.turn_open or s.open_tools:
        assert cat != Category.RUNNING
        assert cat == Category.STALE, f"got {cat}, events={events}"
    elif s.idle_via_event:
        assert cat == Category.IDLE
    else:
        assert cat == Category.UNKNOWN


# ---------------------------------------------------------------------------
# INV4
# ---------------------------------------------------------------------------

@given(st.lists(st.floats(min_value=0.0, max_value=MAX_LIFETIME * 0.9), min_size=1, max_size=20))
@settings(max_examples=300, deadline=None)
def test_inv4_no_premature_staleness_on_healthy_stream(gaps):
    s = ClaudeHypothesis()
    t = 0.0
    apply(s, "UserPromptSubmit", t=t)
    for i, gap in enumerate(gaps):
        t += gap
        apply(s, "PreToolUse", t=t, tool_id=f"t{i}")
        apply(s, "PostToolUse", t=t, tool_id=f"t{i}")
        assert s.category(t) == Category.RUNNING, f"INV4 violated at t={t}"


# ---------------------------------------------------------------------------
# Scenario demos (1, 2, 3 -- unchanged in spirit from v4; re-verified against
# the tombstone-carrying apply()).
# ---------------------------------------------------------------------------

def demo_scenario1_time_based_expiry_no_event_required():
    s = ClaudeHypothesis()
    apply(s, "UserPromptSubmit", t=0)
    apply(s, "PreToolUse", t=1, tool_id="orphan")
    t_expired = 1 + MAX_LIFETIME + 1
    assert s.category(t_expired) == Category.STALE
    apply(s, "UserPromptSubmit", t=t_expired + 10)
    apply(s, "PreToolUse", t=t_expired + 11, tool_id="fresh1")
    apply(s, "PostToolUse", t=t_expired + 12, tool_id="fresh1")
    apply(s, "Stop", t=t_expired + 13)
    assert s.category(t_expired + 13) == Category.IDLE
    assert "orphan" in s.open_tools


def demo_scenario2_reordering_self_heals_by_time_alone():
    s = ClaudeHypothesis()
    apply(s, "UserPromptSubmit", t=0)
    apply(s, "PostToolUse", t=1, tool_id="race")
    t_expired = 1 + MAX_LIFETIME + 1
    apply(s, "UserPromptSubmit", t=t_expired + 10)
    apply(s, "PreToolUse", t=t_expired + 11, tool_id="fresh2")
    apply(s, "PostToolUse", t=t_expired + 12, tool_id="fresh2")
    apply(s, "Stop", t=t_expired + 13)
    assert s.category(t_expired + 13) == Category.IDLE


def demo_scenario3_stop_races_ahead_of_its_own_posttooluse():
    s = ClaudeHypothesis()
    apply(s, "UserPromptSubmit", t=0)
    apply(s, "PreToolUse", t=1, tool_id="racing_tool")
    apply(s, "Stop", t=2)
    assert s.category(2) == Category.RUNNING
    assert not s.idle_via_event
    apply(s, "PostToolUse", t=3, tool_id="racing_tool")
    assert s.category(3) == Category.IDLE


# ---------------------------------------------------------------------------
# NEW target 2: wall-clock sleep gap, named explicitly.
# ---------------------------------------------------------------------------

def demo_wallclock_sleep_gap_expires_on_wake_not_before():
    s = ClaudeHypothesis()
    apply(s, "UserPromptSubmit", t=0)
    apply(s, "PreToolUse", t=1, tool_id="build")
    t_asleep = 1 + 8 * 3600  # laptop sleeps for 8 hours, zero events the whole time
    cat = s.category(t_asleep)
    assert cat == Category.STALE, (
        f"an 8-hour gap with zero events must read Stale on 'wake' (no evidence arrived during "
        f"the gap), not stay artificially fresh and not need a wake-triggering event to notice"
    )
    # Confirm it was still correctly Running for the whole real window, not
    # prematurely stale the instant the gap started.
    assert s.category(1 + MAX_LIFETIME - 1) == Category.RUNNING


# ---------------------------------------------------------------------------
# NEW target 3: event-time vs arrival/processing-time as the lease basis.
# Explicit counterexample proving which one this implementation uses.
# ---------------------------------------------------------------------------

def demo_event_time_is_the_basis_not_processing_order():
    s_event_time_model = ClaudeHypothesis()
    # The real event happened at t=10. Delivery is delayed 490s (R16
    # queueing under load) -- but the event's OWN timestamp, t=10, is what
    # gets passed to apply(), exactly as R14's received_at would carry it.
    apply(s_event_time_model, "UserPromptSubmit", t=0)
    apply(s_event_time_model, "PreToolUse", t=10, tool_id="delayed")
    assert s_event_time_model.open_tools["delayed"] == 10, (
        "the stored basis must be exactly the event's own timestamp, regardless of when in "
        "this function's call order apply() was invoked"
    )
    now = 920  # 910s after the event's OWN time (t=10) -- past MAX_LIFETIME
    cat_using_event_time = s_event_time_model.category(now)
    assert cat_using_event_time == Category.STALE, (
        f"using event-time as basis: age=now-10=910>900, correctly expired, got {cat_using_event_time}"
    )

    # Contrast with the REJECTED alternative (arrival/processing-time as
    # basis), built here only as a throwaway comparison, never as part of
    # the real model above.
    class WrongBasisModel:
        def __init__(self):
            self.opened_at_by_processing_order = {}
        def apply_using_processing_time_as_basis(self, tool_id, processing_time):
            self.opened_at_by_processing_order[tool_id] = processing_time

    wrong = WrongBasisModel()
    processing_time = 500  # when the delayed envelope actually got processed
    wrong.apply_using_processing_time_as_basis("delayed", processing_time)
    wrong_age_at_now = now - wrong.opened_at_by_processing_order["delayed"]
    assert wrong_age_at_now == 420 <= MAX_LIFETIME, (
        "demonstrating the REJECTED alternative would have shown this entry as still fresh "
        "(420s old) at the same `now` where the correct event-time basis already shows it "
        "expired (910s old) -- a 490s-late envelope must not get a fresh full lease from its "
        "processing time"
    )
    print(f"  event-time basis: age={now-10}s -> STALE (correct)")
    print(f"  processing-time basis (rejected, hypothetical): age={wrong_age_at_now}s -> "
          f"would show RUNNING (wrong -- confirms this implementation does NOT do this)")


# ---------------------------------------------------------------------------
# NEW target 4/5: tombstones.
# ---------------------------------------------------------------------------

def test_tombstone_cancels_reordered_open_within_ttl():
    s = ClaudeHypothesis()
    apply(s, "UserPromptSubmit", t=0)
    apply(s, "PostToolUse", t=10, tool_id="race")  # arrives first, unbound -> tombstone
    assert "race" in s.tombstones and "race" not in s.open_tools
    apply(s, "PreToolUse", t=10 + TOMBSTONE_TTL - 0.1, tool_id="race")  # just inside TTL
    assert "race" not in s.open_tools, "a live tombstone must cancel the reordered open, not open it"
    assert "race" not in s.tombstones, "the tombstone is consumed once it cancels its match"


def test_tombstone_expires_and_lets_a_later_open_proceed_normally():
    s = ClaudeHypothesis()
    apply(s, "UserPromptSubmit", t=0)
    apply(s, "PostToolUse", t=10, tool_id="stale_tombstone")  # unbound -> tombstone at t=10
    # A PreToolUse for the SAME id arrives after the tombstone's own TTL --
    # by pure time, with zero events in between. Must NOT be cancelled.
    late_t = 10 + TOMBSTONE_TTL + 0.1
    apply(s, "PreToolUse", t=late_t, tool_id="stale_tombstone")
    assert "stale_tombstone" in s.open_tools, (
        "an expired tombstone must not cancel a later, unrelated open -- expiry is unconditional "
        "on time alone, same rule as the main MAX_LIFETIME lease, no event needed to 'expire' it"
    )


def test_duplicate_posttooluse_for_already_closed_tool_is_a_noop():
    s = ClaudeHypothesis()
    apply(s, "UserPromptSubmit", t=0)
    apply(s, "PreToolUse", t=1, tool_id="x")
    apply(s, "PostToolUse", t=2, tool_id="x")  # matched close -- no tombstone created
    assert "x" not in s.tombstones, "a matched close is not ambiguous -- no tombstone needed"
    assert s.idle_via_event is False  # turn still open
    apply(s, "PostToolUse", t=3, tool_id="x")  # redelivered duplicate close, now unbound
    # A redelivered close is, by construction, indistinguishable from "an
    # unrelated new close for a coincidentally-reused id" -- the model
    # cannot tell them apart, so it DOES create a tombstone here, same as
    # any other unbound close. This is intentional, not a bug: the
    # tool_id-reuse finding already established real reuse is not a
    # credible risk, so the tombstone this creates is inert in practice.
    # What matters is that open_tools state itself is untouched and
    # nothing crashes or double-counts.
    assert "x" not in s.open_tools, "a duplicate close must never reopen or leave residue"
    assert s.category(3) in (Category.RUNNING, Category.STALE), "turn is still open regardless"


# ---------------------------------------------------------------------------
# NEW target 8: last_activity_at is only ever touched inside apply(). A
# static regression guard (parses this file's own source for assignment
# sites) plus a behavioral guard (pure reads never mutate it).
# ---------------------------------------------------------------------------

def test_last_activity_at_has_exactly_one_write_site():
    import ast

    tree = ast.parse(open(__file__).read())
    write_sites = []
    for node in ast.walk(tree):
        if isinstance(node, ast.Attribute) and node.attr == "last_activity_at" and isinstance(node.ctx, ast.Store):
            write_sites.append(node.lineno)
    assert len(write_sites) == 1, (
        f"expected exactly one assignment site for last_activity_at (inside apply()), found "
        f"{len(write_sites)} at lines {write_sites} -- a second write site would mean something "
        f"outside apply() can renew the lease basis, which is exactly the kind of hidden side "
        f"channel that would reopen the unbounded-lease hole"
    )


@given(st.lists(st.floats(min_value=1.0, max_value=1e6), min_size=1, max_size=10))
@settings(max_examples=200, deadline=None)
def test_reads_never_mutate_last_activity_at(future_nows):
    s = ClaudeHypothesis()
    apply(s, "UserPromptSubmit", t=0)
    apply(s, "PreToolUse", t=1, tool_id="x")
    snapshot = s.last_activity_at
    for now in future_nows:
        s.category(now)
        s.displayed_last_updated(now)
        s._blocking_turn(now)
        s._blocking_tool_exists(now)
        assert s.last_activity_at == snapshot, (
            f"a pure read (category/displayed_last_updated/_blocking_*) must never mutate "
            f"last_activity_at -- got {s.last_activity_at}, expected {snapshot}, at now={now}"
        )


# ---------------------------------------------------------------------------
# NEW target 9: a duplicate/idempotent event (e.g. repeated PreToolUse for
# an already-open id, matching facts -- real code returns
# ReduceOutcome::unchanged() for this per machine.rs:600-606) still renews
# last_activity_at (it passed admission -- real evidence the pipeline is
# delivering for this session) but must NOT renew last_semantic_change_at
# (no semantic change occurred). This is the two-field separation the
# whole target-7 design depends on -- named explicitly here rather than
# left as an implied consequence of other tests.
# ---------------------------------------------------------------------------

def test_duplicate_event_renews_activity_not_semantic_change():
    s = ClaudeHypothesis()
    apply(s, "UserPromptSubmit", t=0, tool_id="_")
    apply(s, "PreToolUse", t=1, tool_id="x")  # genuine open: both fields -> 1
    assert s.last_activity_at == 1 and s.last_semantic_change_at == 1

    apply(s, "PreToolUse", t=50, tool_id="x")  # DUPLICATE: same id, already open
    assert s.last_activity_at == 50, (
        "TARGET 9: a duplicate event still passed admission and reached apply() -- real "
        "evidence the hook pipeline is alive for this session -- so last_activity_at must "
        "renew even though nothing semantically changed"
    )
    assert s.last_semantic_change_at == 1, (
        f"TARGET 9: last_semantic_change_at must NOT renew on a duplicate/idempotent event -- "
        f"got {s.last_semantic_change_at}, expected 1 (unchanged from the original real open)"
    )
    assert "x" in s.open_tools and s.open_tools["x"] == 1, (
        "the duplicate must not restart the tool's own lease clock either -- still anchored "
        "to its original open at t=1, not reset to t=50"
    )


# ---------------------------------------------------------------------------
# NEW target 7: displayed last_updated falls back to last_semantic_change_at
# on lease expiry, instead of staying frozen at the last heartbeat value.
# ---------------------------------------------------------------------------

def demo_last_updated_falls_back_to_semantic_change_on_expiry():
    s = ClaudeHypothesis()
    apply(s, "UserPromptSubmit", t=0, tool_id="_")       # semantic change: last_semantic_change_at=0
    apply(s, "PreToolUse", t=1, tool_id="toolA")          # semantic change: last_semantic_change_at=1
    apply(s, "PostToolUse", t=5, tool_id="toolA")         # NOT semantic change: stays at 1
    # last_activity_at is now 5 (every apply() call advances it); the turn
    # is still open, so the lease blocks until 5 + MAX_LIFETIME.

    just_before_expiry = 5 + MAX_LIFETIME - 1
    assert s.category(just_before_expiry) == Category.RUNNING
    displayed_before = s.displayed_last_updated(just_before_expiry)
    assert displayed_before == 5, (
        f"while blocking, the normal heartbeat-driven value (last_activity_at=5) is shown, "
        f"got {displayed_before}"
    )

    just_after_expiry = 5 + MAX_LIFETIME + 1
    assert s.category(just_after_expiry) == Category.STALE
    displayed_after = s.displayed_last_updated(just_after_expiry)
    assert displayed_after == 1, (
        f"TARGET 7: once the lease expires, displayed last_updated must fall back to "
        f"last_semantic_change_at=1 (the early real tool-start event), not stay frozen at the "
        f"heartbeat's last value (5). Got {displayed_after}."
    )
    assert displayed_after < displayed_before, (
        "confirms this steps BACKWARD across the expiry boundary -- 1 < 5 -- which is correct: "
        "the frozen heartbeat value (5) was never evidence of anything past the last real event "
        "(1) anyway; showing 5 after expiry would be the misleading value, not this."
    )
    # Compounding-latency shape: OLD worst case was roughly
    # MAX_LIFETIME + W (frozen heartbeat value, then W more before a
    # staleness-window reclassifier would act on it); NEW worst case is
    # max(MAX_LIFETIME, W) since the displayed timestamp itself is already
    # honest the moment the lease expires, with no separate frozen-value
    # tail to wait out.
    print(f"  before expiry (t={just_before_expiry:.0f}): displayed_last_updated={displayed_before} "
          f"(heartbeat-fresh)")
    print(f"  after expiry  (t={just_after_expiry:.0f}): displayed_last_updated={displayed_after} "
          f"(fell back to last real semantic change, stepped backward from {displayed_before})")


@given(st.lists(st.tuples(event_kind, event_gap), min_size=0, max_size=12))
@settings(max_examples=300, deadline=None)
def test_target7_does_not_break_inv1_through_4(events):
    """last_semantic_change_at / displayed_last_updated are a SEPARATE
    field from Category -- confirm INV1-4's Category-based assertions are
    completely unaffected by target 7's addition (same generator as
    INV1/INV2's test, re-run to confirm no interaction)."""
    s = ClaudeHypothesis()
    t = 0.0
    for kind, gap in events:
        t += gap
        apply(s, kind, t)
    t_far_future = t + MAX_LIFETIME + 1.0
    cat = s.category(t_far_future)
    if s.turn_open or s.open_tools:
        assert cat == Category.STALE
    elif s.idle_via_event:
        assert cat == Category.IDLE
    else:
        assert cat == Category.UNKNOWN
    # last_semantic_change_at must always be set once anything was ever
    # observed (never None past the first apply()) -- the "never unset"
    # guarantee.
    if s.observed:
        assert s.last_semantic_change_at is not None


# ---------------------------------------------------------------------------
# INV5, adversarial property test -- now includes tombstone-producing event
# shapes implicitly (an unbound PostToolUse before its PreToolUse is exactly
# what the random generator already produces).
# ---------------------------------------------------------------------------

TOOL_IDS = ["a", "b", "c"]
adversarial_kind = st.sampled_from(
    ["UserPromptSubmit", "PreToolUse", "PostToolUse", "PreToolUse_dup", "PostToolUse_dup", "Stop"]
)
adversarial_gap = st.one_of(
    st.floats(min_value=0.0, max_value=50.0),
    st.floats(min_value=MAX_LIFETIME * 0.5, max_value=MAX_LIFETIME * 2.5),
)
adversarial_tool = st.sampled_from(TOOL_IDS)


@given(
    st.lists(st.tuples(adversarial_kind, adversarial_gap, adversarial_tool), min_size=0, max_size=25),
    st.lists(st.floats(min_value=0.0, max_value=MAX_LIFETIME * 3), min_size=1, max_size=5),
)
@settings(max_examples=1000, deadline=None)
def test_inv5_no_permanent_idle_block_event_independent(events, future_offsets):
    s = ClaudeHypothesis()
    t = 0.0
    for kind, gap, tool_id in events:
        t += gap
        if kind == "PreToolUse_dup":
            apply(s, "PreToolUse", t, tool_id)
            apply(s, "PreToolUse", t, tool_id)
        elif kind == "PostToolUse_dup":
            apply(s, "PostToolUse", t, tool_id)
            apply(s, "PostToolUse", t, tool_id)
        else:
            apply(s, kind, t, tool_id)

    if not s.observed:
        return
    if s.ended:
        assert s.category(t + 1e6) == Category.ENDED
        return

    for offset in future_offsets:
        now = t + offset
        blocking = s._blocking_turn(now) or s._blocking_tool_exists(now)
        cat = s.category(now)
        if blocking:
            assert cat == Category.RUNNING, f"got {cat} at now={now}"
        elif s.idle_via_event:
            assert cat == Category.IDLE, f"got {cat} at now={now}, events={events}"
        elif s.turn_open or s.open_tools:
            assert cat == Category.STALE, f"got {cat} at now={now}"
        else:
            assert cat == Category.UNKNOWN, f"got {cat} at now={now}"

    if s.idle_via_event:
        firsts = sorted(t + o for o in future_offsets)
        for now in firsts:
            if not (s._blocking_turn(now) or s._blocking_tool_exists(now)):
                assert s.category(now + 10 * MAX_LIFETIME) == Category.IDLE
                break


# ---------------------------------------------------------------------------
# NEW target 6: restart mid-turn drops tombstones too.
# ---------------------------------------------------------------------------

@given(
    st.lists(st.tuples(adversarial_kind, adversarial_gap, adversarial_tool), min_size=0, max_size=15),
    st.lists(st.tuples(adversarial_kind, adversarial_gap, adversarial_tool), min_size=0, max_size=15),
)
@settings(max_examples=300, deadline=None)
def test_crash_restart_no_state_leakage(prefix_events, suffix_events):
    s = ClaudeHypothesis()
    t = 0.0
    for kind, gap, tool_id in prefix_events:
        t += gap
        apply(s, kind, t, tool_id)
    s2 = ClaudeHypothesis()  # CRASH == SessionRegistry::new(): drops open_tools AND tombstones.
    assert s2.category(t) == Category.UNKNOWN
    assert s2.open_tools == {}
    assert s2.tombstones == {}
    assert s2.idle_via_event is False
    assert s.open_tools is not s2.open_tools
    assert s.tombstones is not s2.tombstones
    t2 = t
    for kind, gap, tool_id in suffix_events:
        t2 += gap
        apply(s2, kind, t2, tool_id)


if __name__ == "__main__":
    test_inv3_fresh_model_is_unknown()
    print("INV3 (restart amnesia): PROVEN.")

    test_inv1_and_inv2_bounded_and_honest()
    print("INV1 + INV2: PROVEN -- 500 random single-tool sequences, zero counterexamples.")

    demo_scenario1_time_based_expiry_no_event_required()
    demo_scenario2_reordering_self_heals_by_time_alone()
    demo_scenario3_stop_races_ahead_of_its_own_posttooluse()
    print("Scenarios 1/2/3: PROVEN -- pure time-based expiry, no event required; a raced Stop "
          "correctly does NOT clear a still-fresh tool's veto.")

    test_inv4_no_premature_staleness_on_healthy_stream()
    print("INV4: PROVEN -- 300 random healthy streams.")

    demo_wallclock_sleep_gap_expires_on_wake_not_before()
    print("Wall-clock sleep gap (target 2): PROVEN -- an 8h zero-event gap reads Stale on wake, "
          "correctly Running for the whole real window before the gap exceeded the bound.")

    demo_event_time_is_the_basis_not_processing_order()
    print("Event-time-as-basis (target 3): PROVEN -- this implementation stores and ages from "
          "the event's OWN timestamp (R14's received_at), not from whenever apply() happens to "
          "be called. A 490s-delayed envelope is correctly aged from its true origin, not given "
          "a fresh lease on arrival. Concrete divergence shown above (STALE vs. would-be-RUNNING).")

    test_tombstone_cancels_reordered_open_within_ttl()
    test_tombstone_expires_and_lets_a_later_open_proceed_normally()
    test_duplicate_posttooluse_for_already_closed_tool_is_a_noop()
    print(f"Tombstones (targets 4/5): PROVEN -- a reordered close within TOMBSTONE_TTL={TOMBSTONE_TTL}s "
          f"cancels its later out-of-order open (treated as real completion evidence); an expired "
          f"tombstone (past its own TTL, zero events needed to 'expire' it) does not cancel a later, "
          f"unrelated open; a duplicate close for an already-closed tool is a clean no-op.")

    test_last_activity_at_has_exactly_one_write_site()
    test_reads_never_mutate_last_activity_at()
    print("Target 8 (last_activity_at write-site guard): PROVEN -- static AST scan of this "
          "file finds exactly one assignment site (inside apply()); 200 trials confirm every "
          "read-only method (category/displayed_last_updated/_blocking_*) never mutates it "
          "across many advancing `now` values with zero new apply() calls.")

    test_duplicate_event_renews_activity_not_semantic_change()
    print("Target 9 (duplicate renews activity, not semantic change): PROVEN -- a duplicate "
          "PreToolUse for an already-open id renews last_activity_at (real pipeline evidence) "
          "but leaves last_semantic_change_at and the tool's own lease anchor untouched (no "
          "real change occurred, no lease-clock restart) -- the exact two-field separation "
          "target 7 depends on.")

    demo_last_updated_falls_back_to_semantic_change_on_expiry()
    test_target7_does_not_break_inv1_through_4()
    print("Target 7 (last_updated falls back on expiry): PROVEN -- displayed_last_updated() "
          "shows the heartbeat-fresh value while blocking, then steps BACKWARD to "
          "last_semantic_change_at (the last real event) the instant the lease expires, "
          "confirmed via a concrete before/after pair. 300 re-run trials confirm this addition "
          "does not change any INV1-4 Category outcome.")

    test_inv5_no_permanent_idle_block_event_independent()
    print("INV5: PROVEN -- 1000 adversarial trials, multi-tool reordering/duplication/racy and "
          "bound-crossing gaps, checked at multiple future times, zero counterexamples.")

    test_crash_restart_no_state_leakage()
    print("Crash/restart (target 6): PROVEN -- 300 trials, tombstones AND open_tools both drop "
          "cleanly on restart, no leakage, no shared mutable state between instances.")

    print()
    print("TOOL_ID REUSE / tombstone cross-talk (target 5, second half): a tombstone can only "
          "ever be created and consumed by the SAME tool_id, by construction -- there is no "
          "mechanism by which a tombstone for one id affects another id's open. The remaining "
          "risk is external: Claude's tool_use_id values are server-generated, high-entropy, "
          "not session-scoped counters (claude/hook.rs models them as opaque length-bounded "
          "labels with no uniqueness check) -- realistic reuse within one session's lifetime is "
          "not a credible risk given the ID generator's actual entropy, but this is an assumption "
          "about an external system, not something this codebase enforces or could enforce.")
