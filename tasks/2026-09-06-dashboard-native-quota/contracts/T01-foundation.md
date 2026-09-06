# T01 — foundation types + Provider trait

**Contract version** — 1

**Context** — goal: shared types every other task builds on (`Provider` trait,
`DiscoveredAccount`, `CredentialState`, `WindowKind`, `QuotaWindow`,
`AccountQuota`, the three error enums) · who uses it: T02-T06, all of them ·
scale: n/a · criticality: high — a wrong shape here propagates into every
provider and the scheduler; R5/R7's constructions live here first.

**Delivery profile** — `../delivery-profile.md` version 1 · task override: none.

**Boundaries** — owns: `crates/dashboard/src/quota/provider.rs`,
`crates/dashboard/src/quota/model.rs` (new files). Must not touch: `mosaic/quota_band.rs`,
existing `quota/{mod,store}.rs` (read for convention only, not edited here).

**Conventions** — `cargo check -p dashboard` must pass. Match the existing
crate's error/module style (read `quota/{mod,store}.rs` first). No new deps
beyond what design's §7 already flags as acceptable (`chrono`, async `reqwest`)
— this task likely needs neither directly, but don't add unrelated deps.

**Skills to read and apply** — `code-quality` (encapsulation, correctness model).

**Acceptance — done when** — `cargo check -p dashboard` passes with these two
files present; the `Provider` trait matches design §6's signature exactly
(`provider_id`/`discover`/`fetch`/`parse`, `parse(&self, response, now)`); the
three error enums carry every variant design §6 names; `UnusableReason` is a
closed enum, never a `String`; any credential-holding type has a hand-written
redacting `Debug` impl (no `#[derive(Debug)]` on it); no error variant wraps
raw bytes/file contents.

**CORRECTION (advisor, before any code written) — `WindowKind` as design §6
literally states it cannot be built.** §6 gives `WindowKind::Other` two
incompatible payloads (a name for Claude's `seven_day_sonnet`, a seconds
value for Codex's unrecognized-duration case) — and Claude returns *three*
distinct windows that all declare `period_seconds = 604800`
(`seven_day`/Weekly, `seven_day_sonnet`, and the Fable `weekly_scoped`
entry). A window map keyed purely by duration collides on those three and
silently drops two — the exact dropped-window failure R3 exists to prevent,
arriving through the key type. The actual invariant is **never disambiguate
by array/slot position** — duration classification is only for a provider
that gives no name at all (Codex's `primary_window`/`secondary_window`
slots); a provider that names its windows (Claude, OpenCode Go) disambiguates
by that name instead. Build `WindowKind` as:
```rust
pub enum WindowKind {
    Session,
    Weekly,
    Other(WindowKey),
}
pub enum WindowKey {
    Named(&'static str),   // Claude: "seven_day_sonnet", the fable field name; OpenCode Go: "monthly"
    Duration(u64),          // Codex only: an unnamed slot whose duration is present but not 18000/604800
}
```
Each provider's `parse()` picks its own Session/Weekly window by field name
(Claude, OpenCode Go) or by duration only where no name exists (Codex's
slots); everything else it retains goes into `Other(WindowKey::Named(...))`
with a distinct key per field, so same-duration windows never collide in the
returned map/collection. State the concrete collection type for
`QuotaSnapshot`'s windows (a `HashMap<WindowKind, QuotaWindow>` or
equivalent) explicitly — this is one of the things advisor will read
verbatim at gate 1.

**General principle (advisor, after this happened twice at the same seam) —
`model.rs`/`provider.rs` types must be able to represent what a provider
*might* return, not just what's known today.** The `Fable`-variant mistake
and `WindowKey::Named(&'static str)`'s inability to hold a name discovered
only at runtime are the same defect: a shared type quietly encoding today's
known vocabulary instead of staying open to what a provider's JSON can
contain. Use owned/`Cow<'static, str>` wherever a "name" comes from parsed
data, never `&'static str`, in any type under `model.rs`/`provider.rs`.

**Additional gate-1 checks (advisor)** — bring verbatim type declarations,
not prose, for all types below, plus:
1. The derive list across the *whole* credential chain, not just the
   token-holding leaf — if the raw token is ever stored as a bare `String`
   field anywhere outside the redacting type, R7 is dead by a different
   door even if the leaf type itself is fine.
2. How `FetchError::Failed` retains its causing `ParseError` (per the
   scheduler contract's diagnosability requirement) without smuggling raw
   bytes through it — `ParseError`'s own R7 compliance must already cover
   this, confirm it does.
3. What `RawResponse` holds and derives — not explicitly named by R7's
   stated properties, but a `Debug`-derived type holding a raw response body
   is a live leak path the same way the credential leaf is.

**Gate** — report-only (refine-loop, lean form — conductor reads reviewer
findings + diff directly, no separate runner agent).

**Dependencies** — none.

## Review Frame

**As of** — contract version 1

**Context** — Every provider and the scheduler import these types unchanged;
a shape mistake here is expensive to unwind once three provider modules exist.

**Expectations** — R5 (no refresh/write path reachable through these types —
check method signatures don't accept a new token) and R7 (redacted `Debug`,
closed `UnusableReason`, no raw-bytes-carrying error variant) must hold
exactly as design §6 states them — these are this run's non-deferrable items.

**Depth** — Skip style/naming bikeshedding; skip judging whether `WindowKind`
should have variants beyond what design §6 lists (that's each provider's call
at parse time, not this task's). Flag, don't block on, anything that looks
like it'll need a breaking change once a real provider is wired in.
