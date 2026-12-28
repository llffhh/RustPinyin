//! Acceptance tests: the major upgrade finds an installed RustPinyin of any package language
//! (Fix path, fix_note.md approved 2026-12-28). Covers C-87 (a newer version replaces the old
//! one as a major upgrade) and, through the same cause, R-11 and the C-86 consequence (two
//! products sharing one install folder). Windows Installer's FindRelatedProducts skips a related
//! product whose language is not in the Upgrade row's Language column; WiX writes
//! `Package/@Language` there unless `MajorUpgrade/@IgnoreLanguage="yes"`, so after the LCID
//! change to 1028 (commit `989a276`) the v0.1.0 package (2052) is no longer found.
//!
//! - `c87_major_upgrade_ignores_language`: portable; reads `installer/RustPinyin.wxs`.
//! - `c87_built_msi_upgrade_rows_detect_any_language`: Windows, CI only; reads the Upgrade and
//!   Property tables of the built MSI named by `RPY_SMOKE_MSI`. Ignored by default; run it with
//!   `--ignored`. A missing variable fails it.

// ----------------------------------------------------------------------------- source helpers

/// The text with every XML comment (`<!-- ... -->`) removed, so a comment cannot hide or fake an element.
fn strip_comments(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(i) = rest.find("<!--") {
        out.push_str(&rest[..i]);
        match rest[i..].find("-->") {
            Some(j) => rest = &rest[i + j + 3..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

/// The start tags (from `<` to the closing `>`, quotes respected) of every `<name` element.
fn start_tags<'a>(xml: &'a str, name: &str) -> Vec<&'a str> {
    let open = format!("<{name}");
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(i) = xml[at..].find(&open) {
        let start = at + i;
        let after = start + open.len();
        at = after;
        // `<Package` must not match `<PackageGroup` and the like.
        match xml[after..].chars().next() {
            Some(c) if c.is_whitespace() || c == '/' || c == '>' => {}
            _ => continue,
        }
        let mut quote = None;
        let mut end = xml.len();
        for (k, c) in xml[after..].char_indices() {
            match (quote, c) {
                (None, '"' | '\'') => quote = Some(c),
                (Some(q), _) if c == q => quote = None,
                (None, '>') => {
                    end = after + k + 1;
                    break;
                }
                _ => {}
            }
        }
        out.push(&xml[start..end]);
        at = end;
    }
    out
}

/// The value of attribute `name` in a start tag, if present.
fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut at = 0;
    while let Some(i) = tag[at..].find(name) {
        let start = at + i;
        at = start + name.len();
        let before_ok = tag[..start].chars().next_back().is_some_and(char::is_whitespace);
        let rest = tag[at..].trim_start();
        if !before_ok || !rest.starts_with('=') {
            continue;
        }
        let rest = rest[1..].trim_start();
        let q = rest.chars().next()?;
        if q != '"' && q != '\'' {
            return None;
        }
        let v = &rest[1..];
        return v.find(q).map(|e| &v[..e]);
    }
    None
}

fn read_wxs() -> String {
    let path = rpy_acceptance::workspace_root()
        .join("installer")
        .join("RustPinyin.wxs");
    let wxs = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    strip_comments(&wxs)
}

#[test]
fn c87_source_helpers_read_attributes() {
    let x = strip_comments(
        "<!-- <MajorUpgrade IgnoreLanguage=\"yes\" /> -->\n<MajorUpgrade\n  DowngradeErrorMessage=\"a > b\"\n  \
         Schedule='afterInstallInitialize' />\n<PackageGroup Id=\"x\"/><Package Language=\"1028\">",
    );
    let mu = start_tags(&x, "MajorUpgrade");
    assert_eq!(mu.len(), 1, "{mu:?}");
    assert_eq!(attr(mu[0], "IgnoreLanguage"), None);
    assert_eq!(attr(mu[0], "DowngradeErrorMessage"), Some("a > b"));
    assert_eq!(attr(mu[0], "Schedule"), Some("afterInstallInitialize"));
    let p = start_tags(&x, "Package");
    assert_eq!(p.len(), 1, "{p:?}");
    assert_eq!(attr(p[0], "Language"), Some("1028"));
    assert_eq!(attr("<X NotLanguage=\"1\" Language=\"2\">", "Language"), Some("2"));
    // fix_note.md §3 proposed form, as it would appear in the source.
    let fixed =
        "<MajorUpgrade DowngradeErrorMessage=\"m\"\n    Schedule=\"afterInstallInitialize\" IgnoreLanguage=\"yes\" />";
    assert_eq!(
        attr(start_tags(fixed, "MajorUpgrade")[0], "IgnoreLanguage"),
        Some("yes")
    );
}

// ----------------------------------------------------------------------------- source

#[test]
fn c87_major_upgrade_ignores_language() {
    let wxs = read_wxs();

    let mu = start_tags(&wxs, "MajorUpgrade");
    assert_eq!(
        mu.len(),
        1,
        "C-87: installer/RustPinyin.wxs has exactly one MajorUpgrade element, found {mu:?}"
    );
    let mu = mu[0];
    // fix_note.md §3 item 1: find an installed RustPinyin with the same UpgradeCode whatever its language.
    assert_eq!(
        attr(mu, "IgnoreLanguage"),
        Some("yes"),
        "C-87 (R-11, C-86): MajorUpgrade must set IgnoreLanguage=\"yes\" so the Upgrade rows have a null Language \
         and FindRelatedProducts finds an installed RustPinyin of any language (v0.1.0 is 2052, this package 1028). \
         Element: {mu}"
    );
    // §3 item 1: a higher installed version is refused with the existing message, not downgraded.
    assert_eq!(
        attr(mu, "AllowDowngrades"),
        None,
        "C-87: MajorUpgrade must not allow downgrades. Element: {mu}"
    );
    assert!(
        attr(mu, "DowngradeErrorMessage").is_some_and(|m| !m.is_empty()),
        "C-87: MajorUpgrade keeps its DowngradeErrorMessage. Element: {mu}"
    );
    // §3 item 3: the upgrade schedule is unchanged.
    assert_eq!(
        attr(mu, "Schedule"),
        Some("afterInstallInitialize"),
        "C-87: MajorUpgrade keeps Schedule=\"afterInstallInitialize\" (fix_note.md §3 item 3). Element: {mu}"
    );

    // §3 item 2: the package language stays 1028; the fix must not revert the LCID.
    let pkg = start_tags(&wxs, "Package");
    assert_eq!(
        pkg.len(),
        1,
        "installer/RustPinyin.wxs has exactly one Package element, found {pkg:?}"
    );
    assert_eq!(
        attr(pkg[0], "Language"),
        Some("1028"),
        "C-87 fix: Package/@Language stays 1028 (fix_note.md §3 item 2). Element: {}",
        pkg[0]
    );
}

// ----------------------------------------------------------------------------- built MSI

/// The UpgradeCode of every RustPinyin package (installer/RustPinyin.wxs, `Package/@UpgradeCode`).
#[cfg(windows)]
const UPGRADE_CODE: &str = "{88C338F3-1FAF-4733-BD88-34636F91EAF2}";

/// Upgrade table `Attributes` bits (Microsoft Learn, *Upgrade table*).
#[cfg(windows)]
const MSIDBUPGRADEATTRIBUTES_ONLYDETECT: u32 = 0x2;
#[cfg(windows)]
const MSIDBUPGRADEATTRIBUTES_LANGUAGESEXCLUSIVE: u32 = 0x400;

#[cfg(windows)]
#[test]
#[ignore = "CI only: needs RPY_SMOKE_MSI (the built MSI); run with --ignored"]
fn c87_built_msi_upgrade_rows_detect_any_language() {
    let msi = std::path::PathBuf::from(std::env::var_os("RPY_SMOKE_MSI").unwrap_or_else(|| {
        panic!("C-87: RPY_SMOKE_MSI is not set; this CI-only test checks the built MSI (fix_note.md §6, test 2)")
    }));
    assert!(msi.is_file(), "C-87: RPY_SMOKE_MSI = {} is not a file", msi.display());

    let version = rpy_acceptance::win::msi_query(
        &msi,
        "SELECT `Value` FROM `Property` WHERE `Property` = 'ProductVersion'",
        1,
    )
    .unwrap_or_else(|e| panic!("C-87: the MSI has a Property table: {e}"));
    assert_eq!(version.len(), 1, "C-87: one ProductVersion property, rows: {version:?}");
    let version = version[0][0].clone();
    assert!(!version.is_empty(), "C-87: ProductVersion is set");

    // `msi_query` reads every cell with MsiRecordGetStringW: a null cell is "" (null and empty
    // are both "detect all languages" for the Language column, Microsoft Learn *Upgrade table*),
    // and an integer cell (Attributes) is its decimal text.
    let rows = rpy_acceptance::win::msi_query(
        &msi,
        "SELECT `UpgradeCode`, `VersionMin`, `VersionMax`, `Language`, `Attributes`, `ActionProperty` FROM `Upgrade`",
        6,
    )
    .unwrap_or_else(|e| panic!("C-87: the MSI has an Upgrade table: {e}"));
    let attrs = |r: &Vec<String>| -> u32 {
        if r[4].is_empty() {
            0
        } else {
            r[4].parse()
                .unwrap_or_else(|e| panic!("C-87: Upgrade.Attributes {:?} is an integer: {e}", r[4]))
        }
    };
    let row = |prop: &str| -> Vec<String> {
        let found: Vec<&Vec<String>> = rows.iter().filter(|r| r[5] == prop).collect();
        assert_eq!(
            found.len(),
            1,
            "C-87: exactly one Upgrade row for {prop}, rows: {rows:?}"
        );
        found[0].clone()
    };

    // The major upgrade row: every lower version, any language, is found and removed.
    let up = row("WIX_UPGRADE_DETECTED");
    assert!(
        up[0].eq_ignore_ascii_case(UPGRADE_CODE),
        "C-87: the upgrade row's UpgradeCode is {UPGRADE_CODE}, row: {up:?}"
    );
    assert_eq!(
        up[3], "",
        "C-87 (R-11, C-86): the upgrade row's Language is null or empty so an installed RustPinyin of any \
         language (v0.1.0 is 2052) is found; row: {up:?}"
    );
    let a = attrs(&up);
    assert_eq!(
        a & MSIDBUPGRADEATTRIBUTES_ONLYDETECT,
        0,
        "C-87: the upgrade row removes the old product (no OnlyDetect bit); row: {up:?}"
    );
    assert_eq!(
        a & MSIDBUPGRADEATTRIBUTES_LANGUAGESEXCLUSIVE,
        0,
        "C-87: the upgrade row has no LanguagesExclusive bit; row: {up:?}"
    );
    assert_eq!(
        up[1], "",
        "C-87: the upgrade row has no VersionMin (every lower version); row: {up:?}"
    );
    assert_eq!(
        up[2], version,
        "C-87: the upgrade row's VersionMax is the ProductVersion {version}; row: {up:?}"
    );

    // The downgrade row: a higher version, any language, is detected (and refused by the launch condition).
    let down = row("WIX_DOWNGRADE_DETECTED");
    assert!(
        down[0].eq_ignore_ascii_case(UPGRADE_CODE),
        "C-87: the downgrade row's UpgradeCode is {UPGRADE_CODE}, row: {down:?}"
    );
    assert_eq!(
        down[3], "",
        "C-87: the downgrade row's Language is null or empty so a newer RustPinyin of any language is refused; \
         row: {down:?}"
    );
    let a = attrs(&down);
    assert_ne!(
        a & MSIDBUPGRADEATTRIBUTES_ONLYDETECT,
        0,
        "C-87: the downgrade row only detects (OnlyDetect bit); row: {down:?}"
    );
    assert_eq!(
        a & MSIDBUPGRADEATTRIBUTES_LANGUAGESEXCLUSIVE,
        0,
        "C-87: the downgrade row has no LanguagesExclusive bit; row: {down:?}"
    );
    assert_eq!(
        down[1], version,
        "C-87: the downgrade row's VersionMin is the ProductVersion {version}; row: {down:?}"
    );
}
