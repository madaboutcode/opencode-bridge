use super::*;
use serde_json::json;

#[test]
fn flat_object_lists_its_keys() {
    let value = json!({"a": 1, "b": "x", "c": null});
    let summary = summarize_payload_keys(&value);
    match summary.top_level {
        KeyList::Keys(mut keys) => {
            keys.sort();
            assert_eq!(keys, vec!["a", "b", "c"]);
        }
        KeyList::Elided { .. } => panic!("expected Keys"),
    }
    assert!(summary.nested.is_empty());
}

#[test]
fn one_level_of_nesting_is_captured() {
    let value = json!({"kind": "session.tool.called", "data": {"id": "1", "input": {"x": 1}}});
    let summary = summarize_payload_keys(&value);
    match &summary.top_level {
        KeyList::Keys(keys) => {
            let mut keys = keys.clone();
            keys.sort();
            assert_eq!(keys, vec!["data", "kind"]);
        }
        KeyList::Elided { .. } => panic!("expected Keys"),
    }
    assert_eq!(summary.nested.len(), 1);
    let (field, nested) = &summary.nested[0];
    assert_eq!(field, "data");
    match nested {
        KeyList::Keys(keys) => {
            let mut keys = keys.clone();
            keys.sort();
            assert_eq!(keys, vec!["id", "input"]);
        }
        KeyList::Elided { .. } => panic!("expected Keys"),
    }
}

#[test]
fn recursion_never_goes_past_one_level() {
    // `data.input`'s own keys ("x") must never appear anywhere in the
    // summary — only "data" and "input" (one level deep) are captured.
    let value = json!({"data": {"input": {"x": 1}}});
    let summary = summarize_payload_keys(&value);
    assert_eq!(summary.nested.len(), 1);
    let (_, nested) = &summary.nested[0];
    match nested {
        KeyList::Keys(keys) => assert_eq!(keys, &vec!["input".to_string()]),
        KeyList::Elided { .. } => panic!("expected Keys"),
    }
}

#[test]
fn exactly_the_threshold_is_not_elided() {
    let mut map = serde_json::Map::new();
    for i in 0..MAX_KEYS_BEFORE_ELISION {
        map.insert(format!("k{i}"), json!(i));
    }
    let value = Value::Object(map);
    let summary = summarize_payload_keys(&value);
    match summary.top_level {
        KeyList::Keys(keys) => assert_eq!(keys.len(), MAX_KEYS_BEFORE_ELISION),
        KeyList::Elided { .. } => panic!("threshold count must not be elided"),
    }
}

#[test]
fn one_past_the_threshold_is_elided_by_count_only() {
    let mut map = serde_json::Map::new();
    for i in 0..(MAX_KEYS_BEFORE_ELISION + 1) {
        // Key names deliberately look like sensitive data (e.g. an env var
        // dump) to make the point: elision must hide these names.
        map.insert(format!("SECRET_VAR_{i}"), json!("value"));
    }
    let value = Value::Object(map);
    let summary = summarize_payload_keys(&value);
    match summary.top_level {
        KeyList::Elided { count } => assert_eq!(count, MAX_KEYS_BEFORE_ELISION + 1),
        KeyList::Keys(_) => panic!("expected elision past the threshold"),
    }
    // Elided top level: no nested traversal even though every value here
    // happens to be a scalar (nothing to recurse into either way).
    assert!(summary.nested.is_empty());
}

#[test]
fn elided_top_level_skips_nested_traversal_even_with_object_values() {
    let mut map = serde_json::Map::new();
    for i in 0..(MAX_KEYS_BEFORE_ELISION + 1) {
        map.insert(format!("k{i}"), json!({"inner": "x"}));
    }
    let value = Value::Object(map);
    let summary = summarize_payload_keys(&value);
    assert!(matches!(summary.top_level, KeyList::Elided { .. }));
    assert!(summary.nested.is_empty());
}

#[test]
fn a_nested_object_past_the_threshold_is_elided_independently() {
    let mut inner = serde_json::Map::new();
    for i in 0..(MAX_KEYS_BEFORE_ELISION + 1) {
        inner.insert(format!("h{i}"), json!("x"));
    }
    let value = json!({"kind": "x", "data": Value::Object(inner)});
    let summary = summarize_payload_keys(&value);
    assert!(matches!(summary.top_level, KeyList::Keys(_)));
    assert_eq!(summary.nested.len(), 1);
    let (field, nested) = &summary.nested[0];
    assert_eq!(field, "data");
    match nested {
        KeyList::Elided { count } => assert_eq!(*count, MAX_KEYS_BEFORE_ELISION + 1),
        KeyList::Keys(_) => panic!("expected the nested object to be elided"),
    }
}

#[test]
fn non_object_payload_has_no_keys() {
    for value in [json!([1, 2, 3]), json!("just a string"), json!(null)] {
        let summary = summarize_payload_keys(&value);
        assert_eq!(summary.top_level, KeyList::Keys(Vec::new()));
        assert!(summary.nested.is_empty());
    }
}

#[test]
fn display_never_prints_values_only_key_names_and_counts() {
    let value = json!({"a": "super-secret-value", "data": {"b": "another-secret"}});
    let summary = summarize_payload_keys(&value);
    let rendered = summary.to_string();
    assert!(!rendered.contains("super-secret-value"));
    assert!(!rendered.contains("another-secret"));
    assert!(rendered.contains('a'));
    assert!(rendered.contains('b'));
}
