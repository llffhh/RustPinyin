//! Unit tests for `scopes_from_query` (C-93, INV-20). These sit beside the locked acceptance tests and do not
//! replace them.

use rpy_core::{ScopeKind, ScopeQuery, scopes_from_query};

#[test]
fn password_values_map_to_password() {
    assert_eq!(
        scopes_from_query(ScopeQuery::Read(&[31])),
        vec![ScopeKind::Password]
    );
    assert_eq!(
        scopes_from_query(ScopeQuery::Read(&[63])),
        vec![ScopeKind::Password]
    );
}

#[test]
fn pin_values_map_to_pin() {
    for v in [64, 65, 66] {
        assert_eq!(
            scopes_from_query(ScopeQuery::Read(&[v])),
            vec![ScopeKind::Pin]
        );
    }
}

#[test]
fn private_value_maps_to_private() {
    assert_eq!(
        scopes_from_query(ScopeQuery::Read(&[61])),
        vec![ScopeKind::Private]
    );
}

#[test]
fn ordinary_values_map_to_other() {
    // IS_DEFAULT, IS_URL, IS_NUMBER, IS_ALPHANUMERIC_HALFWIDTH, and an out-of-range value.
    assert_eq!(
        scopes_from_query(ScopeQuery::Read(&[0, 1, 40, -5, i32::MAX])),
        vec![
            ScopeKind::Other,
            ScopeKind::Other,
            ScopeKind::Other,
            ScopeKind::Other,
            ScopeKind::Other
        ]
    );
}

#[test]
fn read_keeps_order_and_duplicates() {
    assert_eq!(
        scopes_from_query(ScopeQuery::Read(&[61, 31, 61])),
        vec![ScopeKind::Private, ScopeKind::Password, ScopeKind::Private]
    );
}

#[test]
fn empty_read_is_empty() {
    assert!(scopes_from_query(ScopeQuery::Read(&[])).is_empty());
}

#[test]
fn not_set_is_an_ordinary_field() {
    assert!(scopes_from_query(ScopeQuery::NotSet).is_empty());
}

#[test]
fn failed_read_is_private() {
    assert_eq!(
        scopes_from_query(ScopeQuery::Failed),
        vec![ScopeKind::Private]
    );
}

#[test]
fn query_derives_compare_and_copy() {
    let q = ScopeQuery::Read(&[31]);
    let copy = q;
    assert_eq!(q, copy);
    assert_ne!(ScopeQuery::NotSet, ScopeQuery::Failed);
}
