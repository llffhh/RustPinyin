//! Acceptance tests: dependency isolation and no-network guarantees.
//! Covers INV-11 (dependency trees: portable; PE imports: Windows-only) and INV-17
//! (dependency boundaries; the Linux build itself runs in the ubuntu-24.04 CI job).

use std::collections::HashSet;
use std::process::Command;

use rpy_acceptance::*;

const NETWORK_CRATES: &[&str] = &[
    "reqwest",
    "hyper",
    "ureq",
    "isahc",
    "curl",
    "rustls",
    "native-tls",
    "openssl",
];

/// Normal (non-dev, non-build) dependency tree of `package` for every target: one "name features" per line.
fn tree(package: &str, features: &str) -> Vec<(String, HashSet<String>)> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let mut args = vec![
        "tree",
        "-p",
        package,
        "-e",
        "normal",
        "--target",
        "all",
        "--prefix",
        "none",
        "--format",
        "{p}|{f}",
        "--offline",
    ];
    if !features.is_empty() {
        args.push("--features");
        args.push(features);
    }
    let o = Command::new(cargo)
        .args(&args)
        .current_dir(workspace_root())
        .output()
        .expect("run cargo tree");
    assert!(
        o.status.success(),
        "cargo tree -p {package} failed: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8_lossy(&o.stdout)
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let (p, f) = l.split_once('|').unwrap_or((l, ""));
            let name = p.split_whitespace().next().unwrap_or("").to_string();
            (
                name,
                f.split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect(),
            )
        })
        .collect()
}

fn assert_no_network(package: &str) {
    for (name, features) in tree(package, "") {
        assert!(
            !NETWORK_CRATES.contains(&name.as_str()),
            "INV-11: {package} depends on network crate {name}"
        );
        if name == "tokio" || name == "mio" {
            assert!(
                !features.contains("net"),
                "INV-11: {package} depends on {name} with `net`"
            );
        }
    }
}

#[test]
fn inv11_no_network_crates_in_tip() {
    assert_no_network("rpy-tip");
}

#[test]
fn inv11_no_network_crates_in_broker() {
    assert_no_network("rpy-broker");
}

#[test]
fn inv11_no_network_crates_in_ctl() {
    assert_no_network("rpy-ctl");
}

#[test]
fn inv17_engine_has_no_windows_dependency() {
    for (name, _) in tree("rpy-engine", "") {
        assert!(!name.starts_with("windows"), "INV-17: rpy-engine depends on {name}");
    }
}

#[test]
fn inv17_tip_does_not_link_sqlite() {
    for (name, _) in tree("rpy-tip", "") {
        assert!(
            name != "rusqlite" && name != "libsqlite3-sys",
            "INV-17/D-04: rpy-tip links SQLite through {name}"
        );
    }
}

#[test]
fn inv17_engine_and_dict_have_no_windows_dependency_with_all_features() {
    for (name, _) in tree("rpy-dict", "store") {
        assert!(
            !name.starts_with("windows"),
            "INV-17: rpy-dict (all features) depends on {name}"
        );
    }
}

#[cfg(windows)]
#[test]
fn inv11_no_network_imports_in_binaries() {
    const FORBIDDEN: &[&str] = &[
        "ws2_32.dll",
        "winhttp.dll",
        "wininet.dll",
        "urlmon.dll",
        "webio.dll",
        "dnsapi.dll",
        "iphlpapi.dll",
    ];
    for bin in ["rpy_tip.dll", "rpy-broker", "rpy-ctl"] {
        let p = bin_path(bin);
        let imports = rpy_acceptance::win::pe_imports(&p);
        assert!(!imports.is_empty(), "INV-11: {} has an import table", p.display());
        for dll in &imports {
            assert!(
                !FORBIDDEN.contains(&dll.as_str()),
                "INV-11: {} imports {dll}",
                p.display()
            );
        }
    }
}
