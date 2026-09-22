# T08 — gate report

**Conformance:** yes — the reviewer's explicit verdict was **YES**: the contract's acceptance criteria are satisfied, with the throwaway render inspection and the scoped checks as evidence.
**Calibration:** delivery profile version 1 · contract version 1 · Review Frame version 1 ("As of: contract version 1")
**Passes:** 1
**Residuals:** none
**Challenges:** none
**Contested:** none

## Reviewer identity and binding

| | |
|---|---|
| Reviewer agent | `T8Implementer.T08ReviewerLuna` (transcript `history://T8Implementer.T08ReviewerLuna`) |
| Reviewer binding | registered agent `luna-high` — frontmatter `model: "@luna"` resolves through `modelRoles.luna` to **`openai-codex/gpt-5.6-luna:xhigh`**, the user-selected binding. `task.agentModelOverrides` has no `luna-high` entry, so the deprecated `openai-codex-2` account was not used. Its self-reported route was provider `openai-codex`, model `gpt-5.6-luna`; it launched clean with no `usage_limit` failure. Raw model strings are rejected by task preflight, so the registered agent name was the route. |
| Implementer | `T8Implementer` — `deepseek-flash` (distinct instance; never the reviewer) |
| Spawn timing | Spawned before implementation; its first reply was the readiness acknowledgment `READY FOR REVIEW` and carried no finding |
| Lens | `code-quality`, read and applied by the reviewer |
| Binding sources given at spawn | contract file path and delivery-profile path only — no re-inlined text, no suspected defects, no checklist |
| Workspace | `/Users/ajeesh/Library/Application Support/workspace-manager/79671c27-omp-t8`, branch `omp-t8` (source checkout never edited) |

Frame checked before coding: the contract declares **contract version 1** and its Review Frame declares **"As of: contract version 1"** — they match. The profile the contract names is `delivery-profile.md` **version 1** and was read directly. The reviewer was told the frame governs disposition and budget only and may not suppress discovery; it raised no profile or Frame challenge.

## Evidence

Throwaway only — no project-wide build, test, lint, or format was run, and no committed test was added (T09 owns committed tests).

| Command (scoped) | Result |
|---|---|
| `cargo check -p dashboard --all-targets` | green — one pre-existing warning: `unused variable: omp_reporter` at `main.rs:86` (T06's stored T7 seam, unrelated to this hunk) |
| `cargo test -p dashboard --lib header_` | 4 passed, 0 failed — the existing committed header cases (`header_renders_live_health_with_shape_and_text`, `header_renders_degraded_health`, `header_renders_off_health_including_unavailable_second_instance`, `header_drops_health_group_atomically_when_narrow`) all still hold |
| throwaway `crates/dashboard/tests/t08_throwaway_header.rs` (deleted; never committed) | 6 passed, 0 failed |

The throwaway file drove the public `mosaic::draw` into a `ratatui::TestBackend` and asserted on the real header row (row 0) across widths 40..=150, so every claim below is about cells the TUI would actually emit — not about internals.

| Case | Demonstrated |
|---|---|
| `wide_header_shows_all_three_pairs_with_exact_labels` | at width 150: `● opencode   ● claude   ● omp` while listening, `● opencode   ● claude   ○ omp-off` while unavailable, with no stray label of the other state; `◐ opencode-degraded   ○ claude-off   ● omp` shows the pair is independent of the other two being degraded/off |
| `omp_pair_uses_existing_palette_colors_and_bold` | both labels are byte-exact (`● omp` 5 cells, `○ omp-off` 9 cells), every glyph cell `palette::STATUS_RUNNING` / `palette::TEXT_DIM` respectively, all BOLD — no new color or glyph |
| `omp_change_cannot_alter_opencode_or_claude_pairs` | the omp pair ends in the same column for both states (exclusive end 149 at width 150: on `144+5`, off `140+9`) and flush against the one-column right margin; the opencode and claude cell runs are identical in content, color, and boldness across both renders; the whole right block's reflow is exactly the 4-cell label delta and nothing more; order and the three-space gaps are untouched; the counts block content is identical |
| `omp_pair_is_omitted_atomically_at_its_fit_boundary` | measured fit boundaries: the health block first renders at width **51**, the `omp` pair at **59**, the `omp-off` pair at **63** (`59 + 4`, the label delta). At each boundary the pair ends flush (`ends_with("● omp ")` / `ends_with("○ omp-off ")`); below it no `omp`, `omp-`, glyph-only, or clipped fragment appears at any width, and presence is exactly `width >= boundary` over the full 40..=150 sweep. At width 58 the frame still ends `● claude ` — the two pre-existing pairs and the alignment survive the omission |
| `whole_health_block_still_drops_atomically_before_omp_does` | below width 51 the entire health block disappears together with no orphaned glyph, the counts stay intact, and the frame is byte-identical to `health: None` at the same width; no health text appears at any width below 51 |
| `header_alignment_and_health_none_are_preserved` | at widths 40, 55, 70, 95, 150 every row is exactly `width` cells with exactly one trailing margin column and the counts block ending flush at `width - 2`; the counts block is a fixed 26-cell string in every frame; `health: None` renders no health text and is byte-identical to a frame whose health was legitimately dropped |

Cross-check of the boundaries against the width arithmetic in the hunk: counts 26 + gap 3 + `● opencode   ● claude` 21 = 50, so width 51; adding `   ● omp` gives 58 → 59; adding the three extra off cells gives 62 → 63. The strict `<` comparison and the one-column margin are the pre-existing relation, unchanged by this hunk.

## Hunk (exact)

The complete production change — nothing else in any file was touched, and no file other than `crates/dashboard/src/mosaic/mod.rs` was edited:

```rust
use crate::health::{ClaudeState, HealthSnapshot, OmpState, OpencodeState};
```

```rust
        let omp = match snapshot.omp_state {
            OmpState::Listening => ("● omp", palette::STATUS_RUNNING),
            OmpState::Unavailable => ("○ omp-off", palette::TEXT_DIM),
        };
        (opencode, claude, omp)
    });
    let health_len = health_parts.map(|(opencode, claude, _omp)| {
        opencode.0.chars().count() + gap.len() + claude.0.chars().count()
    });
    let omp_len = health_parts.map(|(_, _, omp)| omp.0.chars().count());
    let show_health =
        health_len.is_some_and(|len| count_len + gap.len() + len < rect.width as usize);
    // The omp pair is admitted only once its own complete text plus the gap
    // separating it from the claude pair also fits, so narrowing can only
    // drop it whole — never leave a clipped `omp`/`omp-` tail behind.
    let show_omp = if show_health {
        let omp_len = omp_len.expect("show_health implies health parts");
        count_len + gap.len() + health_len.unwrap() + gap.len() + omp_len < rect.width as usize
    } else {
        false
    };
    let right_len = count_len
        + if show_health {
            gap.len() + health_len.unwrap()
        } else {
            0
        }
        + if show_omp {
            gap.len() + omp_len.unwrap()
        } else {
            0
        };
```

```rust
            let (opencode, claude, omp) = health_parts.expect("show_health implies health parts");
            spans.extend([
                // … existing opencode and claude spans unchanged …
            ]);
            if show_omp {
                spans.extend([
                    Span::raw(gap),
                    Span::styled(
                        omp.0,
                        Style::new().fg(omp.1).add_modifier(Modifier::BOLD),
                    ),
                ]);
            }
```

The `rect.width == 0` early return, the left title, the counts spans, the opencode/claude mappings, and every other function in the file are byte-unchanged.

## Behavior and scope checks

- **Atomicity** — the omp pair is admitted as one boolean and drawn as one span plus its preceding gap; there is no code path that draws part of it. `health: None` short-circuits before either flag is computed.
- **Independence** — `show_omp` is derived only from the omp label's own width and the width already consumed by the counts and the two earlier pairs; the omp match arms write no shared state and reorder nothing. The other two mappings and the counts block are untouched by the diff.
- **Alignment** — `right_len` still ends flush at `rect.width - 1` through the unchanged `x = rect.x + rect.width - right_len as u16 - 1` and the unchanged `right_len < rect.width` guard; the omp contribution is added to `right_len` only when it is also rendered, so the two can never disagree.
- **No fallback for unknown state** — `OmpState` is a closed two-variant enum and the new match is exhaustive with no wildcard arm, so no third label can exist.
- **Scope** — no separate omp-only draw pass, no new palette constant, no change to `HealthSnapshot`, the health model, layout/card/footer, tests, or any other file.
- **Committed tests** — none added. `mosaic/mod_tests.rs` was left untouched (T09 owns it); the four existing header cases pass unchanged because they assert `contains`-style substrings and the widths they use either admit or drop the whole health block under the pre-existing rule.

## Findings and dispositions

The reviewer raised **no source findings** (no P0/P1/P2/P3) and returned an explicit conformance verdict of **YES** on pass 1, so nothing was fixed, skipped, deferred, or rejected, and no classification was contested.

For auditability: the reviewer's three pass-1 objections were all against my throwaway *test* assertions, not the source — a None-parity substring that ignored the legitimate left-title overlap at width 55, an off-by-one index for the last non-margin cell, and an absolute-cell comparison that ignored the right-alignment reflow. All three were fixed in the throwaway harness (now deleted); the source hunk was never adjusted for them. In one of those replies the reviewer stated the on/off labels end one column apart; measurement shows they end in the same column (`144 + 5 == 140 + 9 == 149`), which is what the corrected assertion now pins. Recorded because it is a reviewer claim, not a source defect.

## Deferred

None. `deferred.md` is unchanged and therefore not part of this commit — no finding was credible-but-out-of-scale, so there is nothing to append.

## Final verdict

**PASS.** One pass, clean: no defect above the depth line, no residual, no deferred or rejected finding, no profile or Frame challenge, no contested classification. The loop closed on pass 1, so no pass-2 verification was needed.

## Commit

**Commit:** `pending bookkeeper reconciliation`

The report is staged inside the T08 commit itself and deliberately records no self-hash: the commit is created as `T08: add omp header status` and left unamended, and the bookkeeper reconciles the hash afterwards. Exactly two paths were staged — `crates/dashboard/src/mosaic/mod.rs` and this report — with no `git add -A`/`-u`. `deferred.md` was verified unchanged and so is not staged. The workspace's pre-existing dirt (`docs/specs/CLAUDE.md`, `docs/specs/README.md`, `PLAN.md`'s bookkeeper run-log, the untracked spec/spike files) was left untouched and uncommitted, and the throwaway test harness was deleted before staging. This report is mirrored byte-for-byte into the source run-dir `gates/` directory after the commit.
