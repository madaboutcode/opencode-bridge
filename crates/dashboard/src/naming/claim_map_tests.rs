use super::*;
use crate::snapshot::HarnessKind;
use std::path::PathBuf;

const KIND: HarnessKind = HarnessKind("test");

fn project(path: &str) -> ProjectId {
    ProjectId::from_canonical(PathBuf::from(path))
}

fn session(native_id: &str) -> SessionId {
    SessionId::new(KIND, native_id)
}

fn live(project_path: &str, session_native_id: &str, created_at_ms: i64) -> LiveSession {
    LiveSession {
        project_id: project(project_path),
        session_id: session(session_native_id),
        created_at: Timestamp::from_epoch_millis(created_at_ms),
    }
}

// --- AC1: both layers implemented, consuming T09's types directly ---

#[test]
fn a_session_gets_a_category_and_a_word() {
    let mut map = NamingClaimMap::new();
    let nickname = map.claim_session(
        &project("/tmp/proj-a"),
        &session("ses-1"),
        Timestamp::from_epoch_millis(0),
    );
    assert!(CATEGORIES
        .iter()
        .any(|c| c.name == nickname.category.category_name));
    assert!(CATEGORIES[nickname.category.category_index]
        .words
        .contains(&nickname.word));
    assert_eq!(nickname.suffix, None);
}

#[test]
fn same_project_identity_always_prefers_same_category() {
    let mut map_a = NamingClaimMap::new();
    let mut map_b = NamingClaimMap::new();
    let n_a = map_a.claim_session(
        &project("/tmp/proj-x"),
        &session("s1"),
        Timestamp::from_epoch_millis(0),
    );
    let n_b = map_b.claim_session(
        &project("/tmp/proj-x"),
        &session("s1"),
        Timestamp::from_epoch_millis(0),
    );
    assert_eq!(n_a.category.category_index, n_b.category.category_index);
}

// --- AC2: claim order is creation-time-ordered, not arrival-ordered ---

#[test]
fn claim_order_is_creation_time_not_arrival_order() {
    let sessions_forward = vec![
        live("/tmp/proj-a", "a1", 100),
        live("/tmp/proj-a", "a2", 300),
        live("/tmp/proj-b", "b1", 200),
        live("/tmp/proj-c", "c1", 50),
        live("/tmp/proj-c", "c2", 400),
    ];
    // Same five live sessions, shuffled arrival order (simulating a
    // different REST pagination / SSE delivery order).
    let sessions_reversed = vec![
        live("/tmp/proj-c", "c2", 400),
        live("/tmp/proj-b", "b1", 200),
        live("/tmp/proj-c", "c1", 50),
        live("/tmp/proj-a", "a2", 300),
        live("/tmp/proj-a", "a1", 100),
    ];

    let mut map_forward = NamingClaimMap::new();
    let result_forward = map_forward.claim_batch(sessions_forward);

    let mut map_reversed = NamingClaimMap::new();
    let result_reversed = map_reversed.claim_batch(sessions_reversed);

    for id in ["a1", "a2", "b1", "c1", "c2"] {
        let key = session(id);
        assert_eq!(
            result_forward.get(&key),
            result_reversed.get(&key),
            "session {id} got different claims depending on arrival order"
        );
    }
}

// --- AC3: both hard guarantees, design-center scale and capacity boundary ---

fn assert_guarantees_hold(map: &NamingClaimMap, live_sessions: &[LiveSession]) {
    // Guarantee 1: no two sessions in the same live project share a name.
    let mut per_project: HashMap<ProjectId, Vec<String>> = HashMap::new();
    for s in live_sessions {
        let nickname = map.nickname_of(&s.session_id).expect("session was claimed");
        per_project
            .entry(s.project_id.clone())
            .or_default()
            .push(nickname.display_word());
    }
    for (project_id, names) in &per_project {
        let unique: HashSet<&String> = names.iter().collect();
        assert_eq!(
            unique.len(),
            names.len(),
            "project {project_id:?} has duplicate session names: {names:?}"
        );
    }

    // Guarantee 2: no two live projects show the same category, unless
    // the documented overflow-sharing degrade is active.
    let mut project_ids: Vec<ProjectId> = per_project.keys().cloned().collect();
    project_ids.sort_by_key(|p| p.as_path().to_path_buf());
    let mut by_category: HashMap<usize, Vec<ProjectId>> = HashMap::new();
    for project_id in &project_ids {
        let assignment = map.category_of(project_id).expect("project was claimed");
        by_category
            .entry(assignment.category_index)
            .or_default()
            .push(project_id.clone());
    }
    for (idx, projects) in &by_category {
        if projects.len() > 1 {
            let assignment = map.category_of(&projects[0]).unwrap();
            assert!(
                assignment.shared,
                "category {idx} held by {} live projects but not marked shared",
                projects.len()
            );
        }
    }
}

#[test]
fn guarantees_hold_at_design_center_scale() {
    // ~4 projects, ~2 sessions each (overview.md R5.8).
    let mut sessions = Vec::new();
    for p in 0..4 {
        for s in 0..2 {
            sessions.push(live(
                &format!("/tmp/design-center-proj-{p}"),
                &format!("ses-{p}-{s}"),
                (p * 10 + s) as i64,
            ));
        }
    }
    let mut map = NamingClaimMap::new();
    map.claim_batch(sessions.clone());
    assert_guarantees_hold(&map, &sessions);
}

#[test]
fn guarantees_hold_at_capacity_boundary() {
    // 10 projects, 10 categories (exactly at the assumption's edge),
    // each project's sessions filling its *actually-assigned* category
    // to that category's own word count (10-14 words depending on
    // which one it lands on) — still within the capacity assumption,
    // not past it. A project's assigned category is a hash of its
    // identity, not simply `CATEGORIES[p]`, so an anchor session claims
    // first to discover which category this project actually got.
    let mut map = NamingClaimMap::new();
    let mut sessions: Vec<LiveSession> = Vec::new();

    for p in 0..10i64 {
        let proj = project(&format!("/tmp/capacity-proj-{p}"));

        let anchor_id = session(&format!("ses-{p}-anchor"));
        let anchor_time = Timestamp::from_epoch_millis(p * 1000);
        map.claim_session(&proj, &anchor_id, anchor_time);
        sessions.push(LiveSession {
            project_id: proj.clone(),
            session_id: anchor_id,
            created_at: anchor_time,
        });

        let category_index = map.category_of(&proj).unwrap().category_index;
        let word_count = CATEGORIES[category_index].words.len();

        for w in 1..word_count {
            let sid = session(&format!("ses-{p}-{w}"));
            let created_at = Timestamp::from_epoch_millis(p * 1000 + w as i64);
            map.claim_session(&proj, &sid, created_at);
            sessions.push(LiveSession {
                project_id: proj.clone(),
                session_id: sid,
                created_at,
            });
        }
    }

    assert_guarantees_hold(&map, &sessions);

    // Every project landed on a distinct category (10 projects, 10
    // categories, none shared) and every session got a bare word (no
    // overflow suffix needed at exactly-full occupancy).
    for s in &sessions {
        let nickname = map.nickname_of(&s.session_id).unwrap();
        assert!(
            !nickname.category.shared,
            "no sharing expected at exactly 10/10 capacity"
        );
        assert_eq!(
            nickname.suffix, None,
            "no overflow expected at exactly-full occupancy"
        );
    }
}

// --- AC4: cooldown ---

#[test]
fn freed_word_is_not_immediately_reclaimed() {
    let mut map = NamingClaimMap::new();
    let proj = project("/tmp/cooldown-proj");

    // A sentinel session that stays alive for the rest of the test, so
    // the project (and its category) never fully vacates when `s1`
    // ends below — a fully-vacated category resets its cooldown
    // bookkeeping (R6.8's cooldown only applies while the category
    // keeps being drawn from; see `release_session`'s doc comment).
    let sentinel = session("sentinel");
    map.claim_session(&proj, &sentinel, Timestamp::from_epoch_millis(0));

    let s1 = session("s1");
    let n1 = map.claim_session(&proj, &s1, Timestamp::from_epoch_millis(1));
    let freed_word = n1.word;

    // s1 ends — its word goes into cooldown.
    map.release_session(&s1);

    // A brand-new session in the same project that happens to prefer
    // the just-freed word must not receive it immediately. We can't
    // force a specific preferred-word hash, so instead assert the
    // invariant directly against the claim-map's own state: the freed
    // word is still recorded in that category's cooldown table.
    let category_index = map.category_of(&proj).unwrap().category_index;
    assert!(
        map.categories[category_index]
            .cooldown
            .keys()
            .any(|&idx| CATEGORIES[category_index].words[idx] == freed_word),
        "word freed by an ended session must enter cooldown, not return to the pool immediately"
    );
}

#[test]
fn freed_word_becomes_reclaimable_once_cooldown_condition_met() {
    let mut map = NamingClaimMap::new();
    let proj = project("/tmp/cooldown-proj-2");

    // Sentinel keeps the project (and its category) alive throughout —
    // same reasoning as `freed_word_is_not_immediately_reclaimed`.
    let sentinel = session("sentinel");
    map.claim_session(&proj, &sentinel, Timestamp::from_epoch_millis(0));

    let s1 = session("s1");
    let n1 = map.claim_session(&proj, &s1, Timestamp::from_epoch_millis(1));
    map.release_session(&s1);

    let category_index = map.category_of(&proj).unwrap().category_index;
    let freed_idx = CATEGORIES[category_index]
        .words
        .iter()
        .position(|&w| w == n1.word)
        .unwrap();
    assert!(map.categories[category_index]
        .cooldown
        .contains_key(&freed_idx));

    // Churn filler sessions through the same project/category until
    // COOLDOWN_OTHER_WORDS distinct words have been claimed and
    // released. Which filler lands on which word index is a hash
    // implementation detail this test deliberately doesn't assume —
    // it loops generously (well past what COOLDOWN_OTHER_WORDS distinct
    // claims could plausibly need) and breaks as soon as the freed word
    // clears, rather than hard-coding an iteration count.
    let word_count = CATEGORIES[category_index].words.len();
    for i in 0..word_count * 3 {
        let sid = session(&format!("filler-{i}"));
        map.claim_session(&proj, &sid, Timestamp::from_epoch_millis((i + 2) as i64));
        map.release_session(&sid);
        if !map.categories[category_index]
            .cooldown
            .contains_key(&freed_idx)
        {
            break;
        }
    }

    assert!(
        !map.categories[category_index].cooldown.contains_key(&freed_idx),
        "word must become reclaimable once {COOLDOWN_OTHER_WORDS} other distinct words have been claimed"
    );
}

// --- Revival: a returning session bypasses cooldown for its own word ---

#[test]
fn same_session_reclaims_its_own_word_immediately_despite_cooldown() {
    let mut map = NamingClaimMap::new();
    let proj = project("/tmp/revival-proj");

    // Sentinel keeps the project/category alive across s1's release, same
    // reasoning as the cooldown tests above.
    let sentinel = session("sentinel");
    map.claim_session(&proj, &sentinel, Timestamp::from_epoch_millis(0));

    let s1 = session("s1");
    let n1 = map.claim_session(&proj, &s1, Timestamp::from_epoch_millis(1));

    // s1 goes away (e.g. SubagentStop) and comes right back under the same
    // harness-native identity (a resumed/re-addressed session) — no other
    // claim happens in between, so ordinarily the word would still be in
    // cooldown.
    map.release_session(&s1);
    let n1_again = map.claim_session(&proj, &s1, Timestamp::from_epoch_millis(2));

    assert_eq!(
        n1.word, n1_again.word,
        "a session returning under its own stable identity must get its previous word back, \
         not be bumped to a different one by cooldown"
    );
}

#[test]
fn different_session_does_not_inherit_a_freed_word_during_cooldown() {
    let mut map = NamingClaimMap::new();
    let proj = project("/tmp/revival-proj-2");

    let sentinel = session("sentinel");
    map.claim_session(&proj, &sentinel, Timestamp::from_epoch_millis(0));

    let s1 = session("s1");
    let n1 = map.claim_session(&proj, &s1, Timestamp::from_epoch_millis(1));
    map.release_session(&s1);

    let category_index = map.category_of(&proj).unwrap().category_index;
    let freed_idx = CATEGORIES[category_index]
        .words
        .iter()
        .position(|&w| w == n1.word)
        .unwrap();
    let word_count = CATEGORIES[category_index].words.len();

    // Force the actual collision case (a different identity whose own
    // preferred index is exactly the freed one) rather than leaving it to
    // chance — brute-force a candidate id, deterministic since
    // preferred_index is a pure hash.
    let colliding_id = (0..10_000u32)
        .map(|i| format!("collider-{i}"))
        .find(|candidate| preferred_index(candidate.as_bytes(), word_count) == freed_idx)
        .expect("a colliding session id must exist within 10,000 tries");

    let s2 = session(&colliding_id);
    let n2 = map.claim_session(&proj, &s2, Timestamp::from_epoch_millis(2));

    assert_ne!(
        n2.word, n1.word,
        "a different session must not receive a word still in cooldown from another identity, \
         even when its own preferred index collides with the freed one"
    );
}

// --- AC5: release on tombstone frees the claim ---

#[test]
fn releasing_last_session_frees_the_project_category() {
    let mut map = NamingClaimMap::new();
    let proj = project("/tmp/release-proj");
    let s1 = session("only-session");
    map.claim_session(&proj, &s1, Timestamp::from_epoch_millis(0));
    assert!(map.category_of(&proj).is_some());

    map.release_session(&s1); // T09's tombstone signal for this session

    assert!(
        map.category_of(&proj).is_none(),
        "project with no live sessions left must release its category"
    );
}

#[test]
fn released_category_is_claimable_by_another_project() {
    let mut map = NamingClaimMap::new();
    let proj_a = project("/tmp/release-proj-a");
    let s1 = session("s1");
    let n1 = map.claim_session(&proj_a, &s1, Timestamp::from_epoch_millis(0));
    map.release_session(&s1);

    // A different project that prefers the same now-vacated category
    // should be able to claim it (not permanently locked out).
    let proj_b = project("/tmp/release-proj-b-different-identity");
    let s2 = session("s2");
    map.claim_session(&proj_b, &s2, Timestamp::from_epoch_millis(1));
    // No assertion on which category proj_b lands on (that's a
    // property of its own hash) — this test only needs the earlier
    // release to not have left the map in a broken state.
    assert!(map.category_of(&proj_a).is_none());
    let _ = n1;
}

// --- AC6: capacity edge case degrades visibly, never panics ---

#[test]
fn eleventh_live_project_shares_a_category_instead_of_panicking() {
    let mut map = NamingClaimMap::new();
    for p in 0..10 {
        map.claim_session(
            &project(&format!("/tmp/overflow-proj-{p}")),
            &session(&format!("s-{p}")),
            Timestamp::from_epoch_millis(p as i64),
        );
    }
    // 11th project: all 10 categories already have a live holder.
    let overflow_proj = project("/tmp/overflow-proj-10");
    let nickname = map.claim_session(
        &overflow_proj,
        &session("s-10"),
        Timestamp::from_epoch_millis(10),
    );

    assert!(
        nickname.category.shared,
        "11th project must degrade by sharing a category"
    );
    let assignment = map.category_of(&overflow_proj).unwrap();
    assert!(assignment.shared);
}

#[test]
fn word_overflow_degrades_to_numeric_suffix_instead_of_panicking() {
    let mut map = NamingClaimMap::new();
    let proj = project("/tmp/word-overflow-proj");
    // Norse myth has 10 words; find a project identity that actually
    // lands on a 10-word category, then fill it plus one more to force
    // overflow. Simpler: just claim (word_count + 1) sessions in one
    // project and check the last one degrades, whichever category it
    // landed on.
    let category_index = {
        let mut probe = NamingClaimMap::new();
        let n = probe.claim_session(&proj, &session("probe"), Timestamp::from_epoch_millis(0));
        n.category.category_index
    };
    let word_count = CATEGORIES[category_index].words.len();

    let mut last_nickname = None;
    for i in 0..=word_count {
        let sid = session(&format!("s-{i}"));
        last_nickname =
            Some(map.claim_session(&proj, &sid, Timestamp::from_epoch_millis(i as i64)));
    }
    let last_nickname = last_nickname.unwrap();

    assert!(
        last_nickname.suffix.is_some(),
        "session beyond the category's word count must degrade to a suffixed name, not panic"
    );

    // Guarantee 1 still holds even under overflow: every live session
    // in this project has a distinct display name.
    let mut names = HashSet::new();
    for i in 0..=word_count {
        let sid = session(&format!("s-{i}"));
        let nickname = map.nickname_of(&sid).unwrap();
        assert!(
            names.insert(nickname.display_word()),
            "duplicate display name under word overflow: {}",
            nickname.display_word()
        );
    }
}
