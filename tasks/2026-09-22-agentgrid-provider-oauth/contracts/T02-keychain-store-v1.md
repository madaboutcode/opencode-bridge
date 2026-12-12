# T02 — macOS Keychain multi-account store

**Contract version** — 1

**Context** — goal: persist, enumerate, atomically rotate, load, and delete validated provider credentials in agentgrid-owned Keychain services · who uses it: T05 orchestration and T06a deterministic verification · scale: a small local set of accounts per provider · criticality: loss/leak/cross-account overwrite is non-deferrable

**Authority** — delivery profile version 4 storage/security posture; `sources/provider-oauth-authority.md` shared contract; PLAN §§5–7 and §9. Provider services are exactly `agentgrid-claude` and `agentgrid-openai`; account key is exact email; password data is the JSON credential; there is no fallback.

**Production reference** — target-gated `security-framework = 3.7` dependency and current read-only usage in `crates/dashboard/src/quota/providers/claude/credentials.rs` at revision `ee63fad`. T01 provider/store/credential interfaces are the only OAuth imports.

**Boundaries** — owns only `crates/dashboard/src/oauth/keychain.rs`. It consumes the sealed T01 APIs. It must not edit `Cargo.toml`, `lib.rs`, or `oauth/mod.rs`; T01 already supplies the target-gated dependency and T05 is the only later integration owner. T02, T03, and T04 therefore have non-overlapping file ownership.

**Conventions** — all native imports and calls are inside `#[cfg(target_os = "macos")]`; non-macOS compiles a same-signature implementation returning typed `UnsupportedPlatform`. Password bytes and decode errors never appear in Debug/Display/panics. No file/in-memory production fallback.

**Skills to read and apply** — `code-quality`, `writing-unit-tests`

**Gate** — report-only refine-loop

**Dependencies** — T01 only

## File tree

```text
crates/dashboard/src/oauth/keychain.rs    # create; unit tests remain in this file
```

T01 already conditionally declares this file behind the internal `oauth-t02` compile seam. T05 later makes that declaration unconditional and removes the feature.

## Import and cfg boundary

```rust
// always compiled
use crate::oauth::{CredentialStore, Provider, StoredCredential, StoreError};

// only inside the macOS module
#[cfg(target_os = "macos")]
use security_framework::{
    item::{ItemClass, ItemSearchOptions, Limit, SearchResult},
    passwords::{delete_generic_password, get_generic_password, set_generic_password},
};
```

- Do not import `security_framework` anywhere outside a macOS cfg block.
- Native status codes are inspected only to distinguish item-not-found from other failures. They are immediately mapped to closed `StoreError` variants and never retained/formatted.
- `ItemSearchOptions` queries class `generic_password`, exact service, `load_attributes(true)`, `limit(Limit::All)`, and no password data. Account names are extracted from the `acct` attribute. Password bytes are fetched one exact service/account at a time with `get_generic_password`.

## Skeleton

```rust
// crates/dashboard/src/oauth/keychain.rs
use crate::oauth::{CredentialStore, Provider, StoredCredential, StoreError};

#[derive(Debug, Default, Clone, Copy)]
pub struct KeychainCredentialStore;

impl KeychainCredentialStore {
    pub fn new() -> Self;
}

impl CredentialStore for KeychainCredentialStore {
    fn save_new(&self, credential: &StoredCredential) -> Result<(), StoreError>;
    fn replace(&self, credential: &StoredCredential) -> Result<(), StoreError>;
    fn load_all(&self, provider: Provider) -> Result<Vec<StoredCredential>, StoreError>;
    fn delete(&self, provider: Provider, account_key: &str) -> Result<(), StoreError>;
}

#[cfg(target_os = "macos")]
mod platform {
    pub(super) fn contains(service: &str, account: &str) -> Result<bool, StoreError>;
    pub(super) fn set(service: &str, account: &str, bytes: &[u8]) -> Result<(), StoreError>;
    pub(super) fn accounts(service: &str) -> Result<Vec<String>, StoreError>;
    pub(super) fn get(service: &str, account: &str) -> Result<Vec<u8>, StoreError>;
    pub(super) fn delete(service: &str, account: &str) -> Result<(), StoreError>;
    // accounts:
    // 1. Query generic-password attributes for exact service, all results, without data.
    // 2. Treat item-not-found as an empty list; all other native failures as Unavailable.
    // 3. Extract non-empty `acct` strings; reject unknown/missing/duplicate account metadata.
    // 4. Sort account names lexicographically for deterministic load/logout behavior.
}

#[cfg(not(target_os = "macos"))]
mod platform {
    // Every function has the same signature and immediately returns UnsupportedPlatform.
    // No native dependency, browser, listener, HTTP, file, environment, or memory fallback.
}

fn encode(credential: &StoredCredential) -> Result<Vec<u8>, StoreError>;
fn decode(bytes: &[u8], requested: Provider, account_key: &str) -> Result<StoredCredential, StoreError>;
// decode:
// 1. Deserialize from bytes without formatting the serde error.
// 2. Run StoredCredential::validate.
// 3. Require credential.provider == requested and credential.account_key == metadata account.
// 4. Return only the validated record; collapse all source-shape failures to InvalidStoredRecord.

#[cfg(test)]
mod tests {
    // A private in-memory KeychainOps fake drives StoreCore; it is test-only and cannot be selected in production.
    // The same operation ordering as production is asserted without touching the user's Keychain.
}
```

The implementation may use a private generic `StoreCore<KeychainOps>` to share method bodies with the test fake, but this type/trait must remain private to `keychain.rs` and must not change the public skeleton.

## Numbered operation pseudocode

### `save_new`

1. Validate the credential before serialization or Keychain access.
2. Derive service only from `credential.provider().keychain_service()` and account only from `credential.account_key()`.
3. Query exact service+account existence.
4. If present, return `DuplicateAccount` without serializing or writing; never silently update.
5. Serialize the validated credential to JSON bytes.
6. Add/set the exact generic-password item. This release has one local interactive command and does not promise cross-process duplicate linearizability; the mandatory preflight check prevents ordinary duplicate login from silently updating.
7. Drop serialization/password buffers after the call; return success only when Keychain confirms the write.

### `replace`

1. Validate and derive exact service+account as above.
2. Require the exact record already exists; otherwise `AccountNotFound`.
3. Serialize only after the existence check.
4. Use the Keychain update operation for the same service+account. The old item remains the durable value if serialization or the update fails.
5. Return success only after the complete new JSON value is accepted. Never delete-then-add.

### `load_all`

1. Enumerate account metadata for exactly the requested provider service, sorted.
2. For each account, fetch password bytes by exact service+account.
3. Decode and validate provider and account identity against query metadata.
4. If any enumerated record is corrupt/mismatched/unreadable, fail the whole load with a closed error; never silently omit a credential-shaped record.
5. Return validated records in account-key lexical order. Do not refresh, mutate, or rewrite them.

### `delete`

1. Reject an empty/whitespace account selector as `AccountNotFound` before Keychain access.
2. Delete exactly the requested provider service plus exact account string.
3. Map native not-found to `AccountNotFound`; all other failures to `Unavailable`.
4. Never delete another provider service, every service record, or a partial/email-normalized match.

## Behavioral contract

- `KeychainCredentialStore::new` performs no I/O and cannot fail.
- macOS is the only successful production implementation. A Keychain lock, prompt denial, malformed search result, native failure, or serialization failure is a hard error; no value is written elsewhere and no cached success is returned.
- Provider separation is structural: `Provider::Claude` always queries only `agentgrid-claude`; `Provider::OpenAi` only `agentgrid-openai`. Caller-supplied strings can never choose a service.
- Account separation is exact and case-sensitive. Email is metadata and the Keychain account key. Duplicate same-provider email is surfaced as `DuplicateAccount`; the approved collision assumption is never hidden by update-on-login.
- JSON password data is the complete `StoredCredential` and nothing else. Keychain attributes contain only service/account metadata, never tokens, expiry, identity IDs, plan, or org data.
- A failed `replace` preserves the previous complete item. A successful replace has one item at the same service/account with the complete new payload; no absent/intermediate state is externally created by delete/add sequencing.
- `load_all` is read-only and validates every record. Corruption or provider/account mismatch is an error, not a skip and not a panic.
- Debug/error output cannot contain source bytes, serde text, Security Framework descriptions, account JSON, or credential fields. Account email may appear only in T05's explicit redacted user output, not store errors.

## State transitions

| Method | Pre-state | Success | Failure |
|---|---|---|---|
| `save_new` | exact provider+email absent | one valid item created | store unchanged |
| `save_new` | exact item present | not applicable | `DuplicateAccount`; original unchanged |
| `replace` | exact item present | same key atomically contains new valid JSON | original remains usable |
| `replace` | item absent | not applicable | `AccountNotFound`; store unchanged |
| `load_all` | zero or more items | sorted validated snapshot, no mutation | no mutation; no partial snapshot returned |
| `delete` | exact item present | only that item absent | unrelated items unchanged |

## Must not

- Do not edit/import `Cargo.toml`, `lib.rs`, `oauth/mod.rs`, T03/T04 provider files, T05 CLI files, quota credential readers, TUI, adapters, logging, or tests outside this file.
- Do not read/write Claude Code's `Claude Code-credentials` item or any service other than the two agentgrid services.
- Do not use `security` subprocesses, files, environment variables, static memory, global maps, or SQLite as a production backend/fallback.
- Do not query all Keychain data or request password data during enumeration. Never log/format `SearchResult` because its `Debug` can include loaded data.
- Do not implement refresh, provider protocol, command selection, logout account-selection policy, browser opening, or callback work.
- Do not let `set_generic_password`'s update-on-existing behavior turn `save_new` into silent replacement; check and preserve duplicate semantics.

## Acceptance

```bash
cargo test -p dashboard --features oauth-t02 oauth::keychain::
cargo check -p dashboard --features oauth-t02
# If the non-macOS target toolchain is installed:
cargo check -p dashboard --features oauth-t02 --target x86_64-unknown-linux-gnu
```

Required focused cases through the private backend seam: service isolation for same email; multiple accounts sorted; duplicate save preserves old bytes; replace succeeds only for existing exact key; simulated replace failure preserves old bytes; delete exactness; corrupt JSON, wrong provider, wrong account, empty required identity, and native failure become closed errors with synthetic canaries absent from Debug/Display. A macOS-only test may use a uniquely namespaced service/account and guaranteed cleanup, but must never touch production services or be required in CI.

If the Linux target is unavailable, record that missing toolchain in T02's gate report; do not weaken/remove the cfg implementation.

## Review Frame

**Insertion point — pending advisor.** Advisor must add the ≤90-word Review Frame after A00 contract review. It must say **As of — contract version 1**. The architect intentionally does not author it.

## Implementation gate criteria

- **Skeleton conformance** — one owned file, one public store type, sealed T01 trait, exact platform modules.
- **Import graph** — native framework only under macOS cfg; no parallel-task or product-mode imports.
- **No structural additions** — production fallback/backend or public storage abstraction is an architect escalation.
- **Behavioral contract** — duplicate detection, exact service/account isolation, all-or-error load, and failed-replace preservation are demonstrated by focused tests.