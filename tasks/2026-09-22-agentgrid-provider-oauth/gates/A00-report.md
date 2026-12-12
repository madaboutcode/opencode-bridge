# A00 — structural contract review report

**Conformance:** no — distinct reviewer `architect.contract-reviewer` (`luna-high`) explicitly found the six-contract set not accepted for implementation handoff because the approved delivery profile requires later load/refresh while its exact CLI-only command boundary supplies no reachable shipped invocation. All source-structural findings are fixed; this authority conflict requires a profile/scope decision before sealing T05/T06a or starting implementation.

**Calibration:** delivery profile version 4 · contracts T01/T02/T03/T04/T05/T06a version 1 · Review Frames not yet authored

**Passes:**

1. `luna-high` pass 1 found: missing `chrono` serde feature; no reachable shipped load/refresh invocation; Claude production-origin rule conflicting with its deterministic endpoint seam; and missing explicit refreshed-credential validation before replacement. The architect accepted every finding.
2. `luna-high` pass 2 confirmed closed: T01 owns `chrono = { version = "0.4", features = ["serde"] }`; T03 distinguishes exact production authority from HTTPS-loopback authorization test URLs and T06a fixes the test schemes; T05 calls `fresh.validate()` before any replace and T06a proves invalid-result preservation; T01 now explicitly tests the identity-label length/control invariants. Reviewer confirmed the shipped load/refresh invocation finding is the sole residual and kept the conformance verdict **NOT ACCEPTED**. No third pass was requested or run.

**Residuals:** P1 — authoritative workflow/entry-point conflict. Delivery profile v4 lines 7 and 13 and PLAN refresh/live-smoke acceptance require later load/refresh and ordinary reload. The authoritative CLI surface contains only `login-claude`, `login-openai`, and `logout <claude|openai> [account-email]`; OAuth account management is CLI-only; normal TUI/JSON/hook/quota/adapter behavior must remain unchanged. T05 can expose and deterministically prove `load_accounts`, and login can verify an immediate post-save ordinary reload, but no later user action can invoke expiry-aware refresh. Inventing a fourth command, refreshing during unrelated logout, or adding normal-startup/TUI side effects would contradict approved scope rather than resolve it. Required resolution: user-approved delivery-profile/decision amendment that either (a) names an allowed shipped caller/command for load+refresh, or (b) explicitly narrows version 4's “later load/refresh” to a library-only deterministic seam and revises T06b's ordinary-load evidence boundary. Until then T05/T06a are not sealable and T01–T04 should not begin because their public interface is calibrated to the unresolved join.

**Challenges:** the contract review challenges delivery profile v4's simultaneous later-refresh requirement and closed CLI/no-normal-mode-change boundary. This is not an implementation preference: no call graph satisfying both exists in current production structure. No other profile or PLAN challenge remains.

**Contested:** none — reviewer and architect agree on the residual, its severity, and the need for an authority amendment rather than an invented source behavior.

**Foundation:** none authorized for implementation while the P1 remains. The six draft contracts preserve the minimum seams, but none is sealed and no task should start before the conductor/user resolves the profile conflict and the advisor authors version-matched Review Frames.

## Contract inventory and self-containment evidence

| Task | File · version | Exact owned production/test surface | Self-contained execution evidence |
|---|---|---|---|
| T01 | `contracts/T01-shared-oauth-primitives-v1.md` · v1 | `Cargo.toml`; `src/lib.rs`; `src/oauth/{mod,pkce,callback,credential,provider}.rs` | States exact dependency/version/features, temporary fan-out compile features, full Rust public skeleton, secret-safe constructors/accessors/errors, callback listener/parser algorithm, PKCE generation, credential validation/expiry, store/provider ports, state table, must-not-import list, and five focused commands/case list. An implementer needs no provider document to implement it. |
| T02 | `contracts/T02-keychain-store-v1.md` · v1 | `src/oauth/keychain.rs` only | Extracts exact services/account/password format, macOS Security Framework query shape, non-macOS cfg behavior, public store type, private platform seam, save/replace/load/delete pseudocode, failure preservation, state table, collision exclusions, and feature-scoped macOS/non-macOS commands. It does not rely on T03/T04 implementation. |
| T03 | `contracts/T03-claude-provider-v1.md` · v1 | `src/oauth/claude.rs` only | Contains every endpoint/client/redirect/scope/query/body/header/identity fact, concrete trait skeleton, production and bounded loopback test endpoints, exchange/identity/refresh algorithms, error mapping, state table, and mock-server acceptance. No reference dump is needed. |
| T04 | `contracts/T04-openai-provider-v1.md` · v1 | `src/oauth/openai.rs` only | Contains every endpoint/client/redirect/scope/form/claim/issuer/audience fact, claims-only trust boundary, bounded JWT payload algorithm, stable-account refresh rule, concrete trait skeleton, state table, and mock-server acceptance. No JWT signature claim or new dependency is left to implementer judgment. |
| T05 | `contracts/T05-cli-orchestration-v1.md` · v1 | final serialized integration of `Cargo.toml`, `src/oauth/mod.rs`, `src/lib.rs`, `src/main.rs` | Defines exact grammar, main dispatch position, concrete composition graph, injectable browser/clock/services, login/logout/load pseudocode, bind/output/browser/store ordering, reload/refresh/failure preservation, cfg behavior, output channels, state table, untouched existing modes, and focused commands. Its only non-executable boundary is the explicitly escalated absent shipped caller for later refresh. |
| T06a | `contracts/T06a-deterministic-feature-verification-v1.md` · v1 | `tests/oauth_feature.rs` only | Defines consumed public seams, test-only loopback schemes, fake store/browser/clock/mock-server types, one serial end-to-end scenario for both concrete providers, exact-threshold rotation/failure/identity/logout/leak assertions, cleanup, forbidden real dependencies, and one focused command. |

Every contract contains: authority and production baseline; exact file tree; dependency/import ownership; typed Rust skeletons; numbered operation pseudocode; preconditions/postconditions or state transitions; closed errors and side effects; platform cfg behavior where applicable; must-not-touch/import rules; focused acceptance commands; and a clearly marked advisor Review Frame insertion point tied to contract version 1. Search found no TODO/TBD/placeholder implementation decision. Review Frames are intentionally absent because the advisor adds them only after conductor artifact review.

## Ownership, DAG, and integration boundary

```text
A00
  -> T01 (shared primitives + all dependencies + temporary compile seams)
       -> T02 (keychain.rs only) ┐
       -> T03 (claude.rs only)   ├─ parallel, no shared-file edits
       -> T04 (openai.rs only)   ┘
            -> T05 (sole Cargo/mod/lib/main join; removes temporary seams)
                 -> T06a (tests/oauth_feature.rs only)
                      -> T06b (conductor evidence gate)
                           -> T07 (conductor workspace gate)
```

- T02/T03/T04 never edit `Cargo.toml`, `lib.rs`, or `oauth/mod.rs`. T01 predeclares each behind a distinct empty compile feature so each isolated task can run its focused command without a shared-file collision. T05 is the sole serialized owner that removes these features and makes all modules unconditional.
- T03/T04 do not import T02; T02 does not import concrete providers. T05 alone composes sealed provider/store/browser/clock ports.
- T06a edits tests only and uses the T03/T04 loopback endpoint seam; it does not add source seams.

## Conductor-owned task summaries

### T06b — live smoke and redacted evidence

- **Owner/dependency:** conductor with user as browser/account operator; after a sealed/passing T06a only. No source edit.
- **Owned artifacts:** run `evidence/` plus its gate record; never contract/source/test files.
- **Per-provider required evidence:** provider, scenario, timestamp, exact command name and exit status, redacted identity/plan/org result, expected Keychain service plus account-email metadata and lookup status (never password data), ordinary reload outcome, logout outcome, and post-delete lookup result. Naturally eligible real refresh is optional; never force it by reading/rewriting Keychain password JSON.
- **Channel boundary:** sanitized stdout/stderr only. Do not retain complete authorization URL/callback URI, token, code, verifier, state, Keychain password output, generic dumps, raw captures, or synthetic canaries. State explicitly that prohibited values were never copied into durable evidence.
- **Current blocker:** the residual above makes “ordinary reload” executable only as login's immediate post-save verification or a non-shipped helper, and makes later refresh unreachable. T06b must not invent a command/helper until the profile resolution names the allowed boundary.

### T07 — final workspace gate

- **Owner/dependency:** conductor after T01–T06b gates. Any source repair returns to the implementer plus distinct reviewer; conductor owns no shipping-source repair.
- **Owned artifacts:** `gates/`, `decisions.md`, and `deferred.md` only.
- **Execution/evidence:** reconcile gated commits, then run exactly `make build && make test && make clippy && make fmt`; record each command/status and reconcile every delivery-profile acceptance item, all residual/deferred items, live evidence paths, and advisor milestone sign-off.
- **Failure boundary:** no release sign-off on a failed command, secret/evidence violation, unresolved provider/account crossing, unvalidated callback, wrong identity, destroyed usable credential, or unresolved above-the-line finding.

## A00 verification evidence

- Architect inspected the run PLAN, delivery profile v4, decisions, durable authority index, both checked-in provider documents, current dashboard entrypoint/library/manifest/provider/Keychain structures, adjacent Claude/logging DESIGN files, and conductor architect/contract/report templates.
- Distinct reviewer: `architect.contract-reviewer`, model binding `luna-high`; two structural review passes; no file edits by reviewer; final response explicitly confirmed only the shipped load/refresh P1 remains.
- Architect changed only the six run contracts and this run report. No shipping source was changed.
- No project build, test, formatter, linter, or project-wide validation command was run by the architect. The reviewer reported only a scoped `cargo tree` feature inspection during pass 1; no build/test suite.

## Review Frame insertion status

Each contract ends with `## Review Frame` and the marker **Insertion point — pending advisor · As of — contract version 1**. The advisor must author the frames only after conductor artifact review and only after the profile escalation is resolved (or after an approved amended contract version is issued). This report contains no Review Frame text.