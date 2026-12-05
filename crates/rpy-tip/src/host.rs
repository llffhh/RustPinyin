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
    use rpy_core::{BrokerAccess, ScopeQuery, host_policy, scopes_from_query};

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
    fn unreadable_scope_reaches_the_policy_as_private() {
        // INV-20: a failed scope read composes, never learns, and uses Connect (C-44 Private row).
        let t = host_traits(
            false,
            Some(0x2000),
            false,
            false,
            scopes_from_query(ScopeQuery::Failed),
        );
        let p = host_policy(&t, true);
        assert!(p.composition);
        assert!(!p.learning);
        assert_eq!(p.broker, BrokerAccess::Connect);
    }

    #[test]
    fn password_scope_reaches_the_policy_and_turns_composition_off() {
        let scopes = scopes_from_query(ScopeQuery::Read(&[31]));
        let t = host_traits(false, Some(0x2000), false, false, scopes);
        let p = host_policy(&t, true);
        assert!(!p.composition);
        assert!(!p.learning);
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
