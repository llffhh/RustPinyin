//! Acceptance tests (design.md revision 6, release 0.1.2): C-102, one copy of the system data per process, through
//! `rpy_tip::data::load_system` (A.6), with C-66 failure reporting. Portable: `rpy_tip::data` builds on every target.
//! The memory limits of C-102 are in `memory_c102.rs` (a binary of its own with the counting allocator).
//!
//! The sharing is process-wide, so every test here uses a data directory of its own and no test depends on another
//! test's loads; the tests can run in parallel and in any order.
//!
//! Written by the Phase 1.5 Reviewer. Read-only for the Coder.

use std::path::Path;
use std::sync::{Arc, Barrier};

use rpy_acceptance::*;
use rpy_dict::{DataKind, LexiconMeta, compile_converter, compile_lexicon};
use rpy_engine::{LexEntry, SyllablePattern};
use rpy_tip::data::{SystemData, load_system};

const LEXICON: &str = "system.rpylex";
const S2T: &str = "s2t.rpyconv";
const T2S: &str = "t2s.rpyconv";

fn lex_meta() -> LexiconMeta {
    LexiconMeta {
        kind: DataKind::SystemLexicon,
        id: "luna-pinyin".into(),
        license: "LGPL-3.0".into(),
        source: "rime/rime-luna-pinyin@0123abcd".into(),
    }
}

fn conv_meta(id: &str) -> LexiconMeta {
    LexiconMeta {
        kind: DataKind::Converter,
        id: id.into(),
        license: "Apache-2.0".into(),
        source: "BYVoid/OpenCC@0123abcd".into(),
    }
}

/// The version marker: `ban ben` gives 版本一 in version 1 and 版本二 in version 2.
fn marker(version: u8) -> &'static str {
    if version == 1 { "版本一" } else { "版本二" }
}

fn lexicon_bytes(version: u8) -> Vec<u8> {
    let mut v: Vec<LexEntry> = fixture_system_entries();
    v.push(entry(marker(version), "ban ben yi", 10));
    must(compile_lexicon(&lex_meta(), &v), "compile_lexicon")
}

fn s2t_bytes(version: u8) -> Vec<u8> {
    let to = if version == 1 { '發' } else { '髮' };
    must(
        compile_converter(&conv_meta("s2t"), &[], &[('发', vec![to])]),
        "compile_converter s2t",
    )
}

fn t2s_bytes() -> Vec<u8> {
    must(
        compile_converter(&conv_meta("t2s"), &[], &[('發', vec!['发'])]),
        "compile_converter t2s",
    )
}

fn write_all(dir: &Path, version: u8) {
    std::fs::write(dir.join(LEXICON), lexicon_bytes(version)).unwrap();
    std::fs::write(dir.join(S2T), s2t_bytes(version)).unwrap();
    std::fs::write(dir.join(T2S), t2s_bytes()).unwrap();
}

/// The version of the loaded lexicon, from its marker entry.
fn version_of(d: &SystemData) -> Option<u8> {
    let lex = d.lexicon.as_ref()?;
    let mut out = Vec::new();
    let pat: Vec<SyllablePattern> = syls("ban ben yi")
        .into_iter()
        .map(|s| SyllablePattern::AnyOf(vec![s]))
        .collect();
    lex.lookup(&pat, &mut out);
    if out.iter().any(|e| e.text == marker(1)) {
        Some(1)
    } else if out.iter().any(|e| e.text == marker(2)) {
        Some(2)
    } else {
        None
    }
}

fn loaded_fully(d: &SystemData, what: &str) {
    assert!(d.failures.is_empty(), "{what}: no failures, got {:?}", d.failures);
    assert!(d.lexicon.is_some(), "{what}: the lexicon is loaded");
    assert!(d.converter.is_some(), "{what}: the s2t converter is loaded");
    assert!(d.simplifier.is_some(), "{what}: the t2s converter is loaded (C-66)");
}

fn same_data(a: &SystemData, b: &SystemData, what: &str) {
    assert!(
        Arc::ptr_eq(a.lexicon.as_ref().unwrap(), b.lexicon.as_ref().unwrap()),
        "{what}: the same lexicon is returned"
    );
    assert!(
        Arc::ptr_eq(a.converter.as_ref().unwrap(), b.converter.as_ref().unwrap()),
        "{what}: the same s2t converter is returned"
    );
    assert!(
        Arc::ptr_eq(a.simplifier.as_ref().unwrap(), b.simplifier.as_ref().unwrap()),
        "{what}: the same t2s converter is returned"
    );
}

#[test]
fn c102_same_directory_returns_the_same_data_without_reading_again() {
    let dir = tempfile::tempdir().unwrap();
    write_all(dir.path(), 1);
    let a = load_system(Some(dir.path()));
    loaded_fully(&a, "C-102: first load");
    // C-102 "Upgrade": no data file stays open after loading, so each can be removed.
    for f in [LEXICON, S2T, T2S] {
        std::fs::remove_file(dir.path().join(f))
            .unwrap_or_else(|e| panic!("C-102: {f} is not held open after loading: {e}"));
    }
    let b = load_system(Some(dir.path()));
    loaded_fully(
        &b,
        "C-102: a further load while the data is held does not read the files again (they are gone)",
    );
    same_data(&a, &b, "C-102 Sharing");
    let c = load_system(Some(dir.path()));
    same_data(&a, &c, "C-102 Sharing (third holder)");
}

#[test]
fn c102_files_replaced_while_held_are_read_again_after_the_last_release() {
    let dir = tempfile::tempdir().unwrap();
    write_all(dir.path(), 1);
    let a = load_system(Some(dir.path()));
    loaded_fully(&a, "C-102: first load");
    assert_eq!(version_of(&a), Some(1));
    // The installer replaces the files while an app still holds the data (C-102 "Upgrade").
    write_all(dir.path(), 2);
    let b = load_system(Some(dir.path()));
    same_data(
        &a,
        &b,
        "C-102: a running app keeps the data it loaded while anyone holds it",
    );
    assert_eq!(version_of(&b), Some(1), "C-102: still the data loaded first");
    drop(a);
    let c = load_system(Some(dir.path()));
    assert_eq!(
        version_of(&c),
        Some(1),
        "C-102: one holder (b) remains, so the data is still shared"
    );
    drop(b);
    drop(c);
    let d = load_system(Some(dir.path()));
    loaded_fully(&d, "C-102 Release: load after the last holder is gone");
    assert_eq!(
        version_of(&d),
        Some(2),
        "C-102 Release: when the last holder is gone, the next load reads the files again"
    );
    assert_eq!(
        d.converter.as_ref().unwrap().to_traditional("发"),
        "髮",
        "C-102 Release: the s2t converter is read again too"
    );
}

#[test]
fn c102_two_threads_loading_at_once_get_one_copy() {
    let dir = tempfile::tempdir().unwrap();
    write_all(dir.path(), 1);
    for round in 0..20 {
        let barrier = Arc::new(Barrier::new(4));
        let handles: Vec<_> = (0..4)
            .map(|_| {
                let barrier = Arc::clone(&barrier);
                let p = dir.path().to_path_buf();
                std::thread::spawn(move || {
                    barrier.wait();
                    load_system(Some(&p))
                })
            })
            .collect();
        let got: Vec<SystemData> = handles.into_iter().map(|h| h.join().unwrap()).collect();
        for (i, d) in got.iter().enumerate() {
            loaded_fully(d, &format!("C-102 round {round}, thread {i}"));
            same_data(
                &got[0],
                d,
                &format!("C-102 Two threads at once (round {round}, thread {i}): each file is loaded once"),
            );
        }
        // Everything is dropped here, so the next round starts with nothing held.
    }
}

#[test]
fn c102_failed_files_are_not_remembered_and_each_call_reports_its_own() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(S2T), s2t_bytes(1)).unwrap();
    std::fs::write(dir.path().join(T2S), t2s_bytes()).unwrap();
    let a = load_system(Some(dir.path()));
    assert!(a.lexicon.is_none(), "C-66: the missing lexicon is not loaded");
    assert_eq!(a.failures, vec!["E-03"], "C-66: one E-code per file that failed");
    assert!(
        a.converter.is_some() && a.simplifier.is_some(),
        "C-66: either failure leaves the other parts working"
    );
    let b = load_system(Some(dir.path()));
    assert_eq!(
        b.failures,
        vec!["E-03"],
        "C-102 Failures: each call reports its own failures, also while other data is shared"
    );
    std::fs::write(dir.path().join(LEXICON), lexicon_bytes(1)).unwrap();
    let c = load_system(Some(dir.path()));
    assert!(
        c.failures.is_empty() && c.lexicon.is_some(),
        "C-102 Failures: a file that failed is not remembered; the next load tries it again: {:?}",
        c.failures
    );
    assert!(
        Arc::ptr_eq(a.converter.as_ref().unwrap(), c.converter.as_ref().unwrap())
            && Arc::ptr_eq(a.simplifier.as_ref().unwrap(), c.simplifier.as_ref().unwrap()),
        "C-102 Sharing: the converters still held are shared"
    );

    let bad = tempfile::tempdir().unwrap();
    write_all(bad.path(), 1);
    std::fs::write(bad.path().join(S2T), b"not a converter at all").unwrap();
    let d = load_system(Some(bad.path()));
    assert_eq!(
        d.failures.len(),
        1,
        "C-66: one failure for the broken s2t file: {:?}",
        d.failures
    );
    assert!(["E-04", "E-05"].contains(&d.failures[0]), "C-66: {:?}", d.failures);
    assert!(d.converter.is_none() && d.lexicon.is_some() && d.simplifier.is_some());
    let e = load_system(Some(bad.path()));
    assert_eq!(
        e.failures, d.failures,
        "C-102 Failures: the next call tries the broken file again and reports it again"
    );
    std::fs::write(bad.path().join(S2T), s2t_bytes(1)).unwrap();
    let f = load_system(Some(bad.path()));
    assert!(
        f.failures.is_empty() && f.converter.is_some(),
        "C-102 Failures: the repaired file is loaded: {:?}",
        f.failures
    );
}

#[test]
fn c102_missing_directory_reports_e03_for_each_file() {
    let d = load_system(None);
    assert!(d.lexicon.is_none() && d.converter.is_none() && d.simplifier.is_none());
    assert_eq!(
        d.failures,
        vec!["E-03", "E-03", "E-03"],
        "C-66/A.6: one E-code per file that failed (system.rpylex, s2t.rpyconv, t2s.rpyconv)"
    );
    let dir = tempfile::tempdir().unwrap();
    let d = load_system(Some(&dir.path().join("no-such-dir")));
    assert_eq!(d.failures, vec!["E-03", "E-03", "E-03"], "C-66: missing files");
}

#[test]
fn c102_different_directories_are_not_shared() {
    let one = tempfile::tempdir().unwrap();
    let two = tempfile::tempdir().unwrap();
    write_all(one.path(), 1);
    write_all(two.path(), 2);
    let a = load_system(Some(one.path()));
    let b = load_system(Some(two.path()));
    loaded_fully(&a, "C-102");
    loaded_fully(&b, "C-102");
    assert_eq!(version_of(&a), Some(1));
    assert_eq!(version_of(&b), Some(2), "C-102: sharing is for the same directory only");
}

/// C-102 "Unloading the DLL": shared data never makes `DllCanUnloadNow` return S_FALSE.
#[cfg(windows)]
#[test]
fn c102_shared_data_does_not_keep_the_dll_loaded() {
    let dir = tempfile::tempdir().unwrap();
    write_all(dir.path(), 1);
    let a = load_system(Some(dir.path()));
    loaded_fully(&a, "C-102");
    assert_eq!(
        rpy_tip::DllCanUnloadNow(),
        0,
        "C-102: with shared data held and no COM object alive, DllCanUnloadNow returns S_OK"
    );
    drop(a);
}
