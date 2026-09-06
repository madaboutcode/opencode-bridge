//! Concrete `Provider` implementations. Each provider is a self-contained
//! module under here (R3 isolation, design
//! `tasks/2026-09-06-dashboard-native-quota.design.md` §6): one provider's
//! credential format or usage-response shape changing never touches
//! another provider's code, `scheduler.rs`, or `provider.rs`/`model.rs`
//! themselves.

pub mod claude;
