# STATE — dashboard-native-quota

Goal: port OpenQuota's 3 providers into the dashboard's own poller (design doc
already advisor-approved). **M1 complete** — T01/T02/T03/T04/T05/T06 all
gated and integrated onto `feature/dashboard-native-quota`, last commit
`c15a7e9` (T04 gate record). Full suite green: 479 lib tests. All worktrees
cleaned up and merged branches deleted; only the main tree remains. Active
agents: `advisor` (Sol, persistent) — everyone else idle/done, no agents
currently running. Open escalations: none. Deferred count: 3
(`interactions.md` R8 binding edit; `Transport(String)` undocumented
permitted-sources; old `quota::QuotaWindow` name-shadow until M2 — all in
`deferred.md`).

## Open advisor items (raised-by / item / status / closed-in)

Kept so neither side reconstructs the open set from message history.

| # | Raised | Item | Status | Closed in |
|---|---|---|---|---|
| 1 | advisor | Scoping items 1,2,4,5,6 | closed | PLAN.md (3 fixes: ground truth, smoke-check required, git no-commit-before-gate) |
| 2 | advisor | Delivery profile item 7 (refuted arithmetic, row-state count, R5/R7 citation, R10.1 split, assumption posture, Reject carve-out) | closed | delivery-profile.md v4, explicitly approved by Ajeesh 2026-09-07 |
| 3 | advisor | WindowKind `Other` two-payload collision | closed | decisions.md (WindowKey::Named/Duration), T01 rework, independently re-verified by t01-reviewer (pending its report) |
| 4 | advisor | `refresh` token as a second, undeserialized secret | closed | contracts/T03 (refresh field excluded); confirmed T01 unaffected (never touches opencode JSON) |
| 5 | advisor | Design-doc-vs-decisions.md precedence for gate reviews | closed | PLAN.md precedence line |
| 6 | advisor | `deferred.md` entry for `interactions.md`, not just PLAN.md | closed | deferred.md |
| 7 | advisor | `NoDataYet` absent from PLAN's scope statement / T05 "5-state" language | closed | PLAN.md Boundaries + decomposition table, contracts/T05, contracts/T06 |
| 8 | advisor | Ground truth missed global `~/.claude/CLAUDE.md` (golden-render policy vs. commit-per-gate policy) | closed | PLAN.md ground-truth section: T06 never commits `renders/*.txt` |
| 9 | advisor | STATE.md deferred count stale (said 0) | closed | this file, now 1 |
| 10 | advisor | Open-advisor-items list should live in STATE.md, not message history | closed | this table |
| 11 | advisor | Gate 1 needs derive lists + hand-written Debug bodies, not field shapes; gate rests on t01-reviewer's independent finding, not foundation-coder's self-report | in progress | t01-reviewer running, findings arriving |
| 12 | advisor | `NoDataYet`'s `last_success_at==None` guard must apply in every `RowState`, not just Active (Paused-before-first-success, Unusable-forever both hit it) | closed | contracts/T05, T06, decisions.md |
| 13 | t01-reviewer | R7 FAIL: `ParseError::InvalidJson`/`DiscoverError::SchemaMismatch` store `serde_json::Error.to_string()`, echoes raw input on data-type errors — design §6's own "safe by default" claim is refuted, not just T01's bug | closed | fixed: shared `JsonLocation{line,column}` + `SchemaMismatchReason` enum, no serde `.to_string()`/`Display` anywhere; empirical PROBE output confirmed |
| 14 | t01-reviewer | `WindowKey::Named(&'static str)` can't hold a name not known at compile time — same defect class as the original Fable bug | closed | `Cow<'static, str>`, verbatim type received |
| 15 | t01-reviewer | `BearerToken`/`Credential`/`DiscoveredAccount` fields `pub` — defeats "by construction" claim, not a style nit per advisor | closed | fields private, `pub(crate)` constructor/accessor added, doc comment softened to match actual guarantee |
| 16 | advisor | Gate must not rest on foundation-coder's self-audit of the rework — t01-reviewer needs a scoped second pass against the actual reworked files, with printed empirical test output as evidence, not "test passes" | closed | second pass done: #13/#14/#17/#18 confirmed fixed on disk, field privacy verified (not just described), full-crate test output pasted (465 passed, 0 failed), verbatim types + Debug bodies received. 4 non-blocking residuals noted (below), sent to advisor for gate-1 verdict |
| 20 | t01-reviewer | 4 non-blocking residuals from second pass: (a) `StoreUnreadable(String)` safe by doc/test, not by type; (b) `Transport(String)` undocumented permitted-sources; (c) `DiscoveredAccount` fields still `pub` (not a leak — sealed one level down by `BearerToken`, but description was imprecise); (d) old `quota::QuotaWindow` name-shadow, now safer since differing `period_seconds` types fail a wrong import at compile time | closed | delivery-profile.md v4 and Sol review, 2026-09-07 |
| 17 | t01-reviewer | `fetch()` is sync; design calls for async HTTP | closed | `async-trait`, `async fn fetch`, `discover`/`parse` stay sync; `cargo check`/`test -p dashboard` clean, 19/19 |
| 18 | t01-reviewer | `period_seconds: i64` vs `WindowKey::Duration(u64)` type mismatch | closed | `period_seconds` changed to `u64` |
| 19 | t01-reviewer | Old `quota::QuotaWindow` (mod.rs) shadows new `model::QuotaWindow` during cutover | noted, no action | resolves at M2 when old code is removed |

## Tasks (this milestone)
- T01 foundation types — **gated and committed** (`d829da0`). Two independent
  reviewer passes, 465 tests, advisor-approved. gates/T01-report.md.
- T02 ClaudeProvider — **gated and integrated** (`e77892f`). Bare gate,
  verified independently (395 lib tests, clean check/clippy). gates/bare.md.
  Self-recovered from the worktree-base bug via `git merge --ff-only`.
- T03 opencode shared + OpenCodeGoProvider — **gated and integrated**
  (`fe3f938`). Bare gate, verified independently: no `refresh` field on
  `CredentialValue` (read the struct), no serde/sqlite Display leak (grepped
  every `.to_string()` call), 446 lib tests. gates/bare.md. Self-recovered
  from the worktree-base bug.
- T04 CodexProvider — running (`t04-coder`, worktree-isolated, bare gate,
  briefed to self-check its worktree base before starting)
- T05 scheduler — **gated and integrated** (`8d935b3`). Reviewed
  (t05-reviewer, opus): full conformance, no residuals, stale-arithmetic
  re-derived independently and confirmed, Unusable-recheck judgment call
  traced to design §6 text and accepted. gates/T05-report.md.
- T06 render layer — **gated and integrated** (`6388660`). Bare gate,
  verified independently (460 lib tests, clean check/clippy). Found and
  fixed a real pre-existing bug (opencode-go's 11-char name width collision).
  gates/bare.md. Transitional: `shell/app.rs` still feeds `render()` an
  empty `Vec<AccountQuota>` until M2 wires T05's scheduler channel — in
  scope for M2 already, not a new gap.
- T04 CodexProvider — **gated and integrated** (`6e7e649`). Bare gate,
  verified independently (479 lib tests, clean check/clippy, duration-not-
  slot rule read directly in `classify_slot`). gates/bare.md.
  Self-recovered from the worktree-base bug (fourth and last agent to hit
  it, fast-forward merge, no manual copying). **This closes M1.**

## Infra bug found and fixed (2026-09-06, this turn)
Worktree spawn defaulted to `main` instead of `feature/dashboard-native-quota`
for 3 of 4 agents (`t05-coder`, `t03-coder`, `t06-coder` — all cut from
9dca880/main, missing T01 entirely); only `t02-coder` got the correct base
(2d53dc5). Fixed per-agent: `t05-coder` merged the feature branch in on
instruction; `t03-coder` did the same after being warned (had briefly tried
a hand-copy workaround first, correctly discarded it); `t06-coder` caught
and fixed it itself before reporting, creating
`feature/dashboard-native-quota-t06` off the correct tip. t05-coder's
self-report-and-hold (rather than guessing) was the right call. Watch for
this on any future worktree spawn in this run — verify
base branch before trusting a worktree agent's build output.

## Next action — M2 decomposition (2026-09-07)
M1 is fully gated, integrated, committed, worktree-cleaned, and approved by
Ajeesh after Sol's advisor review. M2 may now begin with its Decomposition:
registry wiring (wire T05's scheduler + all four providers into
`shell/app.rs`'s `quota_rx`, replacing the transitional empty `Vec` T06
left), remove old `quota/{mod,store}.rs`, whole-crate build/test, and the
**required** runtime smoke check (dashboard run live, showing real rows for
this machine's actual accounts — not optional, PLAN.md is explicit). Only
after that does the run close.
