//! Tier A's redaction policy (`../DESIGN.md`): a payload contributes its
//! *structure* to the log — key names, one level deep — and never its
//! values. Pure, directly unit-testable; no `tracing` subscriber needed to
//! exercise it (`redact_tests.rs`).
//!
//! Dynamic-key guard (advisor-required, stated here as policy, not an
//! implementation accident): an object whose own key count exceeds
//! [`MAX_KEYS_BEFORE_ELISION`] has its keys elided to a bare count instead
//! of logged, because the keys themselves may be data (env var names, file
//! paths, header names), not structure. The guard applies per object,
//! independently at the top level and at each nested level.

use serde_json::Value;
use std::fmt;

/// Above this many keys in one JSON object, the key names themselves are
/// elided in favor of a bare count (see module doc's dynamic-key guard).
pub const MAX_KEYS_BEFORE_ELISION: usize = 20;

/// One object's key summary: either its key names, or — once the dynamic-key
/// guard trips — just how many there were.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyList {
    Keys(Vec<String>),
    Elided { count: usize },
}

impl fmt::Display for KeyList {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            KeyList::Keys(keys) => write!(f, "{keys:?}"),
            KeyList::Elided { count } => write!(f, "keys_elided_count={count}"),
        }
    }
}

/// A payload's redacted structural summary: the top-level object's keys,
/// plus — for each top-level field whose value is itself a JSON object —
/// that field's own key summary. Recurses no deeper than this one level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayloadKeySummary {
    pub top_level: KeyList,
    pub nested: Vec<(String, KeyList)>,
}

impl fmt::Display for PayloadKeySummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "top={}", self.top_level)?;
        for (key, nested) in &self.nested {
            write!(f, " {key}={nested}")?;
        }
        Ok(())
    }
}

/// Summarizes `value`'s keys for Tier A logging (`../DESIGN.md`'s
/// redaction policy). A non-object payload (array, scalar, or absent) has
/// no keys to report at either level.
pub fn summarize_payload_keys(value: &Value) -> PayloadKeySummary {
    let Some(map) = value.as_object() else {
        return PayloadKeySummary {
            top_level: KeyList::Keys(Vec::new()),
            nested: Vec::new(),
        };
    };

    let top_level = summarize_object(map);
    // Once the top level itself is elided, its keys are not reliable
    // structure to recurse through — a field named "data" might not even
    // be one of the real keys — so nested traversal stops there.
    let nested = match &top_level {
        KeyList::Keys(_) => map
            .iter()
            .filter_map(|(key, val)| {
                val.as_object()
                    .map(|nested_map| (key.clone(), summarize_object(nested_map)))
            })
            .collect(),
        KeyList::Elided { .. } => Vec::new(),
    };

    PayloadKeySummary { top_level, nested }
}

fn summarize_object(map: &serde_json::Map<String, Value>) -> KeyList {
    if map.len() > MAX_KEYS_BEFORE_ELISION {
        KeyList::Elided { count: map.len() }
    } else {
        KeyList::Keys(map.keys().cloned().collect())
    }
}

#[cfg(test)]
#[path = "redact_tests.rs"]
mod tests;
