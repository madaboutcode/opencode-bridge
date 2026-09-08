//! Tests for `session_state::events`. Most of this module's guarantees
//! (closed union, no raw wire types, no unbounded strings) are enforced by
//! the type system at compile time and need no runtime test. What is worth
//! testing at runtime: `SessionKey`/`ToolId` are the tokens `machine.rs`'s
//! `HashMap`s route and correlate on — if their equality/hash ever drifted
//! from "same underlying value", canonical events would silently misroute
//! or fail to correlate, exactly the load-bearing failure class this task's
//! contract calls out ("a defect here propagates to both adapters").

use super::*;

#[test]
fn session_key_equality_is_value_based_not_identity_based() {
    let a = SessionKey::new(7);
    let b = SessionKey::new(7);
    let c = SessionKey::new(8);

    assert_eq!(
        a, b,
        "two keys minted from the same underlying id must compare equal"
    );
    assert_ne!(
        a, c,
        "keys minted from different underlying ids must not compare equal"
    );
}

#[test]
fn session_key_hashes_consistently_with_equality() {
    use std::collections::HashSet;

    let mut set = HashSet::new();
    set.insert(SessionKey::new(1));
    set.insert(SessionKey::new(1));
    set.insert(SessionKey::new(2));

    assert_eq!(
        set.len(),
        2,
        "equal keys must collapse in a hashed collection, distinct keys must not"
    );
}

#[test]
fn tool_id_equality_is_value_based_not_identity_based() {
    let a = ToolId::new("call_123");
    let b = ToolId::new("call_123");
    let c = ToolId::new("call_456");

    assert_eq!(
        a, b,
        "two ToolIds built from the same string must compare equal"
    );
    assert_ne!(
        a, c,
        "ToolIds built from different strings must not compare equal"
    );
}

#[test]
fn tool_id_hashes_consistently_with_equality() {
    use std::collections::HashMap;

    let mut open_tools: HashMap<ToolId, u32> = HashMap::new();
    open_tools.insert(ToolId::new("a"), 1);
    // Re-inserting under an equal-but-distinct ToolId must overwrite the
    // same slot, not create a second entry — this is exactly the property
    // machine.rs's open_tools map depends on for "duplicate start for an
    // open id" detection.
    open_tools.insert(ToolId::new("a"), 2);

    assert_eq!(open_tools.len(), 1);
    assert_eq!(open_tools.get(&ToolId::new("a")), Some(&2));
}

#[test]
fn observed_field_variants_carry_the_value_only_for_set() {
    // Guards the merge contract's shape: Keep/Clear carry no payload, only
    // Set does — a mapper cannot accidentally encode "unknown" as a value.
    let keep: ObservedField<String> = ObservedField::Keep;
    let set: ObservedField<String> = ObservedField::Set("hi".to_string());
    let clear: ObservedField<String> = ObservedField::Clear;

    assert!(matches!(keep, ObservedField::Keep));
    assert!(matches!(set, ObservedField::Set(ref v) if v == "hi"));
    assert!(matches!(clear, ObservedField::Clear));
}
