//! Acceptance tests (design.md revision 5, release 0.1.2): the installer ships `t2s.rpyconv`, and the release
//! artifacts meet their limits. Covers C-84 (the `t2s.rpyconv` file), C-98 (MSI size) and C-99 (checksum file).
//!
//! - `c84_wxs_installs_t2s_converter`, `c84_build_script_requires_t2s_converter`: portable; read `installer/`.
//! - `c84_built_msi_installs_t2s_converter` (Windows), `c98_built_msi_at_most_20_mib`,
//!   `c99_checksum_file_beside_the_msi`: CI only, on the MSI named by `RPY_SMOKE_MSI` (B.7 "CI only, on the built
//!   MSI"). Ignored by default; run them with `--ignored`. A missing variable fails them.
//!
//! Written by the Phase 1.5 Reviewer. Read-only for the Coder.

use std::path::PathBuf;

/// The text with every XML comment removed, so a comment cannot hide or fake an element.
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

/// The start tag of an element beginning at `start` (quotes respected).
fn tag_at(xml: &str, start: usize) -> &str {
    let mut quote = None;
    for (k, c) in xml[start..].char_indices() {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), _) if c == q => quote = None,
            (None, '>') => return &xml[start..start + k + 1],
            _ => {}
        }
    }
    &xml[start..]
}

/// Every `<name …>…</name>` block (or self-closed element) in `xml`, as (start tag, whole block).
fn blocks<'a>(xml: &'a str, name: &str) -> Vec<(&'a str, &'a str)> {
    let open = format!("<{name}");
    let close = format!("</{name}>");
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(i) = xml[at..].find(&open) {
        let start = at + i;
        let after = start + open.len();
        at = after;
        match xml[after..].chars().next() {
            Some(c) if c.is_whitespace() || c == '/' || c == '>' => {}
            _ => continue,
        }
        let tag = tag_at(xml, start);
        let end = if tag.ends_with("/>") {
            start + tag.len()
        } else {
            xml[start..]
                .find(&close)
                .map(|j| start + j + close.len())
                .unwrap_or(xml.len())
        };
        out.push((tag, &xml[start..end]));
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

fn is_fixed_guid(g: &str) -> bool {
    let parts: Vec<&str> = g.split('-').collect();
    parts.len() == 5
        && parts
            .iter()
            .zip([8, 4, 4, 4, 12])
            .all(|(p, n)| p.len() == n && p.chars().all(|c| c.is_ascii_hexdigit()))
}

fn read_installer(name: &str) -> String {
    let path = rpy_acceptance::workspace_root().join("installer").join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

#[test]
fn c84_source_helpers() {
    let x = "<ComponentGroup Id=\"A\"><Component Id=\"c\" Guid='1'><File Source=\"a>b\" /></Component>\
             <ComponentRef Id=\"r\" /></ComponentGroup>";
    let c = blocks(x, "Component");
    assert_eq!(c.len(), 1, "{c:?}");
    assert_eq!(attr(c[0].0, "Guid"), Some("1"));
    let f = blocks(c[0].1, "File");
    assert_eq!(attr(f[0].0, "Source"), Some("a>b"));
    assert!(is_fixed_guid("F0E2646F-EEC7-4284-AEE1-D3E718C98C8D"));
    assert!(!is_fixed_guid("*"));
}

#[test]
fn c84_wxs_installs_t2s_converter() {
    let wxs = strip_comments(&read_installer("RustPinyin.wxs"));
    let components = blocks(&wxs, "Component");
    let with_file = |suffix: &str| -> Vec<(&str, &str)> {
        components
            .iter()
            .copied()
            .filter(|(_, body)| {
                blocks(body, "File")
                    .iter()
                    .any(|(t, _)| attr(t, "Source").is_some_and(|s| s.ends_with(suffix)))
            })
            .collect()
    };
    let t2s = with_file("\\t2s.rpyconv");
    assert_eq!(
        t2s.len(),
        1,
        "C-84 (revision 5): installer/RustPinyin.wxs has exactly one component for data\\t2s.rpyconv"
    );
    let (tag, body) = t2s[0];
    assert_eq!(
        attr(tag, "Directory"),
        Some("DataFolder"),
        "C-84: t2s.rpyconv installs into data\\: {tag}"
    );
    let file = blocks(body, "File");
    assert_eq!(
        file.iter().filter_map(|(t, _)| attr(t, "Source")).collect::<Vec<_>>(),
        vec!["$(var.DataDir)\\t2s.rpyconv"],
        "C-84: the file comes from the data directory the build writes (DataDir)"
    );
    let guid = attr(tag, "Guid").unwrap_or("");
    assert!(
        is_fixed_guid(guid),
        "C-84/task.md: a component with its own fixed GUID, not {guid:?}"
    );
    let guids: Vec<String> = components
        .iter()
        .filter_map(|(t, _)| attr(t, "Guid"))
        .map(|g| g.to_ascii_uppercase())
        .collect();
    assert_eq!(
        guids.iter().filter(|g| **g == guid.to_ascii_uppercase()).count(),
        1,
        "C-84: the t2s component GUID is unique"
    );
    let s2t = with_file("\\s2t.rpyconv");
    assert_eq!(s2t.len(), 1, "C-84: s2t.rpyconv stays");
    assert_eq!(
        attr(s2t[0].0, "Guid"),
        Some("F0E2646F-EEC7-4284-AEE1-D3E718C98C8D"),
        "C-84: s2t keeps its GUID"
    );
    // The component is installed: it sits in the DataFiles group that the Main feature references.
    let groups = blocks(&wxs, "ComponentGroup");
    let data = groups
        .iter()
        .find(|(t, _)| attr(t, "Id") == Some("DataFiles"))
        .expect("C-84: ComponentGroup DataFiles");
    assert!(
        data.1.contains(tag),
        "C-84: the t2s component is in ComponentGroup DataFiles (referenced by the Main feature)"
    );
}

#[test]
fn c84_build_script_requires_t2s_converter() {
    let ps = read_installer("build-msi.ps1");
    let start = ps
        .find("$required = @(")
        .expect("build-msi.ps1 lists its required inputs");
    let end = start + ps[start..].find("\n)").expect("end of $required");
    let required = &ps[start..end];
    let code: String = required
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        code.contains("$dataDir 't2s.rpyconv'"),
        "C-84/task.md: t2s.rpyconv is a required installer input (no partial installer):\n{required}"
    );
    assert!(
        code.contains("$dataDir 's2t.rpyconv'"),
        "C-84: s2t.rpyconv stays required"
    );
}

fn built_msi(clause: &str) -> PathBuf {
    let msi = PathBuf::from(std::env::var_os("RPY_SMOKE_MSI").unwrap_or_else(|| {
        panic!("{clause}: RPY_SMOKE_MSI is not set; this CI-only test checks the built MSI (design.md B.7)")
    }));
    assert!(
        msi.is_file(),
        "{clause}: RPY_SMOKE_MSI = {} is not a file",
        msi.display()
    );
    msi
}

#[cfg(windows)]
#[test]
#[ignore = "CI only: needs RPY_SMOKE_MSI (the built MSI); run with --ignored"]
fn c84_built_msi_installs_t2s_converter() {
    use rpy_acceptance::win::msi_query;
    let msi = built_msi("C-84");
    let files = msi_query(&msi, "SELECT `FileName`, `Component_` FROM `File`", 2).expect("C-84: query File");
    let comps = msi_query(&msi, "SELECT `Component`, `Directory_` FROM `Component`", 2).expect("query Component");
    let dirs = msi_query(&msi, "SELECT `Directory`, `DefaultDir` FROM `Directory`", 2).expect("query Directory");
    let long = |n: &str| n.rsplit('|').next().unwrap_or(n).to_string();
    for name in ["t2s.rpyconv", "s2t.rpyconv", "system.rpylex"] {
        let rows: Vec<&Vec<String>> = files.iter().filter(|r| long(&r[0]) == name).collect();
        assert_eq!(
            rows.len(),
            1,
            "C-84: the built MSI installs exactly one {name}: {files:?}"
        );
        let dir = comps
            .iter()
            .find(|c| c[0] == rows[0][1])
            .map(|c| c[1].clone())
            .expect("C-84: the file's component");
        let default_dir = dirs
            .iter()
            .find(|d| d[0] == dir)
            .map(|d| long(&d[1]))
            .unwrap_or_default();
        assert_eq!(
            default_dir, "data",
            "C-84: {name} installs into data\\ (directory {dir})"
        );
    }
}

#[test]
#[ignore = "CI only: needs RPY_SMOKE_MSI (the built MSI); run with --ignored"]
fn c98_built_msi_at_most_20_mib() {
    let msi = built_msi("C-98");
    let size = std::fs::metadata(&msi).unwrap().len();
    println!("C-98: {} is {size} bytes", msi.display());
    assert!(size <= 20 * 1024 * 1024, "C-98: the MSI is {size} bytes > 20 MiB");
}

#[test]
#[ignore = "CI only: needs RPY_SMOKE_MSI (the built MSI); run with --ignored"]
fn c99_checksum_file_beside_the_msi() {
    let msi = built_msi("C-99");
    let name = msi.file_name().unwrap().to_str().expect("ASCII MSI name").to_string();
    let sum_path = msi.with_file_name(format!("{name}.sha256"));
    let sum = std::fs::read(&sum_path)
        .unwrap_or_else(|e| panic!("C-99: the build writes {} beside the MSI: {e}", sum_path.display()));
    assert!(sum.is_ascii(), "C-99: the checksum file is ASCII");
    assert!(!sum.starts_with(&[0xEF, 0xBB, 0xBF]), "C-99: no BOM");
    assert!(
        !sum.contains(&b'\r'),
        "C-99: no CR (sha256sum -c accepts LF only): {sum:?}"
    );
    let want = format!(
        "{}  {name}\n",
        rpy_acceptance::sha256_hex(&std::fs::read(&msi).unwrap())
    );
    assert_eq!(
        String::from_utf8_lossy(&sum),
        want,
        "C-99: one line: the lowercase SHA-256 of the final MSI, two spaces, the file name, one LF"
    );
}

#[test]
fn c99_sha256_helper_matches_known_vectors() {
    use rpy_acceptance::sha256_hex;
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
    let big: Vec<u8> = (0..100_000u32).map(|i| (i % 251) as u8).collect();
    assert_eq!(sha256_hex(&big), BIG_SHA256, "a multi-block input");
}

const BIG_SHA256: &str = "cd2df694e424bc7968cc37f47751019e5ca0cd1bdf2e479ea537c3a1c32ee1aa";
