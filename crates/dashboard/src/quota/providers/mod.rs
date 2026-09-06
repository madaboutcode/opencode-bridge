//! Concrete `Provider` implementations. Each provider is a self-contained
//! module under here (R3 isolation, design
//! `tasks/2026-09-06-dashboard-native-quota.design.md` §6): one provider's
//! credential format or usage-response shape changing never touches
//! another provider's code, `scheduler.rs`, or `provider.rs`/`model.rs`
//! themselves.

pub mod claude;
// T04: CodexProvider — reads T03's shared opencode credential module
// read-only (see that module's own doc comment) for its OpenAI accounts,
// owns only the ChatGPT `wham/usage` fetch/parse contract.
pub mod codex;
// T03: shared opencode credential read (db + `auth.json`) plus
// `OpenCodeGoProvider` — `providers::opencode::credentials` is also
// imported by T04's `providers::codex::CodexProvider`, which reads the
// same two files for its own OpenAI accounts.
pub mod opencode;
