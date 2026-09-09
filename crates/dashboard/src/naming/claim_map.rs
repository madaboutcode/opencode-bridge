//! The two-layer claim scheme itself — `docs/specs/dashboard/visuals.md`
//! R6.8, restated for implementation in T10's contract. Pure logic: no I/O,
//! no clock reads (creation time is handed in by the caller, from T09's
//! `SessionSnapshot::created_at`), no TUI. This is the "core-owned
//! allocation state" R6.8 describes — it just doesn't know yet who its
//! caller (T12) will be.
//!
//! # The two layers
//!
//! - **Project → category.** Each live project (>=1 live session) holds
//!   exactly one category, exclusively, for as long as it has a live
//!   session. Preferred category is a deterministic hash of the project's
//!   identity; a conflict probes forward through the fixed category order
//!   for the next unclaimed one.
//! - **Session → word.** Each session holds exactly one word within its
//!   project's category. Preferred word is a deterministic hash of the
//!   session identity tuple; a conflict probes forward through the
//!   category's word list for the next word that is both free and off
//!   cooldown.
//!
//! # Claim order
//!
//! [`NamingClaimMap::claim_batch`] sorts its whole input by creation time
//! before resolving anything, so the same live set produces the same claims
//! regardless of what order the caller's `Vec` happened to be built in
//! (REST pagination order, SSE arrival order, ...). A project's effective
//! position falls out of this for free: the first time a not-yet-claimed
//! project is encountered while walking the time-sorted session list *is*
//! that project's earliest live session, because every later session of the
//! same project sorts after it.
//!
//! # Cooldown — implementation choice, documented here
//!
//! `visuals.md` R6.8 requires *some* cooldown ("enough *other* distinct
//! words in that category must be claimed first") but doesn't pin the
//! count; the contract calls this a real implementation judgment call. This
//! module uses **N = 2**: a freed word becomes reclaimable once 2 other
//! distinct words in the same category have since been newly claimed.
//! Reasoning: categories run as small as 10 words (Norse myth, Detective
//! fiction, ...); a cooldown count much higher than 2-3 risks locking up a
//! small category under realistic churn (`overview.md` R5.8's design center
//! is ~2 sessions/project, so a category rarely has more than a couple of
//! slots turning over at once). N = 2 is enough that a word doesn't visibly
//! jump straight back to a different session the moment the old one ends,
//! without needing much of the list to cycle first.
//!
//! **Revival.** Cooldown gates a *different* session from inheriting a
//! freed word; it was never meant to gate the session the word was freed
//! from. A session whose harness-native identity is stable across a
//! pause/resume (the ordinary case — see `client.md` R1.5) reclaims its own
//! prior word directly the moment it's live again, skipping cooldown for
//! that one word, as long as no one else has since taken it. Each
//! `CooldownEntry` records `prev_owner` for exactly this check
//! (`claim_word`). This can never weaken either hard guarantee: revival
//! only ever claims a currently-unheld slot, and it can't cross categories,
//! because cooldown state is itself category-scoped.
//!
//! # Capacity edge case — implementation choice, documented here
//!
//! Both hard guarantees assume live project count never exceeds the 10
//! curated categories, and no session count within one project ever exceeds
//! its category's word count. Neither is checked at runtime; the contract
//! requires only that violating them degrades visibly instead of panicking
//! or silently breaking a guarantee. This module's choice:
//!
//! - **Category overflow** (11th live project, no free category): the
//!   project attaches to its preferred category anyway, *sharing* it with
//!   whichever project already holds it. [`CategoryAssignment::shared`] is
//!   `true` when this happens, so a caller can render it distinctly. Word
//!   claims stay category-scoped even when shared, so two sessions from the
//!   two co-holding projects still never receive the same word — sharing
//!   degrades the "no two live projects show the same name" guarantee
//!   visibly and on purpose (that guarantee is the one the spec says can't
//!   hold past the capacity assumption), but it does not touch the other,
//!   per-project guarantee.
//! - **Word overflow** (more live sessions in one project than its
//!   category has words, including the case where every remaining word
//!   happens to be in cooldown): the session gets a numeric-suffixed
//!   variant of its preferred word (`"Apollo-2"`) instead of a bare word.
//!   The suffix counter is scoped to `(category, word)` and always picks
//!   the smallest unused value, so suffixed names never collide with each
//!   other or with a live bare claim — the per-project uniqueness guarantee
//!   holds even in this branch, it just stops being a single plain word.

use std::collections::{HashMap, HashSet};

use crate::naming::wordlist::CATEGORIES;
use crate::snapshot::{ProjectId, SessionId, Timestamp};

/// How many other distinct words in a category must be newly claimed
/// before a word freed by an ended session becomes reclaimable again. See
/// the module doc's "Cooldown" section for why 2.
const COOLDOWN_OTHER_WORDS: usize = 2;

/// One live session as input to [`NamingClaimMap::claim_batch`].
#[derive(Debug, Clone)]
pub struct LiveSession {
    pub project_id: ProjectId,
    pub session_id: SessionId,
    pub created_at: Timestamp,
}

/// A project's resolved category. Returned alongside each session's
/// nickname so a caller doesn't have to look it up separately.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryAssignment {
    pub category_index: usize,
    pub category_name: &'static str,
    /// `true` when more live projects exist than curated categories and
    /// this category is currently held by more than one of them — the
    /// documented capacity-overflow degrade. See the module doc.
    pub shared: bool,
}

/// A session's resolved nickname: its project's category plus its own word
/// within that category, with an optional degrade suffix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionNickname {
    pub category: CategoryAssignment,
    pub word: &'static str,
    /// `Some(n)` only on the word-overflow degrade path (see module doc);
    /// `None` for every ordinary claim.
    pub suffix: Option<u32>,
}

impl SessionNickname {
    /// The word as it should be displayed: the bare word normally, or
    /// `"{word}-{n}"` on the degrade path. Rendering (T11) is expected to
    /// call this rather than reach into `word`/`suffix` separately.
    pub fn display_word(&self) -> String {
        match self.suffix {
            Some(n) => format!("{}-{n}", self.word),
            None => self.word.to_string(),
        }
    }
}

/// Where a session's word claim lives inside its category's bookkeeping —
/// the ordinary word-list slot, or a synthetic overflow slot. Needed so
/// `release_session` knows which table to clear.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WordSlot {
    Normal(usize),
    Overflow(usize, u32),
}

/// A freed word's cooldown bookkeeping, plus who it was freed from. The
/// `prev_owner` is what lets that exact session reclaim the word directly
/// (see `claim_word`'s revival check) — cooldown exists to stop a
/// *different* session from inheriting a name that used to mean someone
/// else, never to stop the original session returning to its own name.
struct CooldownEntry {
    /// Distinct word indices newly claimed since this one was freed. Once
    /// this set reaches `COOLDOWN_OTHER_WORDS`, the entry is removed and
    /// the word is open to anyone.
    others: HashSet<usize>,
    /// The session this word belonged to when it was freed.
    prev_owner: SessionId,
}

/// One category's live claim state. Lives independently of which
/// project(s) currently hold the category, so cooldown bookkeeping for a
/// word survives a project's claim ending and a different project taking
/// the category over.
#[derive(Default)]
struct CategoryState {
    /// Live projects currently holding this category. Length 1 in the
    /// common case; length >1 only under the documented overflow-sharing
    /// degrade.
    holders: Vec<ProjectId>,
    /// `word_holder[i]` is the session currently holding word `i`, if any.
    word_holder: Vec<Option<SessionId>>,
    /// Freed word index -> cooldown bookkeeping. See `CooldownEntry`.
    cooldown: HashMap<usize, CooldownEntry>,
    /// Overflow (degrade-path) claims: `(word_index, suffix) -> session`.
    overflow_holder: HashMap<(usize, u32), SessionId>,
}

impl CategoryState {
    fn new(word_count: usize) -> Self {
        Self {
            holders: Vec::new(),
            word_holder: vec![None; word_count],
            cooldown: HashMap::new(),
            overflow_holder: HashMap::new(),
        }
    }
}

/// Where a live session's claim is recorded, for `release_session` to find
/// without a linear scan.
struct SessionLocation {
    project_id: ProjectId,
    category_index: usize,
    slot: WordSlot,
}

/// The claim-map itself. Owns all naming state for every currently-live
/// project and session; nothing outside this type reads or writes it.
#[derive(Default)]
pub struct NamingClaimMap {
    categories: Vec<CategoryState>,
    project_category: HashMap<ProjectId, usize>,
    project_live_sessions: HashMap<ProjectId, usize>,
    session_location: HashMap<SessionId, SessionLocation>,
}

impl NamingClaimMap {
    pub fn new() -> Self {
        Self {
            categories: CATEGORIES
                .iter()
                .map(|c| CategoryState::new(c.words.len()))
                .collect(),
            project_category: HashMap::new(),
            project_live_sessions: HashMap::new(),
            session_location: HashMap::new(),
        }
    }

    /// Resolves a batch of newly-live sessions, ordered by actual creation
    /// time regardless of the order they appear in `sessions` — see the
    /// module doc's "Claim order" section. Returns each session's assigned
    /// nickname.
    pub fn claim_batch(
        &mut self,
        mut sessions: Vec<LiveSession>,
    ) -> HashMap<SessionId, SessionNickname> {
        sessions.sort_by(|a, b| {
            a.created_at
                .epoch_millis()
                .cmp(&b.created_at.epoch_millis())
                .then_with(|| a.session_id.harness.0.cmp(b.session_id.harness.0))
                .then_with(|| a.session_id.native_id.cmp(&b.session_id.native_id))
                .then_with(|| a.project_id.as_path().cmp(b.project_id.as_path()))
        });

        let mut results = HashMap::with_capacity(sessions.len());
        for live in sessions {
            let nickname = self.claim_one(&live.project_id, &live.session_id);
            results.insert(live.session_id, nickname);
        }
        results
    }

    /// Claims a single newly-live session. Equivalent to calling
    /// `claim_batch` with one element; provided for the steady-state case
    /// (sessions discovered one at a time after startup, where real time
    /// already advances monotonically so no batching is needed).
    pub fn claim_session(
        &mut self,
        project_id: &ProjectId,
        session_id: &SessionId,
        _created_at: Timestamp,
    ) -> SessionNickname {
        self.claim_one(project_id, session_id)
    }

    fn claim_one(&mut self, project_id: &ProjectId, session_id: &SessionId) -> SessionNickname {
        let category_index = self.category_for(project_id);
        *self
            .project_live_sessions
            .entry(project_id.clone())
            .or_insert(0) += 1;

        let (word_index, slot, suffix) = self.claim_word(category_index, project_id, session_id);

        self.session_location.insert(
            session_id.clone(),
            SessionLocation {
                project_id: project_id.clone(),
                category_index,
                slot,
            },
        );

        let category = &CATEGORIES[category_index];
        SessionNickname {
            category: CategoryAssignment {
                category_index,
                category_name: category.name,
                shared: self.categories[category_index].holders.len() > 1,
            },
            word: category.words[word_index],
            suffix,
        }
    }

    /// Resolves (claiming if necessary) `project_id`'s category index.
    fn category_for(&mut self, project_id: &ProjectId) -> usize {
        if let Some(&index) = self.project_category.get(project_id) {
            return index;
        }

        let n = self.categories.len();
        let preferred = preferred_index(project_id.as_path().as_os_str().as_encoded_bytes(), n);

        let mut chosen = None;
        for offset in 0..n {
            let idx = (preferred + offset) % n;
            if self.categories[idx].holders.is_empty() {
                chosen = Some(idx);
                break;
            }
        }
        // Capacity-overflow degrade: every category already has a live
        // holder. Share the preferred one rather than fail — see module
        // doc's "Capacity edge case" section.
        let index = chosen.unwrap_or(preferred);

        self.categories[index].holders.push(project_id.clone());
        self.project_category.insert(project_id.clone(), index);
        index
    }

    /// Claims a word for `session_id` within `category_index`, on behalf of
    /// `project_id`. Returns the word index, the slot it was recorded in
    /// (for release bookkeeping), and the degrade suffix if the overflow
    /// path was used.
    ///
    /// A word currently in cooldown is still claimable by the exact session
    /// it was freed from (`CooldownEntry::prev_owner`) — a session returning
    /// to its own prior name is never the case cooldown exists to block.
    /// This falls out of probing the same category-scoped table cooldown
    /// already lives in, so it can never hand a session a word index that
    /// meant something else in a different category.
    fn claim_word(
        &mut self,
        category_index: usize,
        _project_id: &ProjectId,
        session_id: &SessionId,
    ) -> (usize, WordSlot, Option<u32>) {
        let word_count = CATEGORIES[category_index].words.len();
        let preferred = preferred_index(session_id.native_id.as_bytes(), word_count);

        let state = &mut self.categories[category_index];
        let mut chosen = None;
        for offset in 0..word_count {
            let idx = (preferred + offset) % word_count;
            if state.word_holder[idx].is_some() {
                continue;
            }
            match state.cooldown.get(&idx) {
                None => {
                    chosen = Some(idx);
                    break;
                }
                Some(entry) if entry.prev_owner == *session_id => {
                    chosen = Some(idx);
                    break;
                }
                Some(_) => continue,
            }
        }

        if let Some(idx) = chosen {
            state.word_holder[idx] = Some(session_id.clone());
            // No-op when `idx` had no cooldown entry; clears it when this
            // was a same-session revival, since the word is live again.
            state.cooldown.remove(&idx);
            note_new_claim(state, idx);
            return (idx, WordSlot::Normal(idx), None);
        }

        // Word-overflow degrade (real capacity overflow, or every
        // remaining word is transiently in cooldown): smallest unused
        // suffix for the preferred word. See module doc.
        let mut suffix = 2u32;
        while state.overflow_holder.contains_key(&(preferred, suffix)) {
            suffix += 1;
        }
        state
            .overflow_holder
            .insert((preferred, suffix), session_id.clone());
        (
            preferred,
            WordSlot::Overflow(preferred, suffix),
            Some(suffix),
        )
    }

    /// Releases `session_id` per T09's tombstone signal
    /// (`adapter::SessionEvent::Gone`) — wired directly to that signal, not
    /// to any staleness-threshold trigger (contract explicitly forbids
    /// inventing one here). Frees the session's word (into cooldown, for a
    /// normal claim) and, if this was the project's last live session,
    /// releases the project's category too.
    pub fn release_session(&mut self, session_id: &SessionId) {
        let Some(location) = self.session_location.remove(session_id) else {
            return;
        };
        let SessionLocation {
            project_id,
            category_index,
            slot,
        } = location;

        {
            let state = &mut self.categories[category_index];
            match slot {
                WordSlot::Normal(idx) => {
                    state.word_holder[idx] = None;
                    state.cooldown.insert(
                        idx,
                        CooldownEntry {
                            others: HashSet::new(),
                            prev_owner: session_id.clone(),
                        },
                    );
                }
                WordSlot::Overflow(idx, suffix) => {
                    // Synthetic overflow slots aren't part of the curated
                    // pool; they free immediately, no cooldown.
                    state.overflow_holder.remove(&(idx, suffix));
                }
            }
        }

        let remaining = self
            .project_live_sessions
            .get_mut(&project_id)
            .map(|count| {
                *count -= 1;
                *count
            })
            .unwrap_or(0);

        if remaining == 0 {
            self.project_live_sessions.remove(&project_id);
            self.project_category.remove(&project_id);
            let state = &mut self.categories[category_index];
            state.holders.retain(|p| p != &project_id);
            if state.holders.is_empty() {
                // Category fully vacated: reset it clean for whoever
                // claims it next, per R6.8 ("released when the project has
                // no live sessions left") — no cooldown carries over once
                // nobody is drawing from the category at all.
                let word_count = state.word_holder.len();
                *state = CategoryState::new(word_count);
            }
        }
    }

    pub fn nickname_of(&self, session_id: &SessionId) -> Option<SessionNickname> {
        let location = self.session_location.get(session_id)?;
        let category = &CATEGORIES[location.category_index];
        let (word_index, suffix) = match location.slot {
            WordSlot::Normal(idx) => (idx, None),
            WordSlot::Overflow(idx, s) => (idx, Some(s)),
        };
        Some(SessionNickname {
            category: CategoryAssignment {
                category_index: location.category_index,
                category_name: category.name,
                shared: self.categories[location.category_index].holders.len() > 1,
            },
            word: category.words[word_index],
            suffix,
        })
    }

    pub fn category_of(&self, project_id: &ProjectId) -> Option<CategoryAssignment> {
        let &index = self.project_category.get(project_id)?;
        Some(CategoryAssignment {
            category_index: index,
            category_name: CATEGORIES[index].name,
            shared: self.categories[index].holders.len() > 1,
        })
    }
}

/// Records that `claimed_idx` was just newly claimed in `state`, advancing
/// every word currently in cooldown one step closer to release, and
/// releasing any that just crossed `COOLDOWN_OTHER_WORDS`.
fn note_new_claim(state: &mut CategoryState, claimed_idx: usize) {
    let mut ready = Vec::new();
    for (&frozen_idx, entry) in state.cooldown.iter_mut() {
        entry.others.insert(claimed_idx);
        if entry.others.len() >= COOLDOWN_OTHER_WORDS {
            ready.push(frozen_idx);
        }
    }
    for idx in ready {
        state.cooldown.remove(&idx);
    }
}

/// Deterministic preferred-index hash: FNV-1a over the identity bytes,
/// modulo `len`. Not `std`'s `DefaultHasher` on purpose — that hasher's
/// algorithm is explicitly documented as an implementation detail that can
/// change between Rust releases, which would break the "same live set
/// produces the same names across two restarts" guarantee the moment the
/// toolchain changes. FNV-1a is fixed, simple, and scatters small inputs
/// well enough to satisfy R6.8's "scattered across the whole list" note.
fn preferred_index(bytes: &[u8], len: usize) -> usize {
    debug_assert!(len > 0, "category/word lists are never empty");
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    (hash % len as u64) as usize
}

#[cfg(test)]
#[path = "claim_map_tests.rs"]
mod tests;
