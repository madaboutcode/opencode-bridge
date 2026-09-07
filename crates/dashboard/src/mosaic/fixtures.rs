//! Representative `SessionSnapshot`/`NamingClaimMap` scenarios for this
//! module's own tests and for the `mosaic_dump` example's render evidence
//! (T11 contract, acceptance criterion 5: capture evidence at the R5.8
//! design center, a zero-active case, a below-40x12 case, and a
//! single-low-weight-project sliver check). Plays the role the spike's
//! `fixture.rs` played, except built from the real `SessionSnapshot`/
//! `NamingClaimMap` types instead of throwaway fixture structs — this is
//! what a real `HarnessAdapter` + T10's claim map would hand a caller,
//! shaped by hand instead of by a live opencode server.
//!
//! `#[cfg(any(test, feature = "mosaic-fixtures"))]` gates aren't used here
//! deliberately: this module has no opencode-specific knowledge (T11
//! contract, acceptance criterion 6 applies to it too), so there's no
//! encapsulation reason to hide it behind a feature flag, and the
//! `mosaic_dump` example needs it visible as an ordinary crate item.

use chrono::{TimeZone, Utc};

use crate::naming::{LiveSession, NamingClaimMap};
use crate::quota::model::{Account, AccountQuota, QuotaWindow, RowState, WindowKind};
use crate::snapshot::{
    AttentionState, HarnessKind, NeedsKind, ProjectId, SessionId, SessionSnapshot, Timestamp,
};
use std::path::PathBuf;

const KIND: HarnessKind = HarnessKind("fixture");

fn sid(id: &str) -> SessionId {
    SessionId::new(KIND, id)
}

fn pid(path: &str) -> ProjectId {
    ProjectId::from_canonical(PathBuf::from(path))
}

fn ms_ago(now: Timestamp, secs: i64) -> Timestamp {
    Timestamp::from_epoch_millis(now.epoch_millis() - secs * 1000)
}

struct Builder {
    now: Timestamp,
    sessions: Vec<SessionSnapshot>,
    live: Vec<LiveSession>,
}

impl Builder {
    fn new(now: Timestamp) -> Self {
        Self {
            now,
            sessions: vec![],
            live: vec![],
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn push(
        &mut self,
        project: &str,
        id: &str,
        parent: Option<&str>,
        attention: AttentionState,
        current_action: Option<&str>,
        wire_title: Option<&str>,
        final_assistant_text: Option<&str>,
        last_user_prompt: Option<&str>,
        files_touched: Vec<&str>,
        recent_actions: Vec<&str>,
        created_secs_ago: i64,
    ) -> &mut Self {
        let created_at = ms_ago(self.now, created_secs_ago);
        self.sessions.push(SessionSnapshot {
            session_id: sid(id),
            project_id: pid(project),
            parent_id: parent.map(sid),
            attention,
            current_action: current_action.map(String::from),
            wire_title: wire_title.map(String::from),
            final_assistant_text: final_assistant_text.map(String::from),
            last_user_prompt: last_user_prompt.map(String::from),
            files_touched: files_touched.into_iter().map(String::from).collect(),
            recent_actions: recent_actions.into_iter().map(String::from).collect(),
            created_at,
            last_updated: self.now,
        });
        if parent.is_none() {
            self.live.push(LiveSession {
                project_id: pid(project),
                session_id: sid(id),
                created_at,
            });
        }
        self
    }

    /// Overrides a top-level session's harness after the fact, used only
    /// to give the design-center fixture one Claude-harness session (task
    /// C: `palette::harness_glyph` needs a non-`"fixture"` harness on
    /// screen to prove the `❊` title-row icon actually renders). Rewrites
    /// both the stored `SessionSnapshot::session_id` and the matching
    /// `LiveSession` this builder queued for claiming — the two must stay
    /// in lockstep or `NamingClaimMap` resolves a nickname for a session
    /// id that no longer matches anything in `self.sessions`.
    fn set_harness(&mut self, id: &str, harness: HarnessKind) -> &mut Self {
        let old_id = sid(id);
        let new_id = SessionId::new(harness, id);
        for s in &mut self.sessions {
            if s.session_id == old_id {
                s.session_id = new_id.clone();
            }
            // Keep any subagent's parent_id pointing at the renamed
            // session, or `view::build_projects`' child lookup (keyed by
            // exact `SessionId` equality) silently drops it from the
            // parent's `subs` list.
            if s.parent_id.as_ref() == Some(&old_id) {
                s.parent_id = Some(new_id.clone());
            }
        }
        for l in &mut self.live {
            if l.session_id == old_id {
                l.session_id = new_id.clone();
            }
        }
        self
    }

    fn finish(self) -> (Vec<SessionSnapshot>, NamingClaimMap, Timestamp) {
        let mut naming = NamingClaimMap::new();
        naming.claim_batch(self.live);
        (self.sessions, naming, self.now)
    }
}

/// `overview.md` R5.8's design center: ~4 projects, ~2 sessions each (8
/// sessions total), including one subagent and one idle-only project (to
/// exercise the footer's `hidden: <name> (N idle)` line alongside the main
/// packing).
pub fn design_center() -> (Vec<SessionSnapshot>, NamingClaimMap, Timestamp) {
    let now = Timestamp::from_epoch_millis(1_000_000_000);
    let mut b = Builder::new(now);

    b.push(
        "/repo/web-dashboard",
        "wd-1",
        None,
        AttentionState::NeedsYou {
            kind: NeedsKind::Question,
            turn_ended: ms_ago(now, 9 * 60),
        },
        None,
        Some("Add multiple code titles with edit support"),
        Some("I found three candidates for removal. Which file would you like me to delete?"),
        Some("Clean up the old title components and remove whatever's unused"),
        vec![],
        vec!["grep: LegacyTitle", "read: LegacyTitle.tsx"],
        20 * 60,
    );
    b.push(
        "/repo/web-dashboard",
        "wd-2",
        None,
        AttentionState::Running {
            turn_started: ms_ago(now, 3 * 60),
        },
        Some("editing: render.rs"),
        Some("Reviewing dashboard requirements doc for session card layout"),
        None,
        Some("Fold the brainstorm learnings back into the requirements doc"),
        vec!["requirements.md", "render.rs"],
        vec!["read: requirements.md", "grep: R5.2", "shell: cargo build"],
        30 * 60,
    );
    b.push(
        "/repo/web-dashboard",
        "wd-2-sub",
        Some("wd-2"),
        AttentionState::Running {
            turn_started: ms_ago(now, 60),
        },
        Some("editing: layout.rs"),
        None,
        None,
        None,
        vec![],
        vec![],
        60,
    );
    // The one running session with a subagent doubles as this fixture's
    // Claude-harness case (task C) — proves `palette::harness_glyph`'s
    // `❊` actually reaches the title row, not just the "fixture" harness
    // string every other session here carries.
    b.set_harness("wd-2", HarnessKind("claude"));

    b.push(
        "/repo/infra-tools",
        "it-1",
        None,
        AttentionState::NeedsYou { kind: NeedsKind::Question, turn_ended: ms_ago(now, 6 * 60) },
        None,
        Some("Apply terraform destroy for staging, are you sure?"),
        Some("terraform plan -destroy reports 12 resources in staging. Confirm destroy of 12 resources?"),
        Some("tear down staging, we're rebuilding it from the new module"),
        vec![],
        vec!["shell: terraform init", "shell: terraform plan -destroy"],
        40 * 60,
    );
    b.push(
        "/repo/infra-tools",
        "it-2",
        None,
        AttentionState::Idle {
            last_update: ms_ago(now, 51 * 60),
        },
        None,
        Some("Rewrite deploy script"),
        Some("Rewrote deploy.sh as deploy/run.py with --dry-run."),
        Some("rewrite the deploy script in python with a dry run flag"),
        vec![],
        vec![],
        90 * 60,
    );

    b.push(
        "/repo/mobile-app",
        "ma-1",
        None,
        AttentionState::Running {
            turn_started: ms_ago(now, 6 * 60),
        },
        Some("editing: NotificationManager.swift"),
        Some("Fix push notification token refresh"),
        None,
        Some("Push tokens go stale after the app is backgrounded for a day; fix the refresh path"),
        vec!["NotificationManager.swift", "TokenStore.swift"],
        vec!["grep: didRegister", "read: AppDelegate.swift"],
        25 * 60,
    );
    b.push(
        "/repo/mobile-app",
        "ma-2",
        None,
        AttentionState::NeedsYou {
            kind: NeedsKind::Nudge,
            turn_ended: ms_ago(now, 60),
        },
        None,
        Some("Update app icon assets"),
        Some("Regenerated all 18 icon sizes. Done."),
        Some("update the app icon from the new 1024 png in Design/"),
        vec![],
        vec![],
        15 * 60,
    );

    b.push(
        "/repo/scratch-cli",
        "sc-1",
        None,
        AttentionState::Running {
            turn_started: ms_ago(now, 45),
        },
        Some("shell: cargo bench"),
        Some("Prototype a faster arg parser"),
        None,
        Some("try a hand-rolled parser and bench it against clap"),
        vec!["src/args.rs"],
        vec!["read: src/main.rs", "write: src/args.rs"],
        10 * 60,
    );

    // Idle-only project — excluded from region packing (R5.1), appears
    // only in the footer's `hidden:` line.
    b.push(
        "/repo/docs-site",
        "ds-1",
        None,
        AttentionState::Idle {
            last_update: ms_ago(now, 40 * 60),
        },
        None,
        Some("Fix broken anchor links"),
        Some("Fixed."),
        None,
        vec![],
        vec![],
        120 * 60,
    );

    b.finish()
}

/// R9: every session idle — nothing active in the current window.
pub fn zero_active() -> (Vec<SessionSnapshot>, NamingClaimMap, Timestamp) {
    let now = Timestamp::from_epoch_millis(1_000_000_000);
    let mut b = Builder::new(now);
    b.push(
        "/repo/web-dashboard",
        "wd-1",
        None,
        AttentionState::Idle {
            last_update: ms_ago(now, 25 * 60),
        },
        None,
        Some("Add multiple code titles with edit support"),
        None,
        None,
        vec![],
        vec![],
        60 * 60,
    );
    b.push(
        "/repo/infra-tools",
        "it-1",
        None,
        AttentionState::Idle {
            last_update: ms_ago(now, 40 * 60),
        },
        None,
        Some("Rewrite deploy script"),
        None,
        None,
        vec![],
        vec![],
        90 * 60,
    );
    for i in 0..4 {
        b.push(
            "/repo/mobile-app",
            &format!("ma-{i}"),
            None,
            AttentionState::Idle {
                last_update: ms_ago(now, (30 + i * 5) * 60),
            },
            None,
            Some("Localize onboarding screens"),
            None,
            None,
            vec![],
            vec![],
            (100 + i * 10) * 60,
        );
    }
    b.finish()
}

/// One project with a single low-weight (idle-excluded-none, one active)
/// session against a much heavier one — a sliver check: R5's squarify pass
/// must not draw the light project as an unreadable sliver (`layout.md`
/// R5.5's minimum sizes / `squarify.rs`'s own "no sliver bars" guarantee).
pub fn single_low_weight_project() -> (Vec<SessionSnapshot>, NamingClaimMap, Timestamp) {
    let now = Timestamp::from_epoch_millis(1_000_000_000);
    let mut b = Builder::new(now);
    for i in 0..6 {
        b.push(
            "/repo/big-monorepo",
            &format!("bm-{i}"),
            None,
            AttentionState::Running {
                turn_started: ms_ago(now, (i + 1) * 60),
            },
            Some("running: bazel build //..."),
            Some("Build the monorepo"),
            None,
            None,
            vec![],
            vec!["shell: bazel build //...", "shell: bazel test //..."],
            (i + 1) * 120,
        );
    }
    b.push(
        "/repo/tiny-service",
        "ts-1",
        None,
        AttentionState::Running {
            turn_started: ms_ago(now, 30),
        },
        Some("shell: cargo check"),
        Some("Bump lockfile"),
        None,
        None,
        vec![],
        vec![],
        30,
    );
    b.finish()
}

/// A session window's period, OpenQuota's own `periodSeconds` for the
/// `session` quota id (5 hours).
const SESSION_PERIOD_SECONDS: i64 = 18_000;

/// A weekly window's period, OpenQuota's own `periodSeconds` for the
/// `weekly` quota id (7 days).
const WEEKLY_PERIOD_SECONDS: i64 = 604_800;

/// The quota band's design-center fixture (`tasks/2026-09-06-dashboard-
/// quota-band.design.md` §2): 4 providers, matching the design's own
/// mockup values — claude at 60%/27%, codex at 0%/17%, opencode at
/// 0%/100%, and a second Codex account (`codex@a53ea916`) at 0%/58%.
/// `now` must be [`design_center`]'s own fixed `Timestamp` — the
/// `resets_at_ms` values below are chosen relative to it so the rendered
/// countdowns read exactly `1h03` / `1d11h` / `5h` / `4d19h` / `4h59` /
/// `1d03h` / `5h` / `3d07h`, matching the task brief's required render
/// evidence. Every provider is fresh (`refreshed_at_ms` equals `now`), so
/// none of them render the `stale` suffix here.
///
/// Every window also carries a realistic `period_seconds` (5h sessions,
/// 7d weeklies) so `quota_band::fill_color`'s pace-based amber has an
/// `elapsed_fraction` to compare each window's percent against, not just
/// `None`'s percent-only fallback.
///
/// The two Codex accounts carry account labels (`"biztier"`/
/// `"littleluck"`, the two accounts on the machine this fixture is
/// modelled on) so the render shows them in place of `codex`/`codex 2` —
/// `quota_band::display_name`'s label rule. `"littleluck"` (10 chars) is
/// exactly `NAME_WIDTH - 1`, so it renders whole with one real padding
/// space after it — the case `NAME_WIDTH`'s own doc comment says it was
/// widened to fit. Claude has only one account here, so it never shows a
/// label even though a real one has one (see `display_name`'s own doc
/// comment for why).
///
/// T06 update: rebuilt on `AccountQuota` (T01's provider-agnostic shape),
/// with each account's `windows` map carrying both `WindowKind::Session` and
/// `WindowKind::Weekly` entries so the fixture renders correctly in either
/// toggle mode, not just the session-mode default.
pub fn quota_band_design_center(now: Timestamp) -> Vec<AccountQuota> {
    let now_ms = now.epoch_millis();
    let at = |in_ms: i64| Utc.timestamp_millis_opt(now_ms + in_ms).single();
    let windows = |session_pct: f32,
                   session_in_ms: i64,
                   weekly_pct: f32,
                   weekly_in_ms: i64|
     -> std::collections::HashMap<WindowKind, QuotaWindow> {
        let mut m = std::collections::HashMap::new();
        m.insert(
            WindowKind::Session,
            QuotaWindow {
                used_percent: session_pct,
                resets_at: at(session_in_ms),
                period_seconds: SESSION_PERIOD_SECONDS as u64,
                status: crate::quota::model::QuotaWindowStatus::Available,
            },
        );
        m.insert(
            WindowKind::Weekly,
            QuotaWindow {
                used_percent: weekly_pct,
                resets_at: at(weekly_in_ms),
                period_seconds: WEEKLY_PERIOD_SECONDS as u64,
                status: crate::quota::model::QuotaWindowStatus::Available,
            },
        );
        m
    };
    vec![
        AccountQuota {
            account: Account {
                provider_id: "claude",
                account_key: "claude".to_string(),
                label: None,
            },
            windows: windows(60.0, 3_780_000, 27.0, 126_000_000),
            state: RowState::Active,
            last_success_at: Some(Utc.timestamp_millis_opt(now_ms).single().expect("valid ms")),
        },
        AccountQuota {
            account: Account {
                provider_id: "codex",
                account_key: "biztier".to_string(),
                label: Some("biztier".to_string()),
            },
            windows: windows(0.0, 18_000_000, 17.0, 414_000_000),
            state: RowState::Active,
            last_success_at: Some(Utc.timestamp_millis_opt(now_ms).single().expect("valid ms")),
        },
        AccountQuota {
            account: Account {
                provider_id: "opencode-go",
                account_key: "opencode-go".to_string(),
                label: None,
            },
            windows: windows(0.0, 17_940_000, 100.0, 97_200_000),
            state: RowState::Active,
            last_success_at: Some(Utc.timestamp_millis_opt(now_ms).single().expect("valid ms")),
        },
        AccountQuota {
            account: Account {
                provider_id: "codex",
                account_key: "a53ea916".to_string(),
                label: Some("littleluck".to_string()),
            },
            windows: windows(0.0, 18_000_000, 58.0, 284_400_000),
            state: RowState::Active,
            last_success_at: Some(Utc.timestamp_millis_opt(now_ms).single().expect("valid ms")),
        },
    ]
}
