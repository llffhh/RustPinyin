//! Acceptance tests: input-scope mapping and the unreadable-scope guarantee (design.md revision 4).
//! Covers C-93 (`scopes_from_query`) and INV-20 (with C-44's revision 4 note). Portable.
//! That the TIP calls `scopes_from_query` on every focus change (C-58) is checked by the Auditor.

use proptest::prelude::*;
use rpy_core::{HostTraits, Integrity, ScopeKind, ScopeQuery, host_policy, scopes_from_query};

use ScopeKind::{Other, Password, Pin, Private};

// ----------------------------------------------------------------------------- C-93

/// The contracted mapping for one value read from the context.
fn expected(v: i32) -> ScopeKind {
    match v {
        31 | 63 => Password,
        64..=66 => Pin,
        61 => Private,
        _ => Other,
    }
}

#[test]
fn c93_each_contracted_value() {
    let cases = [
        (31, Password, "IS_PASSWORD"),
        (63, Password, "IS_NUMERIC_PASSWORD"),
        (64, Pin, "IS_NUMERIC_PIN"),
        (65, Pin, "IS_ALPHANUMERIC_PIN"),
        (66, Pin, "IS_ALPHANUMERIC_PIN_SET"),
        (61, Private, "IS_PRIVATE"),
    ];
    for (v, kind, name) in cases {
        assert_eq!(
            scopes_from_query(ScopeQuery::Read(&[v])),
            vec![kind],
            "C-93: {v} ({name}) gives {kind:?}"
        );
    }
}

#[test]
fn c93_other_values_give_other() {
    // Neighbours of the contracted values, common scopes, zero, negative and extreme values.
    for v in [
        0,
        1,
        30,
        32,
        60,
        62,
        67,
        5,
        8,
        19,
        29,
        1000,
        -1,
        -2,
        -31,
        -61,
        i32::MIN,
        i32::MAX,
    ] {
        assert_eq!(
            scopes_from_query(ScopeQuery::Read(&[v])),
            vec![Other],
            "C-93: every other value, including negative ones, gives Other ({v})"
        );
    }
}

#[test]
fn c93_empty_slice_gives_empty_vec() {
    assert_eq!(
        scopes_from_query(ScopeQuery::Read(&[])),
        Vec::<ScopeKind>::new(),
        "C-93: an empty slice gives an empty Vec"
    );
}

#[test]
fn c93_not_set_gives_empty_vec() {
    assert_eq!(
        scopes_from_query(ScopeQuery::NotSet),
        Vec::<ScopeKind>::new(),
        "C-93: NotSet is an ordinary field"
    );
}

#[test]
fn c93_failed_gives_private() {
    assert_eq!(
        scopes_from_query(ScopeQuery::Failed),
        vec![Private],
        "C-93: a failed query gives [Private]"
    );
}

#[test]
fn c93_one_kind_per_value_in_order() {
    let values = [1, 31, -7, 61, 66, 61, 63, 0, 64, 31];
    assert_eq!(
        scopes_from_query(ScopeQuery::Read(&values)),
        vec![
            Other, Password, Other, Private, Pin, Private, Password, Other, Pin, Password
        ],
        "C-93: one ScopeKind per value, in order, duplicates kept"
    );
}

fn query_strategy() -> impl Strategy<Value = (u8, Vec<i32>)> {
    let value = prop_oneof![
        prop::sample::select(vec![31, 61, 63, 64, 65, 66]),
        any::<i32>(),
        -100i32..100,
    ];
    (0u8..3, prop::collection::vec(value, 0..16))
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, .. ProptestConfig::default() })]

    /// C-93: never panics; `Read` maps value by value, in order.
    #[test]
    fn c93_mapping_matches_contract((kind, values) in query_strategy()) {
        let (got, want) = match kind {
            0 => (scopes_from_query(ScopeQuery::Read(&values)), values.iter().map(|&v| expected(v)).collect()),
            1 => (scopes_from_query(ScopeQuery::NotSet), vec![]),
            _ => (scopes_from_query(ScopeQuery::Failed), vec![Private]),
        };
        prop_assert_eq!(got, want, "C-93");
    }
}

// ----------------------------------------------------------------------------- INV-20

fn integrity() -> impl Strategy<Value = Integrity> {
    prop::sample::select(vec![
        Integrity::Untrusted,
        Integrity::Low,
        Integrity::Medium,
        Integrity::High,
        Integrity::System,
    ])
}

#[test]
fn inv20_failed_scope_in_an_ordinary_medium_host() {
    let t = HostTraits {
        app_container: false,
        integrity: Integrity::Medium,
        secure_mode: false,
        read_only: false,
        scopes: scopes_from_query(ScopeQuery::Failed),
    };
    let p = host_policy(&t, true);
    assert!(p.composition, "INV-20/C-44: an unreadable scope still composes");
    assert!(
        !p.learning,
        "INV-20/C-44: an unreadable scope never learns, even with learning on"
    );
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, .. ProptestConfig::default() })]

    /// INV-20: for scopes == scopes_from_query(Failed) and read_only = false, learning is always false;
    /// composition is true unless app_container, secure_mode or Low/Untrusted/System integrity.
    #[test]
    fn inv20_unreadable_scope_composes_but_never_learns(
        app_container in any::<bool>(),
        integrity in integrity(),
        secure_mode in any::<bool>(),
        config_learning in any::<bool>(),
    ) {
        let t = HostTraits {
            app_container,
            integrity,
            secure_mode,
            read_only: false,
            scopes: scopes_from_query(ScopeQuery::Failed),
        };
        let p = host_policy(&t, config_learning);
        prop_assert!(!p.learning, "INV-20: learning == false for {:?}, config_learning {}", t, config_learning);
        let restricted = app_container
            || secure_mode
            || matches!(integrity, Integrity::Low | Integrity::Untrusted | Integrity::System);
        if !restricted {
            prop_assert!(p.composition, "INV-20: composition == true for {:?}", t);
        }
    }
}
