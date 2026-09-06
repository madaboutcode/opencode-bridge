# T01 — gate report

**Conformance:** yes — advisor's explicit verdict: "Gate 1: APPROVED." All acceptance criteria in contracts/T01-foundation.md met; `Provider` trait matches design §6 signature (`fetch` now `async` via `async-trait`, justified in decisions.md for `Box<dyn Provider>` object-safety); `WindowKind`/`WindowKey` collision-free and open to runtime-supplied names; error enums closed, no raw serde/sqlite string leak; credential-holding types have hand-written redacting `Debug`, private fields, `pub(crate)` construction.

**Calibration:** delivery profile version 2 · contract version 1

**Passes:** 2.
- Pass 1 (t01-reviewer, against first build): found #13 (serde `.to_string()` leak in `ParseError`/`DiscoverError`, refuting design §6's own "safe by default" claim), #14 (`WindowKey::Named(&'static str)` can't hold a runtime name), #15 (`BearerToken`/`Credential` fields `pub`, undermining "by construction"), #17 (`fetch()` sync, needs async for `Box<dyn Provider>`), #18 (`period_seconds: i64` vs `WindowKey::Duration(u64)`). All dispatched to foundation-coder.
- Pass 2 (t01-reviewer, independent, against reworked on-disk files, not foundation-coder's self-report): confirmed #13/#14/#17/#18 fixed; #15 fixed (private fields, `pub(crate)` accessors); ran `cargo check`/`cargo test -p dashboard` itself (465 passed, 0 failed — corrected an earlier "19/19" claim that was a filtered subset); verified field privacy by reading the struct, not the report; corrected an imprecise claim that `DiscoveredAccount` fields were private (they're `pub`, but the secret is sealed one level down in `BearerToken`, not a leak).

**Residuals:** `DiscoverError::StoreUnreadable(String)` — safe by documented convention + test today, not by type (same defect class as #13, one variant over). **Required before T03 spawns** (advisor), not a re-gate of T01. Owner: foundation-coder, next.

**Challenges:** none.

**Contested:** none — advisor's disposition adopted as-is for all four residuals raised by t01-reviewer's second pass (a: required before T03; b/c/d: accepted, non-blocking).

**Deferred:**
- `Transport(String)` (provider.rs) has no doc comment naming permitted sources, unlike `StoreUnreadable`. Consequence: a future provider could route a richer value through it uncaught by convention. Assumption: `reqwest::Error`'s `Display` never carries an `Authorization` header or query-string secret today. Promotion trigger: any provider whose transport error could carry more than a URL. Source: T01 gate 1, advisor disposition (b). → also appended to deferred.md.
- Old `quota::QuotaWindow` (mod.rs) shadows new `model::QuotaWindow` during cutover. Consequence: none currently — differing `period_seconds` field types make a wrong import a compile error, not a silent bug. Promotion trigger: M2, when old `quota/{mod,store}.rs` is removed. Source: t01-reviewer pass 2, advisor disposition (d). → also appended to deferred.md.

**Rejected:** none.
