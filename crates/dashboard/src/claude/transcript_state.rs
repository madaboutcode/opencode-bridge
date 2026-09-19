//! Per-session transcript orchestration: combines [`super::transcript_tail`]
//! (bytes) and [`super::transcript_decode`] (one line's facts) into the
//! title/model/usage a session's transcript currently establishes, and owns
//! the one place design rule 5's parent/child usage rollup happens.
//!
//! `tasks/2026-09-16-session-metadata/design.md` rules 3 and 5;
//! `crates/dashboard/src/claude/mapper.rs` is the sole caller.
//!
//! CONTRACT: ClaudeTranscriptState (design.md rules 2, 3, 5;
//! `docs/specs/dashboard/claude.md` R14)
//!
//! GUARANTEES:
//!   - `usage_for(key)` folds usage by `message.id`, never by summing every
//!     decoded line — a message split across several content-block lines
//!     (each stamped with the whole call's usage) contributes once (rule 3).
//!   - `usage_for(key)` is a live child's own fold alone; the *parent's* own
//!     `usage_for` is its own fold plus every child's last-known usage,
//!     retained after that child's reader is forgotten (rule 5) — the same
//!     accumulation handles both, since a plain top-level session with no
//!     children sums an empty child set.
//!   - A file rewrite detected by the tailer clears and rebuilds that
//!     session's fold from the resynced content, never merges old and new
//!     (transcript_tail's own contract; this module trusts it).
//!   - Re-emitting the identical fold twice (e.g. a resync that recovers the
//!     same bytes) yields identical `title`/`model`/`usage_for` output, so
//!     the shared reducer's own equality check — not this module — is what
//!     keeps a no-op transcript re-read from renewing a session's liveness
//!     lease (design rule 2; `session_state::machine`'s `apply_observed_field`
//!     is the actual enforcement point, already sealed by T1).
//!
//! EXPECTS:
//!   - The caller (`mapper.rs`) supplies the correct [`SessionKey`] for each
//!     session and child, and calls `forget_child_reader`/`forget_session`
//!     when a session is tombstoned. This module does not itself learn
//!     about session lifecycle.
//!
//! FAILURE BEHAVIOR:
//!   - A transcript file that can't currently be read (not yet created,
//!     transiently unavailable) leaves that session's fold unchanged for
//!     this refresh; the next refresh tries again. See `TranscriptReader::
//!     refresh`'s own doc comment — this must never crash the adapter task
//!     over one session's file trouble (`claude::mod`'s Failure Domains).
//!
//! DOES NOT:
//!   - Decide *when* to refresh, derive a subagent's transcript path, or
//!     read a sidecar `agent-<id>.meta.json` — all `mapper.rs`'s job. This
//!     module only tails+folds+rolls up whatever path it's given.

use std::collections::HashMap;
use std::path::PathBuf;

use crate::session_state::events::SessionKey;
use crate::snapshot::Usage;

use super::transcript_decode::{decode_line, TranscriptFact};
use super::transcript_tail::TranscriptTailer;

/// The facts one transcript file has established so far. `by_message_id`
/// keys on the whole call's usage (design rule 3): inserting the same
/// message_id/usage pair twice — the multi-content-block case — is a no-op
/// by construction, and re-inserting after a resync (transcript_tail's
/// rewrite recovery) reproduces the same map from the same bytes, which is
/// what makes a rewrite-with-unchanged-content idempotent all the way up to
/// the emitted `SessionMetadataUpdated` event.
#[derive(Debug, Default, Clone)]
struct TranscriptFold {
    by_message_id: HashMap<String, Usage>,
    model: Option<String>,
    title: Option<String>,
}

impl TranscriptFold {
    fn clear(&mut self) {
        self.by_message_id.clear();
        self.model = None;
        self.title = None;
    }

    fn apply(&mut self, fact: TranscriptFact) {
        match fact {
            TranscriptFact::Assistant {
                message_id,
                model,
                usage,
            } => {
                // A line that omits `model` (design: "model is None when the
                // line itself omits it") must not blank out a model this
                // fold already learned from an earlier line.
                if let Some(model) = model {
                    self.model = Some(model);
                }
                self.by_message_id.insert(message_id, usage);
            }
            TranscriptFact::AiTitle(title) => self.title = Some(title),
        }
    }

    /// `None` before any assistant line has ever been seen — a real
    /// distinction from "usage is zero" (`ObservedField`'s `Keep`-not-
    /// `Clear` discipline; see `transcript_state_tests.rs`).
    fn total_usage(&self) -> Option<Usage> {
        if self.by_message_id.is_empty() {
            return None;
        }
        let mut total = Usage::default();
        for usage in self.by_message_id.values() {
            total.input_tokens += usage.input_tokens;
            total.output_tokens += usage.output_tokens;
            total.cache_read_tokens += usage.cache_read_tokens;
            total.cache_creation_tokens += usage.cache_creation_tokens;
            total.reasoning_tokens += usage.reasoning_tokens;
        }
        Some(total)
    }
}

fn add_usage(total: &mut Usage, usage: &Usage) {
    total.input_tokens += usage.input_tokens;
    total.output_tokens += usage.output_tokens;
    total.cache_read_tokens += usage.cache_read_tokens;
    total.cache_creation_tokens += usage.cache_creation_tokens;
    total.reasoning_tokens += usage.reasoning_tokens;
}

/// One session's transcript: the byte-level tailer plus the fold it feeds.
#[derive(Debug)]
struct TranscriptReader {
    tailer: TranscriptTailer,
    fold: TranscriptFold,
}

impl TranscriptReader {
    fn new(path: PathBuf) -> Self {
        Self {
            tailer: TranscriptTailer::new(path),
            fold: TranscriptFold::default(),
        }
    }

    /// Reads forward and folds any new facts.
    fn refresh(&mut self) {
        // FALLBACK-OK: `claude::mod`'s Failure Domains, same reasoning as
        // `mod.rs`'s `resolve_project_id` — an I/O error (including the file
        // not existing yet, since `SubagentStart`'s hook can fire before
        // Claude has created the child's transcript file on disk) leaves the
        // fold unchanged rather than crashing this long-running adapter
        // task; one session's bad file must not affect any other. The next
        // refresh simply tries again from wherever the tailer's own state
        // left off.
        let Ok(poll) = self.tailer.poll() else {
            return;
        };
        if poll.rewritten {
            self.fold.clear();
        }
        for line in poll.lines {
            if let Some(fact) = decode_line(&line) {
                self.fold.apply(fact);
            }
        }
    }
}

/// Every transcript-derived fact the Claude adapter currently tracks, keyed
/// by the same opaque [`SessionKey`] the shared reducer routes on. Owned by
/// `ClaudeIngressMapper` alongside its native-identity router.
#[derive(Debug, Default)]
pub(crate) struct ClaudeTranscriptState {
    readers: HashMap<SessionKey, TranscriptReader>,
    /// `parent key -> (child key -> child's last-known own usage)`. A
    /// child's entry is written every time its reader is refreshed and is
    /// never removed by this module on its own — `forget_child_reader`
    /// removes only the live `readers` entry, retaining the usage here past
    /// the child's tombstone (design rule 5). Only `forget_session` (the
    /// *parent* going away) drops it.
    children_usage: HashMap<SessionKey, HashMap<SessionKey, Usage>>,
    /// A subagent's sidecar-sourced title (`agent-<id>.meta.json`'s
    /// `description`/`name`/`agentType` fallback chain, read once at
    /// `SubagentStart` — design rule 4). Kept separate from `TranscriptFold
    /// ::title`: a subagent's own transcript never carries an `ai-title`
    /// line (design's "Verified facts"), so the two sources never actually
    /// compete for the same session, but they are still different facts
    /// from different files.
    subagent_titles: HashMap<SessionKey, String>,
}

impl ClaudeTranscriptState {
    /// Starts tracking `key`'s own transcript at `path`, if it isn't already
    /// tracked. A session with no crossed `transcript_path` (R14's field-drop
    /// case, or an event this design never carries one on) simply never
    /// calls this — `title`/`model`/`usage_for` then stay `Keep`/`None`
    /// forever for that key, which is the correct "no fact established" state,
    /// not an error.
    pub(crate) fn register(&mut self, key: SessionKey, path: PathBuf) {
        self.readers
            .entry(key)
            .or_insert_with(|| TranscriptReader::new(path));
    }

    /// Whether this module currently has *any* transcript-derived fact for
    /// `key` — its own reader, a subagent sidecar title, or at least one
    /// child's rolled-up usage. The mapper uses this to skip emitting a
    /// `SessionMetadataUpdated` for a session with no transcript involvement
    /// at all: such an event would carry `Keep` on every field, and while
    /// the shared reducer would correctly treat it as no semantic change
    /// (design rule 2 is unaffected either way), it would still needlessly
    /// republish that session's snapshot on every single hook event
    /// (`CanonicalEvent::freshness_at` advances on `observed_at` alone for
    /// this event kind) — pure noise for the common case of a session this
    /// design never touches at all.
    pub(crate) fn is_tracked(&self, key: SessionKey) -> bool {
        self.readers.contains_key(&key)
            || self.subagent_titles.contains_key(&key)
            || self
                .children_usage
                .get(&key)
                .is_some_and(|children| !children.is_empty())
    }

    /// Reads forward on `key`'s own transcript, if it has one. A no-op when
    /// `key` was never `register`ed.
    pub(crate) fn refresh(&mut self, key: SessionKey) {
        if let Some(reader) = self.readers.get_mut(&key) {
            reader.refresh();
        }
    }

    /// Records `key`'s subagent sidecar title (design rule 4: read once, at
    /// `SubagentStart`, never re-read at `SubagentStop`). Takes priority over
    /// any transcript `ai-title` for the same key — moot in practice, since
    /// a subagent's own transcript never carries one, but this is the
    /// intended precedence if that ever changed.
    pub(crate) fn set_subagent_title(&mut self, key: SessionKey, title: String) {
        self.subagent_titles.insert(key, title);
    }

    pub(crate) fn title(&self, key: SessionKey) -> Option<&str> {
        if let Some(title) = self.subagent_titles.get(&key) {
            return Some(title.as_str());
        }
        self.readers.get(&key)?.fold.title.as_deref()
    }

    pub(crate) fn model(&self, key: SessionKey) -> Option<&str> {
        self.readers.get(&key)?.fold.model.as_deref()
    }

    /// `key`'s own fold plus every child ever recorded under it (design rule
    /// 5). For a session with no children this reduces to its own fold
    /// alone, so callers use this uniformly for both a plain top-level
    /// session and one with subagents — the parent/child relation is
    /// entirely internal to this one method.
    pub(crate) fn usage_for(&self, key: SessionKey) -> Option<Usage> {
        let own = self
            .readers
            .get(&key)
            .and_then(|reader| reader.fold.total_usage());
        let children = self.children_usage.get(&key);
        if own.is_none() && children.map_or(true, HashMap::is_empty) {
            return None;
        }
        let mut total = own.unwrap_or_default();
        if let Some(children) = children {
            for usage in children.values() {
                add_usage(&mut total, usage);
            }
        }
        Some(total)
    }

    /// Records `child`'s current own usage under `parent`, once `child` has
    /// been refreshed. A child with no usage fact yet (fold still empty)
    /// records nothing — an absent entry and a zero-usage entry are not the
    /// same claim, matching `ObservedField`'s own Keep/Set distinction.
    pub(crate) fn note_child_usage(&mut self, parent: SessionKey, child: SessionKey) {
        if let Some(usage) = self.readers.get(&child).and_then(|r| r.fold.total_usage()) {
            self.children_usage
                .entry(parent)
                .or_default()
                .insert(child, usage);
        }
    }

    /// Stops tailing `child`'s own transcript — called once its `SubagentStop`
    /// has been processed. Its contribution to any parent's `usage_for`
    /// survives in `children_usage` (design rule 5); only the live reader is
    /// dropped.
    pub(crate) fn forget_child_reader(&mut self, child: SessionKey) {
        self.readers.remove(&child);
        self.subagent_titles.remove(&child);
    }

    /// Drops every transcript-derived fact for `key` — called once its
    /// `SessionEnd`/`SubagentStop` tombstone has been processed. Unlike
    /// `forget_child_reader`, this also drops `key`'s own record of its
    /// children's usage: `key` itself is gone, so there is no parent left
    /// for that rollup to serve.
    pub(crate) fn forget_session(&mut self, key: SessionKey) {
        self.readers.remove(&key);
        self.children_usage.remove(&key);
        self.subagent_titles.remove(&key);
    }
}

#[cfg(test)]
#[path = "transcript_state_tests.rs"]
mod tests;
