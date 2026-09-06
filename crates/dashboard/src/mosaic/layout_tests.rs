use super::*;
use crate::snapshot::ProjectId;
use std::path::PathBuf;

fn project_with(name: &str, sessions: Vec<SessionView>) -> ProjectView {
    ProjectView {
        project_id: ProjectId::from_canonical(PathBuf::from(format!("/tmp/{name}"))),
        name: name.to_string(),
        sessions,
    }
}

fn session(state: State, wait_m: Option<u32>) -> SessionView {
    SessionView {
        session_id: SessionId::new(crate::snapshot::HarnessKind("test"), "s"),
        nick: "nick".into(),
        title: "title".into(),
        state,
        age: "1m".into(),
        age_secs: 60,
        wait_m,
        action: None,
        subs: vec![],
        recent: vec![],
        files: vec![],
        assistant_text: String::new(),
        user_prompt: String::new(),
        activity: [crate::mosaic::ActivityCell::default(); crate::mosaic::ACTIVITY_BUCKETS],
    }
}

#[test]
fn region_below_14x7_collapses_to_summary_not_full() {
    // A single project so it gets the whole body area; sized to land
    // well under 14x7 after inset.
    let project = project_with("solo", vec![session(State::Running, None)]);
    let body = Rect::new(0, 0, 12, 6);
    let layout = layout_body(&[project], body);
    assert_eq!(layout.regions.len(), 1);
    assert_eq!(layout.regions[0].region.kind, RegionKind::Summary);
    assert!(
        layout.regions[0].tiles.is_empty(),
        "summary regions draw no tiles"
    );
}

#[test]
fn region_at_or_above_14x7_gets_full_tiles() {
    let project = project_with("solo", vec![session(State::Running, None)]);
    let body = Rect::new(0, 0, 20, 10);
    let layout = layout_body(&[project], body);
    assert_eq!(layout.regions.len(), 1);
    assert_eq!(layout.regions[0].region.kind, RegionKind::Full);
    assert_eq!(layout.regions[0].tiles.len(), 1);
}

#[test]
fn more_than_three_active_sessions_caps_tiles_and_reports_overflow() {
    let sessions = vec![
        session(State::Question, Some(1)),
        session(State::NeedsYou, Some(20)),
        session(State::NeedsYou, Some(5)),
        session(State::Running, None),
        session(State::Running, None),
    ];
    let project = project_with("busy", sessions);
    let body = Rect::new(0, 0, 80, 24);
    let layout = layout_body(&[project], body);
    assert_eq!(layout.regions.len(), 1);
    let region = &layout.regions[0];
    assert_eq!(region.tiles.len(), 3, "at most 3 tiles per project (R5.6)");
    assert_eq!(region.overflow_count, 2);
}

#[test]
fn tile_cap_priority_is_question_then_longest_wait_then_running() {
    let sessions = vec![
        session(State::Running, None),      // idx 0
        session(State::NeedsYou, Some(5)),  // idx 1
        session(State::Question, Some(1)),  // idx 2
        session(State::NeedsYou, Some(20)), // idx 3
        session(State::Running, None),      // idx 4
    ];
    let project = project_with("busy", sessions);
    let body = Rect::new(0, 0, 80, 24);
    let layout = layout_body(&[project], body);
    let mut shown: Vec<usize> = layout.regions[0]
        .tiles
        .iter()
        .map(|t| t.session_idx)
        .collect();
    shown.sort();
    // question(2), needs-you-20m(3), needs-you-5m(1) beat both running sessions.
    assert_eq!(shown, vec![1, 2, 3]);
}

#[test]
fn idle_only_project_excluded_from_packing() {
    let sessions = vec![session(State::Idle, None)];
    let project = project_with("all-idle", sessions);
    let body = Rect::new(0, 0, 80, 24);
    let layout = layout_body(&[project], body);
    assert!(layout.regions.is_empty());
    assert!(layout.aggregate.is_none());
}

#[test]
fn projects_packed_in_first_appearance_order_never_resorted_by_weight() {
    let heavy = project_with(
        "heavy",
        vec![
            session(State::Running, None),
            session(State::Running, None),
            session(State::Running, None),
        ],
    );
    let light = project_with("light", vec![session(State::Running, None)]);
    // Body widened from 80x24 to 150x24 (2026-09-06, target-aspect packer):
    // 80x24 is only 3.33:1 in cells, short of squarify.rs's TARGET_ASPECT
    // (4:1), so the packer now stacks these two regions instead of
    // splitting them side by side — "light" (weight 3 of 12) would get a
    // 6-row-tall sliver, below the 7-row region minimum, collapsing it to
    // a Summary tile before this test ever gets to check ordering. 150x24
    // (6.25:1) clears the bar, so the packer splits side by side as
    // before: light gets a comfortable 38x24 region (hand-verified), Full
    // kind, 1 tile — the same shape this test always meant to check.
    let body = Rect::new(0, 0, 150, 24);
    let layout = layout_body(&[light, heavy], body);
    // "light" was index 0 in the input despite lower weight; it must
    // still be region.project_idx == 0, not resorted after "heavy".
    let light_region = layout
        .regions
        .iter()
        .find(|r| r.region.project_idx == 0)
        .unwrap();
    assert_eq!(light_region.tiles.len(), 1);
}

#[test]
fn too_many_projects_for_the_width_aggregate_instead_of_vanishing() {
    // 40 tiny single-session projects in a narrow terminal: squarify
    // cannot give every one of them even a 7x2 summary slot. None may
    // silently disappear — R9.2 requires they show up in the
    // aggregate chip instead.
    //
    // Bumped from 30 to 40 projects (2026-09-06, target-aspect packer):
    // squarify.rs's own TARGET_ASPECT now does what `layout.rs`'s
    // height-doubling trick used to do less precisely, so the same 40x12
    // area packs 30 equal-weight projects into a comfortable 8x2 grid with
    // room to spare — none needed to aggregate. 40 projects in the same
    // area (480 cells / 40 = 12 cells each, below the 14-cell 7x2 summary
    // floor) reliably forces some of them into the aggregate chip again,
    // recomputed by hand-checking actual output (24 regions + 16
    // aggregated = 40 accounted for), while still leaving some as real
    // regions — the mixed case R9.2 describes.
    let projects: Vec<ProjectView> = (0..40)
        .map(|i| project_with(&format!("p{i}"), vec![session(State::Running, None)]))
        .collect();
    let body = Rect::new(0, 0, 40, 12);
    let layout = layout_body(&projects, body);
    let aggregate = layout
        .aggregate
        .expect("some projects must not fit and must aggregate");
    let accounted: usize = layout.regions.len() + aggregate.project_indices.len();
    assert_eq!(
        accounted, 40,
        "every project is either a region or in the aggregate — none vanish"
    );
}

// --- point 2/3: in-window, urgency-based region weight ---

#[test]
fn region_weight_sums_urgency_based_per_session_weight() {
    let sessions = vec![
        session(State::Running, None),     // WEIGHT_RUNNING
        session(State::NeedsYou, Some(5)), // WEIGHT_NEEDS_YOU
    ];
    let project = project_with("proj", sessions);
    let body = Rect::new(0, 0, 80, 24);
    let layout = layout_body(&[project], body);
    assert_eq!(
        layout.regions[0].region.weight,
        WEIGHT_RUNNING + WEIGHT_NEEDS_YOU
    );
}

#[test]
fn idle_sessions_contribute_zero_region_weight() {
    // Old rule counted every session regardless of state; the point of
    // this fix is that a project with a pile of idle history no longer
    // outweighs one with the same live session count.
    let sessions = vec![
        session(State::Running, None),
        session(State::Idle, None),
        session(State::Idle, None),
    ];
    let project = project_with("proj", sessions);
    let body = Rect::new(0, 0, 80, 24);
    let layout = layout_body(&[project], body);
    assert_eq!(
        layout.regions[0].region.weight, WEIGHT_RUNNING,
        "idle sessions must not inflate region weight"
    );
}

#[test]
fn question_and_plain_needs_you_share_the_same_base_weight() {
    let question = project_with("q", vec![session(State::Question, Some(1))]);
    let plain = project_with("p", vec![session(State::NeedsYou, Some(1))]);
    let body = Rect::new(0, 0, 80, 24);
    let lq = layout_body(&[question], body);
    let lp = layout_body(&[plain], body);
    assert_eq!(lq.regions[0].region.weight, lp.regions[0].region.weight);
    assert_eq!(lq.regions[0].region.weight, WEIGHT_NEEDS_YOU);
}

#[test]
fn subagent_count_never_adds_to_a_sessions_own_tile_weight() {
    let mut s = session(State::Running, None);
    s.subs = vec![
        crate::mosaic::view::SubagentView {
            nick: "sub1".into(),
            action: String::new(),
            state: State::Running,
        },
        crate::mosaic::view::SubagentView {
            nick: "sub2".into(),
            action: String::new(),
            state: State::Running,
        },
    ];
    let with_subs = project_with("proj", vec![s]);
    let bare = project_with("proj", vec![session(State::Running, None)]);
    let body = Rect::new(0, 0, 80, 24);
    let layout_with_subs = layout_body(&[with_subs], body);
    let layout_bare = layout_body(&[bare], body);
    assert_eq!(
        layout_with_subs.regions[0].tiles[0].weight, WEIGHT_RUNNING,
        "subagent count must not change tile weight (R5.2, superseded 2026-09-04)"
    );
    assert_eq!(
        layout_with_subs.regions[0].tiles[0].weight, layout_bare.regions[0].tiles[0].weight,
        "a session with subagents is sized identically to the same-state session without any"
    );
}

#[test]
fn zero_vs_three_running_subagents_produce_identical_tile_rects() {
    // Design's "Sizing" rule, restated as a geometry check rather than
    // just a weight check: the same scenario (one running top-level
    // session, plus a sibling session competing for the same region)
    // must hand back the exact same `Rect` for the subagent-bearing
    // session's tile whether it has 0 or 3 running subagents. A
    // second, differently-weighted sibling session is included so
    // squarify actually has more than one item to divide the region
    // between — a single-item region always fills 100% of the area
    // regardless of weight, which would pass even a broken
    // subagent-counts-as-weight implementation by accident.
    let mut with_three = session(State::Running, None);
    with_three.subs = vec![
        crate::mosaic::view::SubagentView {
            nick: "sub1".into(),
            action: String::new(),
            state: State::Running,
        },
        crate::mosaic::view::SubagentView {
            nick: "sub2".into(),
            action: String::new(),
            state: State::Running,
        },
        crate::mosaic::view::SubagentView {
            nick: "sub3".into(),
            action: String::new(),
            state: State::Running,
        },
    ];
    let sibling = session(State::NeedsYou, Some(5));
    let body = Rect::new(0, 0, 80, 24);

    let project_with_subs = project_with("proj", vec![with_three, sibling.clone()]);
    let project_bare = project_with("proj", vec![session(State::Running, None), sibling]);

    let layout_with_subs = layout_body(&[project_with_subs], body);
    let layout_bare = layout_body(&[project_bare], body);

    let running_tile_with_subs = layout_with_subs.regions[0]
        .tiles
        .iter()
        .find(|t| t.session_idx == 0)
        .unwrap();
    let running_tile_bare = layout_bare.regions[0]
        .tiles
        .iter()
        .find(|t| t.session_idx == 0)
        .unwrap();

    assert_eq!(
        running_tile_with_subs.raw, running_tile_bare.raw,
        "a session's tile rect must not depend on its subagent count or state"
    );
    assert_eq!(running_tile_with_subs.plate, running_tile_bare.plate);
}

// --- point 6: reflow gating (`LayoutCache`) ---

#[test]
fn layout_cache_reuses_geometry_when_nothing_relevant_changed() {
    let project = project_with("proj", vec![session(State::Running, None)]);
    let body = Rect::new(0, 0, 80, 24);
    let mut cache = LayoutCache::new();
    let first = cache.get_or_compute(std::slice::from_ref(&project), body);
    let second = cache.get_or_compute(&[project], body);
    assert_eq!(first.regions[0].region.raw, second.regions[0].region.raw);
}

#[test]
fn layout_cache_ignores_a_subagent_count_change_alone() {
    // A subagent appearing/disappearing was never one of the two named
    // reflow triggers (point 6) — and since tile_weight no longer
    // depends on subagent count at all (R5.2, superseded 2026-09-04),
    // this now holds even on a full recompute, not just a cached one.
    // Kept as a regression guard on both facts.
    let mut cache = LayoutCache::new();
    let body = Rect::new(0, 0, 80, 24);
    let bare = project_with("proj", vec![session(State::Running, None)]);
    let first = cache.get_or_compute(&[bare], body);
    let first_weight = first.regions[0].tiles[0].weight;

    let mut with_sub = session(State::Running, None);
    with_sub.subs = vec![crate::mosaic::view::SubagentView {
        nick: "sub".into(),
        action: String::new(),
        state: State::Running,
    }];
    let project_with_sub = project_with("proj", vec![with_sub]);
    let second = cache.get_or_compute(&[project_with_sub], body);
    assert_eq!(
        second.regions[0].tiles[0].weight, first_weight,
        "subagent-only change must not force a relayout"
    );
}

#[test]
fn layout_cache_recomputes_when_a_session_crosses_the_window_boundary() {
    let mut cache = LayoutCache::new();
    let body = Rect::new(0, 0, 80, 24);
    let running = project_with("proj", vec![session(State::Running, None)]);
    let first = cache.get_or_compute(&[running], body);
    assert_eq!(first.regions.len(), 1);

    let idle = project_with("proj", vec![session(State::Idle, None)]);
    let second = cache.get_or_compute(&[idle], body);
    assert!(
        second.regions.is_empty(),
        "a session leaving the active window must trigger a fresh layout"
    );
}

#[test]
fn layout_cache_recomputes_when_running_toggles_to_needs_you() {
    let mut cache = LayoutCache::new();
    let body = Rect::new(0, 0, 80, 24);
    let running = project_with("proj", vec![session(State::Running, None)]);
    let first = cache.get_or_compute(&[running], body);
    assert_eq!(first.regions[0].tiles[0].weight, WEIGHT_RUNNING);

    let needs_you = project_with("proj", vec![session(State::NeedsYou, Some(1))]);
    let second = cache.get_or_compute(&[needs_you], body);
    assert_eq!(
        second.regions[0].tiles[0].weight, WEIGHT_NEEDS_YOU,
        "running<->needs-you must force a fresh layout with the updated weight"
    );
}

#[test]
fn layout_cache_ignores_question_to_plain_needs_you_transition() {
    // The question sub-badge is not a named trigger, and shares the
    // same base weight, so a stale reuse here is harmless by design.
    let mut cache = LayoutCache::new();
    let body = Rect::new(0, 0, 80, 24);
    let question = project_with("proj", vec![session(State::Question, Some(1))]);
    let first = cache.get_or_compute(&[question], body);
    let plain = project_with("proj", vec![session(State::NeedsYou, Some(1))]);
    let second = cache.get_or_compute(&[plain], body);
    assert_eq!(first.regions[0].region.raw, second.regions[0].region.raw);
}

#[test]
fn layout_cache_recomputes_on_resize() {
    let mut cache = LayoutCache::new();
    let project = project_with("proj", vec![session(State::Running, None)]);
    let first = cache.get_or_compute(std::slice::from_ref(&project), Rect::new(0, 0, 80, 24));
    let second = cache.get_or_compute(&[project], Rect::new(0, 0, 40, 12));
    assert_ne!(first.regions[0].region.raw, second.regions[0].region.raw);
}



