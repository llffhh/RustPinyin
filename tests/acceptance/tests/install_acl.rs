//! Acceptance tests: the install folder ACL (Fix path, fix_note.md approved 2026-12-08).
//! Covers C-84, C-66, C-65/B.5, C-52, C-80..C-83, J-01, J-08 and R-01 through their common cause,
//! with C-85 as the implementation site: the folder's DACL is *replaced* by the `PermissionEx`
//! SDDL (Windows Installer `MsiLockPermissionsEx`), so it must itself grant ordinary read access.
//!
//! - `c85_c84_install_folder_sddl_grants_users_read`: portable; reads `installer/RustPinyin.wxs`.
//! - `c85_built_msi_lock_permissions_grant_users_read`: Windows, CI only; reads the built MSI named
//!   by `RPY_SMOKE_MSI`. Ignored by default; run it with `--ignored`. A missing variable fails it.

use rpy_acceptance::sddl::{install_folder_violations, parse_dacl};
use rpy_acceptance::*;

/// The SDDL strings of the `PermissionEx` elements under the install folder's `CreateFolder`.
///
/// The install folder is the `Directory` with `Id="INSTALLFOLDER"`. A component belongs to it when
/// it says `Directory="INSTALLFOLDER"`, or when it is nested directly in that element (before its
/// first child `Directory`).
fn install_folder_sddls(wxs: &str) -> Vec<String> {
    let dir_at = wxs
        .find("Id=\"INSTALLFOLDER\"")
        .expect("installer/RustPinyin.wxs declares the INSTALLFOLDER directory");
    let first_child_dir = wxs[dir_at..]
        .find("<Directory ")
        .map(|i| dir_at + i)
        .unwrap_or(wxs.len());
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(i) = wxs[at..].find("<Component ") {
        let start = at + i;
        let end = wxs[start..]
            .find("</Component>")
            .map(|j| start + j)
            .unwrap_or(wxs.len());
        at = end;
        let block = &wxs[start..end];
        let tag_end = block.find('>').unwrap_or(block.len());
        let in_folder =
            block[..tag_end].contains("Directory=\"INSTALLFOLDER\"") || (start > dir_at && start < first_child_dir);
        let Some(cf) = block.find("<CreateFolder") else {
            continue;
        };
        if !in_folder {
            continue;
        }
        let mut rest = &block[cf..];
        while let Some(p) = rest.find("<PermissionEx") {
            let el = &rest[p..];
            let el_end = el.find('>').unwrap_or(el.len());
            let tag = &el[..el_end];
            if let Some(s) = tag.find("Sddl=\"") {
                let v = &tag[s + 6..];
                let q = v.find('"').expect("Sddl attribute is terminated");
                out.push(v[..q].to_string());
            }
            rest = &el[el_end..];
        }
    }
    out
}

#[track_caller]
fn assert_install_folder_sddl(sddl: &str, what: &str) {
    let aces = parse_dacl(sddl).unwrap_or_else(|e| panic!("{what}: the SDDL parses: {e}"));
    let v = install_folder_violations(&aces);
    assert!(
        v.is_empty(),
        "{what}: the install folder DACL replaces the inherited one, so it must grant every reader itself.\n\
         SDDL: {sddl}\nViolations:\n  {}",
        v.join("\n  ")
    );
}

// ----------------------------------------------------------------------------- the rule itself

#[test]
fn c85_sddl_rule_accepts_fix_note_sddl_and_rejects_reported_one() {
    // fix_note.md §3: the corrected SDDL passes.
    let fixed = "D:(A;OICI;GRGX;;;BU)(A;OICI;GRGX;;;S-1-15-2-1)(A;OICI;GRGX;;;S-1-15-2-2)(A;OICI;FA;;;SY)\
                 (A;OICI;FA;;;BA)(A;OICI;FA;;;S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464)";
    assert_eq!(
        install_folder_violations(&parse_dacl(fixed).unwrap()),
        Vec::<String>::new()
    );
    // Equivalent spellings of read & execute are accepted.
    for users in [
        "(A;OICI;FRFX;;;BU)",
        "(A;OICI;0x1200a9;;;S-1-5-32-545)",
        "(A;CIOI;GXGR;;;BU)",
    ] {
        let s = fixed.replace("(A;OICI;GRGX;;;BU)", users);
        assert_eq!(
            install_folder_violations(&parse_dacl(&s).unwrap()),
            Vec::<String>::new(),
            "{users}"
        );
    }
    // fix_note.md §1: the SDDL found in the field fails on the Users grant only.
    let reported = "D:(A;OICI;GRGX;;;S-1-15-2-1)(A;OICI;GRGX;;;S-1-15-2-2)(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)\
                    (A;OICI;FA;;;S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464)";
    let v = install_folder_violations(&parse_dacl(reported).unwrap());
    assert_eq!(v.len(), 1, "{v:?}");
    assert!(v[0].contains("BUILTIN\\Users"), "{v:?}");
    // Not inherited, inherit-only, or a deny ACE do not count as the Users grant.
    for users in [
        "(A;;GRGX;;;BU)",
        "(A;OI;GRGX;;;BU)",
        "(A;OICIIO;GRGX;;;BU)",
        "(D;OICI;GRGX;;;BU)",
    ] {
        let s = fixed.replace("(A;OICI;GRGX;;;BU)", users);
        assert!(
            !install_folder_violations(&parse_dacl(&s).unwrap()).is_empty(),
            "{users}"
        );
    }
    // Any write-capable right for another SID is a violation.
    for extra in ["GA", "GW", "FA", "FW", "WD", "WO", "SD", "DC", "0x2"] {
        let s = format!("{fixed}(A;OICI;{extra};;;BU)");
        let v = install_folder_violations(&parse_dacl(&s).unwrap());
        assert!(v.iter().any(|x| x.contains("write access")), "{extra}: {v:?}");
    }
    let s = format!("{fixed}(A;OICI;GW;;;S-1-15-2-1)");
    assert!(!install_folder_violations(&parse_dacl(&s).unwrap()).is_empty());
}

// ----------------------------------------------------------------------------- source

#[test]
fn c85_c84_install_folder_sddl_grants_users_read() {
    let path = workspace_root().join("installer").join("RustPinyin.wxs");
    let wxs = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let sddls = install_folder_sddls(&wxs);
    assert_eq!(
        sddls.len(),
        1,
        "C-85: exactly one PermissionEx SDDL on the install folder's CreateFolder, found {sddls:?}"
    );
    assert_install_folder_sddl(&sddls[0], "C-85/C-84 (installer/RustPinyin.wxs)");
}

// ----------------------------------------------------------------------------- built MSI

#[cfg(windows)]
#[test]
#[ignore = "CI only: needs RPY_SMOKE_MSI (the built MSI); run with --ignored"]
fn c85_built_msi_lock_permissions_grant_users_read() {
    let msi = std::path::PathBuf::from(std::env::var_os("RPY_SMOKE_MSI").unwrap_or_else(|| {
        panic!("C-85: RPY_SMOKE_MSI is not set; this CI-only test checks the built MSI (fix_note.md §6, test 2)")
    }));
    assert!(msi.is_file(), "C-85: RPY_SMOKE_MSI = {} is not a file", msi.display());
    let rows = rpy_acceptance::win::msi_query(
        &msi,
        // MsiLockPermissionsEx columns: MsiLockPermissionsEx, LockObject, Table, SDDLText, Condition.
        "SELECT `LockObject`, `Table`, `SDDLText` FROM `MsiLockPermissionsEx`",
        3,
    )
    .unwrap_or_else(|e| panic!("C-85: the MSI has an MsiLockPermissionsEx table: {e}"));
    let folder: Vec<&Vec<String>> = rows
        .iter()
        .filter(|r| r[0] == "INSTALLFOLDER" && r[1] == "CreateFolder")
        .collect();
    assert_eq!(
        folder.len(),
        1,
        "C-85: exactly one MsiLockPermissionsEx row for INSTALLFOLDER/CreateFolder, rows: {rows:?}"
    );
    assert_install_folder_sddl(&folder[0][2], &format!("C-85/C-84 ({})", msi.display()));
}
