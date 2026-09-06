# Deferred — dashboard-native-quota

Each entry: scenario · consequence · deferral assumption · promotion trigger · source task.

## `docs/specs/dashboard/interactions.md` R8 binding edit

Scenario: this run implements `w` as the session/weekly toggle and moves
"reset active window to 15m" to `0` (design §9), but does not edit
`interactions.md` itself. Consequence: the spec continues to document `w`'s
old binding while the shipped keybinding differs — a real drift, not a
cosmetic one, until closed. Deferral assumption: the edit belongs under
`docs/specs/dashboard/`'s own `CLAUDE.md`-mandated `writing-specs` workflow,
which is out of scope for a code-implementation run. Owner: Ajeesh/whoever
picks up the next `writing-specs` pass — the conductor (this run) is the one
flagging it, not closing it. Promotion trigger: before or immediately after
this feature ships, as a standalone `writing-specs` task. Source: PLAN.md
scoping (advisor review, gate 1).

## `Transport(String)` error variant undocumented permitted-sources

Scenario: `FetchError::Transport(String)` is populated from `reqwest::Error`'s
`Display`, which today only ever carries a URL, never headers or query-string
secrets. Unlike `DiscoverError::StoreUnreadable`, it has no doc comment
naming what it may carry. Consequence: a future provider could route a
richer error value through it and nothing would catch it structurally or by
convention. Deferral assumption: `reqwest::Error::Display` never includes
`Authorization` or a secret query param, true for every provider in this
run. Promotion trigger: any provider whose transport error could carry more
than a URL. Source: T01 gate 1, t01-reviewer pass 2, advisor disposition (b).

## Old `quota::QuotaWindow` shadows new `model::QuotaWindow` during cutover

Scenario: `quota/mod.rs`'s existing `QuotaWindow` and the new
`quota::model::QuotaWindow` coexist by name until the old reader is removed.
Consequence: currently none — the two types' `period_seconds` fields differ
(`i64` vs `u64`), so a wrong import fails to compile rather than silently
type-checking. Deferral assumption: this stays true only while the field
types differ. Promotion trigger: M2, when `quota/{mod,store}.rs` is removed.
Source: T01 gate 1, t01-reviewer pass 2, advisor disposition (d).

Resolution: resolved 2026-09-07. The old OpenQuota reader and its
`quota::QuotaWindow` type were removed in M2 commit `7f6b585`.
