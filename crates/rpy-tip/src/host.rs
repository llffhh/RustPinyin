//! Host traits (C-58): the portable part. The Windows reads (process token, thread-manager flags, context
//! status) are in `service`; they feed the plain values this module combines into `HostTraits`.

use rpy_core::{HostTraits, Integrity, ScopeKind};

/// Integrity RIDs (SECURITY_MANDATORY_*_RID) mapped to the levels C-44 distinguishes.
pub fn integrity_of(rid: u32) -> Integrity {
    if rid >= 0x4000 {
        Integrity::System
    } else if rid >= 0x3000 {
        Integrity::High
    } else if rid >= 0x2000 {
        Integrity::Medium
    } else if rid >= 0x1000 {
        Integrity::Low
    } else {
        Integrity::Untrusted
    }
}

/// INV-16 and C-44: maps one `InputScope` value (the `IS_*` enumeration in `InputScope.h`) to the scope kinds
/// the host policy distinguishes. Only password, PIN and private scopes matter here; every other scope is
/// `None`, which means an ordinary text field.
pub fn scope_kind(input_scope: u32) -> Option<ScopeKind> {
    match input_scope {
        // IS_PASSWORD, IS_NUMERIC_PASSWORD
        31 | 63 => Some(ScopeKind::Password),
        // IS_NUMERIC_PIN, IS_ALPHANUMERIC_PIN, IS_ALPHANUMERIC_PIN_SET
        64..=66 => Some(ScopeKind::Pin),
        // IS_PRIVATE
        61 => Some(ScopeKind::Private),
        _ => None,
    }
}

/// Combines the facts read from the host into `HostTraits`. A host whose token cannot be read is treated
/// as the most restrictive case (Untrusted), so no learning or broker access follows from an unknown host.
pub fn host_traits(
    app_container: bool,
    integrity_rid: Option<u32>,
    secure: bool,
    read_only: bool,
    scopes: Vec<ScopeKind>,
) -> HostTraits {
    let integrity = integrity_rid.map_or(Integrity::Untrusted, integrity_of);
    HostTraits {
        app_container,
        integrity,
        secure_mode: secure,
        read_only,
        scopes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integrity_levels_follow_the_rid_bands() {
        assert_eq!(integrity_of(0x0000), Integrity::Untrusted);
        assert_eq!(integrity_of(0x0FFF), Integrity::Untrusted);
        assert_eq!(integrity_of(0x1000), Integrity::Low);
        assert_eq!(integrity_of(0x2000), Integrity::Medium);
        assert_eq!(integrity_of(0x2FFF), Integrity::Medium);
        assert_eq!(integrity_of(0x3000), Integrity::High);
        assert_eq!(integrity_of(0x4000), Integrity::System);
    }

    #[test]
    fn input_scopes_map_to_password_pin_and_private() {
        assert_eq!(scope_kind(31), Some(ScopeKind::Password));
        assert_eq!(scope_kind(63), Some(ScopeKind::Password));
        assert_eq!(scope_kind(64), Some(ScopeKind::Pin));
        assert_eq!(scope_kind(65), Some(ScopeKind::Pin));
        assert_eq!(scope_kind(66), Some(ScopeKind::Pin));
        assert_eq!(scope_kind(61), Some(ScopeKind::Private));
        // IS_DEFAULT, IS_URL, IS_NUMBER and IS_ALPHANUMERIC_HALFWIDTH are ordinary fields.
        assert_eq!(scope_kind(0), None);
        assert_eq!(scope_kind(1), None);
        assert_eq!(scope_kind(40), None);
        assert_eq!(scope_kind(u32::MAX), None);
    }

    #[test]
    fn unknown_integrity_is_the_most_restrictive_case() {
        let t = host_traits(false, None, false, false, Vec::new());
        assert_eq!(t.integrity, Integrity::Untrusted);
    }

    #[test]
    fn facts_are_carried_through() {
        let t = host_traits(true, Some(0x2000), true, true, vec![ScopeKind::Password]);
        assert!(t.app_container);
        assert_eq!(t.integrity, Integrity::Medium);
        assert!(t.secure_mode);
        assert!(t.read_only);
        assert_eq!(t.scopes, vec![ScopeKind::Password]);
    }
}
