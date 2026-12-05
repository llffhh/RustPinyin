//! Acceptance tests: `rpy-ctl` (design.md B.7).
//! Covers C-80 (usage errors, `--yes` guard, config-path, exit codes 0/1/2, and status, import,
//! export, clear against a test broker reached through `RPY_PIPE_NAME`), C-83 (`--yes` guard),
//! E-10 and E-22 as printed by rpy-ctl. Windows-only.
//! Commands that act on the real per-user data or the system (restore-backup, check-config,
//! enable, delete-my-data) run as smoke tests on the staging VM.
#![cfg(windows)]

use std::process::{Command, Output};
use std::time::Duration;

use rpy_acceptance::win::*;
use rpy_acceptance::*;

fn ctl(args: &[&str]) -> Output {
    Command::new(bin_path("rpy-ctl"))
        .args(args)
        .env_remove("RPY_PIPE_NAME")
        .output()
        .expect("run rpy-ctl")
}

/// Runs rpy-ctl against a test broker. RPY_PIPE_NAME is the only override rpy-ctl has (C-80).
fn ctl_at(b: &TestBroker, args: &[&str]) -> Output {
    Command::new(bin_path("rpy-ctl"))
        .args(args)
        .env("RPY_PIPE_NAME", &b.pipe)
        .output()
        .expect("run rpy-ctl")
}

fn out_text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn numbers(t: &str) -> Vec<usize> {
    t.split(|c: char| !c.is_ascii_digit())
        .filter_map(|n| n.parse().ok())
        .collect()
}

#[test]
fn c80_usage_errors_exit_2() {
    for args in [
        &[][..],
        &["no-such-command"],
        &["export"],
        &["import"],
        &["status", "extra", "args", "--bogus"],
    ] {
        let o = ctl(args);
        assert_eq!(o.status.code(), Some(2), "C-80: usage error exits 2 for {args:?}");
    }
}

#[test]
fn c80_destructive_commands_need_yes() {
    for args in [&["clear"][..], &["restore-backup"], &["delete-my-data"]] {
        let o = ctl(args);
        assert_eq!(
            o.status.code(),
            Some(2),
            "C-80/C-83: {args:?} without --yes does nothing and exits 2"
        );
    }
}

#[test]
fn c80_config_path() {
    let o = ctl(&["config-path"]);
    assert_eq!(o.status.code(), Some(0), "C-80: config-path exits 0");
    let out = String::from_utf8_lossy(&o.stdout);
    let line = out.trim();
    let p = std::path::Path::new(line);
    assert!(p.is_absolute(), "C-80: prints the full path, got {line:?}");
    assert!(
        line.to_ascii_lowercase().ends_with(r"rustpinyin\shared\config.toml"),
        "C-80/C-40/B.4: %LOCALAPPDATA%\\RustPinyin\\shared\\config.toml, got {line:?}"
    );
    let local = std::env::var("LOCALAPPDATA").expect("LOCALAPPDATA");
    assert!(
        line.to_ascii_lowercase().starts_with(&local.to_ascii_lowercase()),
        "C-80: under %LOCALAPPDATA%"
    );
}

// ----------------------------------------------------------------------------- C-80 against a test broker

#[test]
fn c80_status_import_export_clear_via_rpy_pipe_name() {
    let b = TestBroker::start();
    let mut tip = b.tip();

    let o = ctl_at(&b, &["status"]);
    assert_eq!(o.status.code(), Some(0), "C-80: status exits 0: {}", out_text(&o));

    let o = ctl_at(&b, &["import", fixture("import_mixed.txt").to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(0), "C-80: import exits 0: {}", out_text(&o));
    let t = out_text(&o);
    let n = numbers(&t);
    assert!(
        n.contains(&2) && n.contains(&3) && n.contains(&4) && n.contains(&5),
        "C-80: prints added (2), skipped (3) and the skipped 1-based line numbers 3, 4, 5: {t}"
    );
    assert!(
        t.contains("E-10"),
        "C-80/E-10: prints the skipped lines' error code: {t}"
    );
    for typed in ["你好", "号"] {
        assert!(!t.contains(typed), "C-80: prints no typed text ({typed}): {t}");
    }
    assert!(
        wait_until(Duration::from_secs(2), || status_entries(&mut tip) == 2),
        "C-80: the import reached the test broker named by RPY_PIPE_NAME"
    );

    let dir = tempfile::tempdir().unwrap();
    let exp = dir.path().join("export.txt");
    let o = ctl_at(&b, &["export", exp.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(0), "C-80: export exits 0: {}", out_text(&o));
    let body = std::fs::read_to_string(&exp).expect("C-80: export writes the file");
    assert!(
        body.starts_with("# rustpinyin-userdict v1"),
        "C-80/C-34: the export file has the C-34 header"
    );
    assert_eq!(
        body.lines().skip(1).filter(|l| !l.trim().is_empty()).count(),
        2,
        "C-80: both entries exported"
    );
    assert!(!out_text(&o).contains("你好"), "C-80: export prints no typed text");

    let o = ctl_at(&b, &["clear"]);
    assert_eq!(o.status.code(), Some(2), "C-80: clear without --yes exits 2");
    assert_eq!(status_entries(&mut tip), 2, "C-80: and does nothing");
    let o = ctl_at(&b, &["clear", "--yes"]);
    assert_eq!(o.status.code(), Some(0), "C-80: clear --yes exits 0: {}", out_text(&o));
    assert!(
        wait_until(Duration::from_secs(2), || status_entries(&mut tip) == 0),
        "C-80/C-36: cleared"
    );
}

#[test]
fn c80_failure_exits_1_with_error_code() {
    let b = TestBroker::start();
    let o = ctl_at(&b, &["export", r"\\server\share\export.txt"]);
    let t = out_text(&o);
    assert_eq!(o.status.code(), Some(1), "C-80: a failed command exits 1: {t}");
    assert!(t.contains("E-22"), "C-80/E-22: prints the E-xx code: {t}");
}
