//! Snapshot construction and the reconcile sweep's diff logic —
//! `docs/specs/dashboard/client.md` R4 (mechanism) and R1.7 (staleness
//! mechanism: the "gone" tombstone). Deliberately kept synchronous and free
//! of any `Client`/network dependency: the async glue in `mod.rs` fetches
//! data and calls into this file, so the diff/build logic itself (AC6, AC7)
//! is testable with plain fixture data and no mock server.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use opencode_client::{Message, SessionInfo};

use crate::project_identity::ProjectIdentityCache;
use crate::snapshot::{
    AttentionState, NeedsKind, ProjectId, SessionId, SessionSnapshot, Timestamp,
};

use crate::text::looks_like_question;

use super::session_state::TrackedSession;
use super::KIND;

fn latest_user_text(messages: &[Message]) -> Option<String> {
    messages
        .iter()
        .filter(|m| m.kind == "user")
        .max_by_key(|m| m.time.created)
        .map(|m| {
            m.content
                .iter()
                .filter(|p| p.kind == "text")
                .filter_map(|p| p.text.as_deref())
                .collect::<Vec<_>>()
                .join("")
        })
}

/// SPEC.md §5's established running rule (`crates/opencode-bridge/src/
/// tools.rs`, "running = outcome absent OR time.idle older than
/// time.updated"), reused rather than re-derived — it's already the
/// correctness-verified definition this codebase uses for "is a turn in
/// progress," and R4 gives the opencode adapter no reason to define a
/// second one.
pub(crate) fn is_running(info: &SessionInfo) -> bool {
    info.outcome.is_none()
        || info
            .time
            .idle
            .map(|idle| idle < info.time.updated)
            .unwrap_or(true)
}

fn resolve_project_id<R: crate::project_identity::DirResolver>(
    project_cache: &mut ProjectIdentityCache<R>,
    session_id: &SessionId,
    info: &SessionInfo,
) -> ProjectId {
    let dir = info
        .location
        .as_ref()
        .map(|l| l.directory.as_str())
        .unwrap_or("");
    match project_cache.resolve(session_id, Path::new(dir)) {
        Ok(id) => id,
        Err(_e) => {
            // FALLBACK-OK: resolution requires the directory to exist
            // (`std::fs::canonicalize` errors otherwise) and spawns `git`,
            // either of which can fail for a session whose directory
            // vanished or is momentarily unreadable. Crashing the whole
            // adapter — and every other tracked session with it — over one
            // session's bad directory would violate the release bar's
            // "other sessions must render correctly" concern far worse
            // than showing this one session under a degraded, uncanonical
            // project identity until its directory (or the resolver) is
            // healthy again.
            ProjectId::from_uncanonicalized(Path::new(dir))
        }
    }
}

/// Builds one session's snapshot from its current wire info, this adapter's
/// own tracked state, and (when available) its message history. `messages`
/// is `None` whenever the caller didn't fetch them — always the case for a
/// running session (`layout.md`'s running block never shows final
/// assistant text or last user prompt, so there's no reason to pay for the
/// extra `GET /message` call on every sweep of every running session).
pub(crate) fn build_snapshot(
    session_id: &SessionId,
    project_id: &ProjectId,
    info: &SessionInfo,
    tracked: &TrackedSession,
    messages: Option<&[Message]>,
) -> SessionSnapshot {
    let last_updated = Timestamp::from_epoch_millis(info.time.updated);
    let created_at = Timestamp::from_epoch_millis(info.time.created);

    let (final_assistant_text, last_user_prompt) = match messages {
        Some(msgs) => (
            opencode_client::latest_assistant_text(msgs),
            latest_user_text(msgs),
        ),
        None => (None, None),
    };

    let attention = if let Some(since) = tracked.awaiting_question_since {
        // opencode's built-in `question` tool holds the turn open on the
        // wire (`outcome`/`idle` keep reporting "still running") for as
        // long as it waits unanswered — a harness-reported fact this
        // adapter can see directly (the tool name), so it takes priority
        // over the wire-timing `is_running` check below rather than
        // falling through to it. `since` (when this call was recorded) is
        // used as `turn_ended` because there is no real "turn end" for a
        // mid-turn block; it plays the same role `turn_started` plays for
        // `Running` — the basis `view.rs::resolve_state` measures "waiting
        // how long" from.
        AttentionState::NeedsYou {
            kind: NeedsKind::Question,
            turn_ended: since,
        }
    } else if is_running(info) {
        AttentionState::Running {
            turn_started: tracked.turn_started.unwrap_or(last_updated),
        }
    } else {
        let turn_ended = info
            .time
            .idle
            .map(Timestamp::from_epoch_millis)
            .unwrap_or(last_updated);
        let is_question = final_assistant_text
            .as_deref()
            .map(looks_like_question)
            .unwrap_or(false);
        AttentionState::NeedsYou {
            kind: if is_question {
                NeedsKind::Question
            } else {
                NeedsKind::Nudge
            },
            turn_ended,
        }
    };

    SessionSnapshot {
        session_id: session_id.clone(),
        project_id: project_id.clone(),
        parent_id: info
            .parent_id
            .clone()
            .map(|native_id| SessionId::new(session_id.harness, native_id)),
        attention,
        current_action: tracked.current_action.clone(),
        wire_title: info.title.clone(),
        final_assistant_text,
        last_user_prompt,
        files_touched: tracked.files_touched.clone(),
        recent_actions: tracked.recent_actions.iter().cloned().collect(),
        created_at,
        last_updated,
    }
}

/// Upserts one session: resolves its project identity (cached), builds its
/// snapshot from current wire info + tracked state, and returns it. Used
/// both by the full sweep below and by the SSE fast path (`mod.rs`) for a
/// single session — the SSE path must NOT go through `sweep`, which treats
/// "not in this batch" as "gone."
pub(crate) fn upsert_snapshot<R: crate::project_identity::DirResolver>(
    sessions: &mut HashMap<SessionId, TrackedSession>,
    project_cache: &mut ProjectIdentityCache<R>,
    info: &SessionInfo,
    messages: Option<&[Message]>,
) -> SessionSnapshot {
    let session_id = SessionId::new(KIND, info.id.clone());
    let project_id = resolve_project_id(project_cache, &session_id, info);
    let tracked = sessions.entry(session_id.clone()).or_default();
    build_snapshot(&session_id, &project_id, info, tracked, messages)
}

/// One full reconcile sweep (R4): given the complete current session list
/// from `GET /api/session`, upserts a snapshot for each and emits a "gone"
/// tombstone (R1.7's mechanism) for every previously-tracked session that
/// no longer appears. This is the correctness source R4 describes — it
/// doesn't matter whether SSE delivered anything at all since the last
/// sweep; the result here only depends on `current` and prior tracked
/// state, never on SSE-only data.
pub(crate) fn sweep<R: crate::project_identity::DirResolver>(
    sessions: &mut HashMap<SessionId, TrackedSession>,
    project_cache: &mut ProjectIdentityCache<R>,
    current: &[SessionInfo],
    messages: &HashMap<String, Vec<Message>>,
) -> Vec<crate::adapter::SessionEvent> {
    use crate::adapter::SessionEvent;

    let mut events = Vec::with_capacity(current.len());
    let mut seen: HashSet<SessionId> = HashSet::with_capacity(current.len());

    for info in current {
        let session_id = SessionId::new(KIND, info.id.clone());
        seen.insert(session_id.clone());
        let snapshot = upsert_snapshot(
            sessions,
            project_cache,
            info,
            messages.get(&info.id).map(Vec::as_slice),
        );
        events.push(SessionEvent::Snapshot(Box::new(snapshot)));
    }

    let gone: Vec<SessionId> = sessions
        .keys()
        .filter(|id| !seen.contains(*id))
        .cloned()
        .collect();
    for id in gone {
        sessions.remove(&id);
        events.push(SessionEvent::Gone(id));
    }

    events
}

#[cfg(test)]
#[path = "reconcile_tests.rs"]
mod tests;
