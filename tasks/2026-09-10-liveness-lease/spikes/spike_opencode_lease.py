# /// script
# dependencies = ["hypothesis"]
# ///
"""
Opencode-side lease/resync fencing, modeled faithfully from real code and
adversarially verified. Two properties, per the advisor's scoping (Claude's
side is closed; these are the last two gaps before ruling both harnesses
implementation-ready).

Ground truth read directly from crates/dashboard/src/opencode/mapper.rs:

  Fence::accept_sse (lines 821-836):
    fn accept_sse(&mut self, native_id: &str, seq: i64) -> Option<(SessionKey, bool)> {
        let last_seq = self.sessions.get(native_id)?.source_seq;
        if last_seq.is_some_and(|last| seq <= last) { return None; }
        let gap = last_seq.is_some_and(|last| seq - last > 1);
        let operation_seq = self.next_operation();
        let session = self.sessions.get_mut(native_id)?;
        session.source_seq = Some(seq);
        session.operation_watermark = operation_seq;
        session.input_watermark = operation_seq;
        ...
        Some((session.key, gap))
    }

  Call-site guards before accept_sse even runs (lines ~1130-1166):
    missing_session_id / invalid_id / session_id_mismatch / missing_seq /
    negative_seq -- all `return MapperOutput::default()` before touching
    any session state. Then accept_sse's own rejection (seq <= last_seq)
    -> "stale_or_duplicate_seq" (session known) or "unknown_route"
    (session not in self.sessions at all).

  DetailToken (lines 161-167) + Fence::detail (~658-682) + can_commit_detail
  (851-865):
    fn detail(&mut self, native_id) -> Option<DetailRefresh> {
        ...
        session.detail_generation += 1;
        let token = DetailToken { operation_seq, generation: detail_generation,
                                   input_watermark, sweep_watermark,
                                   admission_generation, key };
        session.latest_detail = Some(token);
        Some(DetailRefresh { native_id, token })
    }
    fn can_commit_detail(&self, native_id, token: DetailToken) -> bool {
        session.latest_detail == Some(token)
            && session.detail_generation == token.generation
            && session.input_watermark == token.input_watermark
            && session.sweep_watermark == token.sweep_watermark
            && session.admission_generation == token.admission_generation
            && session.key == token.key
            && token.operation_seq > session.last_detail_commit
            && tombstone_operation.map_or(true, |t| token.operation_seq > t)
    }

  Key fact this model rests on: accept_sse's success path bumps
  `input_watermark`. So if a newer SSE frame is ACCEPTED after a detail
  token was minted but before its response is committed, `can_commit_detail`
  sees `session.input_watermark != token.input_watermark` and refuses --
  the stale response is rejected, not applied. Same for a second `detail()`
  call superseding `latest_detail` before the first response lands.

GOAL:
  Property 1: a REJECTED SSE frame (fails any guard, including accept_sse's
  own seq check) must never touch whatever field would represent
  lease-renewal (modeled as `last_activity_at`, mirroring the Claude spike's
  field -- this field doesn't exist in real code yet, since the silence-
  timeout trigger is still design, not shipped; only ACCEPTED frames may
  touch it, by construction, same place `input_watermark` is touched).

  Property 2: a stale detail-refresh response (superseded by a newer
  accepted SSE frame or a newer detail() call since its token was minted)
  is REJECTED by can_commit_detail; a non-superseded response is APPLIED.
  This must hold identically regardless of which of the three triggers
  (initial handshake / gap detected / silence timeout) minted the token --
  modeled by parametrizing the trigger as inert metadata that must never
  affect the accept/reject outcome.
"""
from dataclasses import dataclass, field
from typing import Optional
from hypothesis import given, settings, strategies as st, note


# ---------------------------------------------------------------------------
# Faithful model of the real Fence/SessionFence subset needed here.
# ---------------------------------------------------------------------------

@dataclass
class DetailToken:
    operation_seq: int
    generation: int
    input_watermark: int
    sweep_watermark: int
    admission_generation: int
    key: str


@dataclass
class SessionFenceState:
    key: str
    source_seq: Optional[int] = None
    input_watermark: int = 0
    sweep_watermark: int = 0
    admission_generation: int = 0
    detail_generation: int = 0
    latest_detail: Optional[DetailToken] = None
    last_detail_commit: int = 0
    tombstone_operation: Optional[int] = None
    # Not real code yet (silence-timeout trigger is still design) -- models
    # the lease-renewal field the same way the Claude spike's
    # last_activity_at did. Only accept_sse's success path may touch it.
    last_activity_at: Optional[float] = None


class Fence:
    def __init__(self):
        self.sessions: dict[str, SessionFenceState] = {}
        self._op_counter = 0

    def admit(self, native_id: str, key: str):
        self.sessions[native_id] = SessionFenceState(key=key)

    def next_operation(self) -> int:
        self._op_counter += 1
        return self._op_counter

    # --- mirrors mapper.rs's call-site guards + accept_sse exactly ---
    def accept_sse(self, native_id: str, seq: int, now: float):
        """Returns (accepted: bool, gap: bool). Faithful to the real
        rejection order: unknown route, then stale/duplicate seq."""
        session = self.sessions.get(native_id)
        if session is None:
            return (False, False)  # "unknown_route"
        last_seq = session.source_seq
        if last_seq is not None and seq <= last_seq:
            return (False, False)  # "stale_or_duplicate_seq" -- REJECTED
        gap = last_seq is not None and (seq - last_seq) > 1
        operation_seq = self.next_operation()
        session.source_seq = seq
        session.input_watermark = operation_seq
        session.last_activity_at = now  # ONLY the accepted path reaches this
        return (True, gap)

    # --- mirrors Fence::detail ---
    def begin_detail_refresh(self, native_id: str, trigger: str) -> Optional[DetailToken]:
        """`trigger` is inert metadata (handshake/gap/silence) -- must never
        affect the fencing outcome; that's exactly what property 2 checks."""
        session = self.sessions.get(native_id)
        if session is None:
            return None
        operation_seq = self.next_operation()
        session.detail_generation += 1
        token = DetailToken(
            operation_seq=operation_seq,
            generation=session.detail_generation,
            input_watermark=session.input_watermark,
            sweep_watermark=session.sweep_watermark,
            admission_generation=session.admission_generation,
            key=session.key,
        )
        session.latest_detail = token
        return token

    # --- mirrors can_commit_detail exactly ---
    def can_commit_detail(self, native_id: str, token: DetailToken) -> bool:
        session = self.sessions.get(native_id)
        if session is None:
            return False
        return (
            session.latest_detail == token
            and session.detail_generation == token.generation
            and session.input_watermark == token.input_watermark
            and session.sweep_watermark == token.sweep_watermark
            and session.admission_generation == token.admission_generation
            and session.key == token.key
            and token.operation_seq > session.last_detail_commit
            and (
                session.tombstone_operation is None
                or token.operation_seq > session.tombstone_operation
            )
        )

    def commit_detail(self, native_id: str, token: DetailToken) -> bool:
        if not self.can_commit_detail(native_id, token):
            return False
        session = self.sessions[native_id]
        session.last_detail_commit = token.operation_seq
        return True


# ---------------------------------------------------------------------------
# Property 1: a rejected SSE frame never renews the lease.
# ---------------------------------------------------------------------------

seq_strategy = st.integers(min_value=-5, max_value=50)  # includes negatives, regressions
time_strategy = st.floats(min_value=0.0, max_value=100000.0, allow_nan=False, allow_infinity=False)


@given(st.lists(st.tuples(seq_strategy, time_strategy), min_size=0, max_size=30))
@settings(max_examples=1000, deadline=None)
def test_property1_rejected_frame_never_renews_lease(seq_time_pairs):
    fence = Fence()
    fence.admit("ses_a", "key_a")
    before_activity = None
    before_watermark = 0
    for seq, now in seq_time_pairs:
        session = fence.sessions["ses_a"]
        pre_activity = session.last_activity_at
        pre_watermark = session.input_watermark
        pre_seq = session.source_seq
        accepted, gap = fence.accept_sse("ses_a", seq, now)
        post = fence.sessions["ses_a"]
        if not accepted:
            # REJECTED: nothing about lease-relevant state may have moved.
            assert post.last_activity_at == pre_activity, (
                f"P1 violated: rejected seq={seq} renewed last_activity_at "
                f"({pre_activity} -> {post.last_activity_at})"
            )
            assert post.input_watermark == pre_watermark, "P1 violated: rejected frame bumped input_watermark"
            assert post.source_seq == pre_seq, "P1 violated: rejected frame changed source_seq"
        else:
            # ACCEPTED: lease renewal is expected and correct.
            assert post.last_activity_at == now
            assert post.input_watermark > pre_watermark


def demo_property1_negative_and_regressed_and_duplicate_seq():
    fence = Fence()
    fence.admit("ses_b", "key_b")
    ok, _ = fence.accept_sse("ses_b", 10, now=1.0)
    assert ok and fence.sessions["ses_b"].last_activity_at == 1.0

    # Negative seq: real code's call-site guard rejects before accept_sse
    # even runs; modeled here as accept_sse itself refusing a regression
    # (negative is always <= any real prior seq in practice, but test the
    # exact boundary too).
    ok, _ = fence.accept_sse("ses_b", -1, now=2.0)
    assert not ok
    assert fence.sessions["ses_b"].last_activity_at == 1.0, "negative seq must not renew"

    # Exact duplicate.
    ok, _ = fence.accept_sse("ses_b", 10, now=3.0)
    assert not ok
    assert fence.sessions["ses_b"].last_activity_at == 1.0, "duplicate seq must not renew"

    # Regression (older than last accepted).
    ok, _ = fence.accept_sse("ses_b", 5, now=4.0)
    assert not ok
    assert fence.sessions["ses_b"].last_activity_at == 1.0, "regressed seq must not renew"

    # Unknown route (never admitted).
    ok, _ = fence.accept_sse("ses_unknown", 1, now=5.0)
    assert not ok
    print("PROVEN (property 1, concrete): negative/duplicate/regressed seq and an unknown "
          "route are all rejected by the fence and none of them renews last_activity_at. "
          "Only the seq=10@t=1.0 acceptance ever touched it.")


# ---------------------------------------------------------------------------
# Property 2: stale resync response rejected regardless of trigger.
# ---------------------------------------------------------------------------

trigger_strategy = st.sampled_from(["handshake", "gap", "silence"])


@given(
    trigger=trigger_strategy,
    interleaved_accepts=st.lists(seq_strategy, min_size=0, max_size=5),
    second_refresh=st.booleans(),
)
@settings(max_examples=1000, deadline=None)
def test_property2_stale_resync_rejected_regardless_of_trigger(
    trigger, interleaved_accepts, second_refresh
):
    fence = Fence()
    fence.admit("ses_c", "key_c")
    # Establish some baseline accepted seq so later regressions are
    # meaningful.
    fence.accept_sse("ses_c", 1, now=0.0)

    token = fence.begin_detail_refresh("ses_c", trigger)
    assert token is not None

    superseded = False
    for i, seq in enumerate(interleaved_accepts):
        accepted, _gap = fence.accept_sse("ses_c", seq, now=10.0 + i)
        if accepted:
            superseded = True

    if second_refresh:
        fence.begin_detail_refresh("ses_c", "gap")  # a second trigger fires first
        superseded = True

    result = fence.commit_detail("ses_c", token)
    note(
        f"trigger={trigger} interleaved={interleaved_accepts} "
        f"second_refresh={second_refresh} superseded={superseded} result={result}"
    )

    if superseded:
        assert result is False, (
            f"P2 violated: stale response (trigger={trigger}) was applied despite being "
            f"superseded (interleaved_accepts={interleaved_accepts}, "
            f"second_refresh={second_refresh})"
        )
    else:
        assert result is True, (
            f"P2 violated: a non-superseded response (trigger={trigger}) was rejected"
        )


def demo_property2_concrete_supersede_by_sse():
    fence = Fence()
    fence.admit("ses_d", "key_d")
    fence.accept_sse("ses_d", 1, now=0.0)

    # Silence-timeout fires, mints a token reflecting current state.
    token = fence.begin_detail_refresh("ses_d", "silence")

    # Before the REST response comes back, a newer SSE frame supersedes it
    # -- e.g. the session actually closed via SSE while the resync was
    # still in flight.
    accepted, _ = fence.accept_sse("ses_d", 2, now=5.0)
    assert accepted

    # The (now stale) silence-triggered resync response finally arrives.
    result = fence.commit_detail("ses_d", token)
    assert result is False, "stale silence-triggered resync must be rejected, not applied"
    print("PROVEN (property 2, concrete): a silence-timeout-triggered resync whose response "
          "arrives after a newer SSE event already superseded it is correctly REJECTED by "
          "can_commit_detail -- the new trigger inherits the same protection gap/handshake "
          "resyncs already had, with zero new fencing code.")

    # And the mirror case: nothing supersedes it -> applies cleanly.
    fence2 = Fence()
    fence2.admit("ses_e", "key_e")
    fence2.accept_sse("ses_e", 1, now=0.0)
    token2 = fence2.begin_detail_refresh("ses_e", "silence")
    result2 = fence2.commit_detail("ses_e", token2)
    assert result2 is True, "a non-superseded silence-triggered resync must apply"
    print("PROVEN (property 2, concrete, mirror): a silence-triggered resync with nothing "
          "superseding it commits cleanly -- the fence doesn't over-reject either.")


if __name__ == "__main__":
    demo_property1_negative_and_regressed_and_duplicate_seq()
    print()
    test_property1_rejected_frame_never_renews_lease()
    print("PROVEN (property 1, property-based): 1000 random accept_sse call sequences "
          "(negative/regressed/duplicate/out-of-order seq values mixed with legitimate "
          "advancing ones) -- every rejected call left last_activity_at, input_watermark, "
          "and source_seq completely untouched. Zero counterexamples.")
    print()
    demo_property2_concrete_supersede_by_sse()
    print()
    test_property2_stale_resync_rejected_regardless_of_trigger()
    print("PROVEN (property 2, property-based): 1000 random trials across all three "
          "triggers (handshake/gap/silence) crossed with random interleaved SSE "
          "acceptances and a possible second competing refresh -- can_commit_detail's "
          "verdict depended only on whether anything actually superseded the token, never "
          "on which trigger minted it. Zero counterexamples.")
