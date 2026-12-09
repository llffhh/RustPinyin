#![cfg(feature = "store")]
//! Unit tests for the user store (C-29 to C-36, C-47; E-06 to E-12). Each test works in its own scratch
//! directory under the system temporary directory and removes it afterwards.

use std::io::Cursor;
use std::path::{Path, PathBuf};

use rpy_dict::{CompiledLexicon, DataKind, Recovery, UserStore, backup_time_of};
use rpy_engine::{LearnRecord, Syllable};

const DB: &str = "userdict.sqlite3";
const HEADER: &str = "# rustpinyin-userdict v1";

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir =
            std::env::temp_dir().join(format!("rpy-dict-store-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch directory");
        Scratch(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn syllables(pinyin: &str) -> Vec<Syllable> {
    pinyin
        .split_whitespace()
        .map(|s| Syllable::parse(s).expect("inventory syllable"))
        .collect()
}

fn rec(text: &str, pinyin: &str) -> LearnRecord {
    LearnRecord {
        text: text.to_string(),
        syllables: syllables(pinyin),
    }
}

fn open(dir: &Path) -> UserStore {
    UserStore::open(dir).expect("store opens").0
}

fn texts(store: &UserStore) -> Vec<String> {
    store
        .entries()
        .expect("entries")
        .into_iter()
        .map(|e| e.text)
        .collect()
}

fn backup_times(dir: &Path) -> Vec<u64> {
    let mut times: Vec<u64> = match std::fs::read_dir(dir.join("backup")) {
        Ok(rd) => rd
            .flatten()
            .filter_map(|e| backup_time_of(&e.file_name().to_string_lossy()))
            .collect(),
        Err(_) => Vec::new(),
    };
    times.sort_unstable();
    times
}

fn count_files(dir: &Path) -> usize {
    std::fs::read_dir(dir)
        .map(|rd| rd.flatten().count())
        .unwrap_or(0)
}

fn corrupt_db(dir: &Path) {
    std::fs::write(dir.join(DB), vec![0x42u8; 8192]).expect("overwrite the store file");
}

// ----------------------------------------------------------------------------- learning (C-30, C-31)

#[test]
fn learning_inserts_then_increments_the_count() {
    let s = Scratch::new("learn-count");
    let mut store = open(s.path());
    store.learn(&rec("你好", "ni hao"), 100).expect("learn");
    store.learn(&rec("你好", "ni hao"), 200).expect("learn");
    let entries = store.entries().expect("entries");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].count, 2);
    assert_eq!(entries[0].last_used, 200);
}

#[test]
fn last_used_never_moves_backwards() {
    let s = Scratch::new("last-used");
    let mut store = open(s.path());
    store.learn(&rec("你好", "ni hao"), 300).expect("learn");
    store.learn(&rec("你好", "ni hao"), 100).expect("learn");
    let entries = store.entries().expect("entries");
    assert_eq!(entries[0].count, 2);
    assert_eq!(entries[0].last_used, 300);
}

#[test]
fn the_same_text_with_another_reading_is_a_separate_entry() {
    let s = Scratch::new("readings");
    let mut store = open(s.path());
    store.learn(&rec("长", "chang"), 1).expect("learn");
    store.learn(&rec("长", "zhang"), 1).expect("learn");
    assert_eq!(store.len().expect("len"), 2);
}

#[test]
fn a_text_of_32_characters_is_accepted_and_33_is_rejected() {
    let s = Scratch::new("text-length");
    let mut store = open(s.path());
    store
        .learn(&rec(&"字".repeat(32), "ni"), 1)
        .expect("32 chars is valid");
    let err = store
        .learn(&rec(&"字".repeat(33), "ni"), 1)
        .expect_err("33 chars is invalid");
    assert_eq!(err.code(), "E-12");
    assert_eq!(store.len().expect("len"), 1);
}

#[test]
fn invalid_records_are_rejected_with_e12_and_nothing_is_written() {
    let s = Scratch::new("invalid");
    let mut store = open(s.path());
    let cases = [
        rec("", "ni"),
        rec("ni\tx", "ni"),
        LearnRecord {
            text: "你".to_string(),
            syllables: Vec::new(),
        },
    ];
    for case in &cases {
        let err = store.learn(case, 1).expect_err("invalid record");
        assert_eq!(err.code(), "E-12");
        let err = store.forget(case).expect_err("forget validates too");
        assert_eq!(err.code(), "E-12");
    }
    assert!(store.is_empty().expect("is_empty"));
}

#[test]
fn forget_reports_whether_the_entry_existed() {
    let s = Scratch::new("forget");
    let mut store = open(s.path());
    store.learn(&rec("你好", "ni hao"), 1).expect("learn");
    assert!(store.forget(&rec("你好", "ni hao")).expect("forget"));
    assert!(!store.forget(&rec("你好", "ni hao")).expect("forget again"));
    assert!(store.is_empty().expect("is_empty"));
}

#[test]
fn entries_are_listed_by_text_then_reading() {
    let s = Scratch::new("ordering");
    let mut store = open(s.path());
    store.learn(&rec("头发", "tou fa"), 1).expect("learn");
    store.learn(&rec("你好", "ni hao"), 1).expect("learn");
    store.learn(&rec("长", "zhang"), 1).expect("learn");
    store.learn(&rec("长", "chang"), 1).expect("learn");
    let listed = store.entries().expect("entries");
    let keys: Vec<(String, Vec<Syllable>)> =
        listed.into_iter().map(|e| (e.text, e.syllables)).collect();
    assert_eq!(
        keys.iter().map(|k| k.0.as_str()).collect::<Vec<_>>(),
        vec!["你好", "头发", "长", "长"]
    );
    assert_eq!(keys[2].1, syllables("chang"));
    assert_eq!(keys[3].1, syllables("zhang"));
}

// ----------------------------------------------------------------------------- export and import (C-34, C-35)

#[test]
fn an_export_imports_into_an_empty_store_unchanged() {
    let a_dir = Scratch::new("export-a");
    let b_dir = Scratch::new("export-b");
    let mut a = open(a_dir.path());
    a.learn(&rec("你好", "ni hao"), 100).expect("learn");
    a.learn(&rec("你好", "ni hao"), 150).expect("learn");
    a.learn(&rec("头发", "tou fa"), 90).expect("learn");

    let mut out = Vec::new();
    assert_eq!(a.export(&mut out).expect("export"), 2);
    let text = String::from_utf8(out.clone()).expect("utf-8 export");
    assert!(text.starts_with(&format!("{HEADER}\n")));

    let mut b = open(b_dir.path());
    let report = b.import(&mut Cursor::new(out)).expect("import");
    assert_eq!((report.added, report.merged), (2, 0));
    assert!(report.skipped.is_empty());
    assert_eq!(b.entries().expect("entries"), a.entries().expect("entries"));
}

#[test]
fn importing_an_export_again_merges_the_counts() {
    let s = Scratch::new("merge");
    let mut store = open(s.path());
    store.learn(&rec("你好", "ni hao"), 100).expect("learn");
    store.learn(&rec("你好", "ni hao"), 120).expect("learn");
    let mut out = Vec::new();
    store.export(&mut out).expect("export");

    let report = store.import(&mut Cursor::new(out)).expect("import");
    assert_eq!((report.added, report.merged), (0, 1));
    let entries = store.entries().expect("entries");
    assert_eq!(entries[0].count, 4);
    assert_eq!(entries[0].last_used, 120);
}

#[test]
fn bad_import_lines_are_skipped_and_reported_by_line_number() {
    let s = Scratch::new("bad-lines");
    let mut store = open(s.path());
    let text = format!(
        "{HEADER}\n你好\tni hao\t3\t100\nonly three\tni\t1\n字\txx\t1\t1\n\n头发\ttou fa\t1\t5\n"
    );
    let report = store
        .import(&mut Cursor::new(text.into_bytes()))
        .expect("import");
    assert_eq!(report.added, 2);
    let lines: Vec<usize> = report.skipped.iter().map(|s| s.line).collect();
    assert_eq!(lines, vec![3, 4, 5]);
    assert!(report.skipped.iter().all(|s| s.error.code() == "E-10"));
}

#[test]
fn an_import_without_the_header_is_refused() {
    let s = Scratch::new("no-header");
    let mut store = open(s.path());
    let err = store
        .import(&mut Cursor::new(b"you\tni\t1\t1\n".to_vec()))
        .expect_err("missing header");
    assert_eq!(err.code(), "E-09");
    assert!(store.is_empty().expect("is_empty"));
}

#[test]
fn an_import_that_is_not_utf8_is_refused() {
    let s = Scratch::new("not-utf8");
    let mut store = open(s.path());
    let mut bytes = format!("{HEADER}\n").into_bytes();
    bytes.extend_from_slice(&[0xFF, 0xFE, b'\n']);
    let err = store
        .import(&mut Cursor::new(bytes))
        .expect_err("not utf-8");
    assert_eq!(err.code(), "E-09");
}

// ----------------------------------------------------------------------------- clear and backups (C-33, C-36)

#[test]
fn clear_removes_the_entries_and_keeps_the_backups() {
    let s = Scratch::new("clear");
    let mut store = open(s.path());
    store.learn(&rec("你好", "ni hao"), 1).expect("learn");
    store.backup_now(1000).expect("backup");
    store.clear().expect("clear");
    assert!(store.is_empty().expect("is_empty"));
    assert_eq!(backup_times(s.path()), vec![1000]);
}

#[test]
fn only_the_three_newest_backups_are_kept() {
    let s = Scratch::new("backups");
    let store = open(s.path());
    for time in [100, 200, 300, 400, 500] {
        store.backup_now(time).expect("backup");
    }
    assert_eq!(backup_times(s.path()), vec![300, 400, 500]);
}

#[test]
fn restore_puts_back_the_newest_backup_and_moves_the_old_store_aside() {
    let s = Scratch::new("restore");
    let mut store = open(s.path());
    store.learn(&rec("你好", "ni hao"), 10).expect("learn");
    store.backup_now(1000).expect("backup");
    store.learn(&rec("头发", "tou fa"), 2000).expect("learn");
    assert_eq!(store.len().expect("len"), 2);

    let time = store.restore_latest_backup(3000).expect("restore");
    assert_eq!(time, 1000);
    assert_eq!(texts(&store), vec!["你好".to_string()]);
    assert!(count_files(&s.path().join("replaced")) >= 1);
}

#[test]
fn restore_without_any_backup_fails_with_e06() {
    let s = Scratch::new("restore-none");
    let mut store = open(s.path());
    let err = store
        .restore_latest_backup(1)
        .expect_err("no backup exists");
    assert_eq!(err.code(), "E-06");
}

// ----------------------------------------------------------------------------- recovery (C-32, E-07, E-08)

#[test]
fn a_corrupt_store_is_moved_aside_and_rebuilt_from_the_newest_backup() {
    let s = Scratch::new("corrupt-backup");
    {
        let mut store = open(s.path());
        store.learn(&rec("你好", "ni hao"), 10).expect("learn");
        store.backup_now(1000).expect("backup");
        store.learn(&rec("头发", "tou fa"), 20).expect("learn");
    }
    corrupt_db(s.path());

    let (store, report) = UserStore::open(s.path()).expect("recovered open");
    assert_eq!(
        report.recovered,
        Some(Recovery::FromBackup { backup_time: 1000 })
    );
    assert_eq!(texts(&store), vec!["你好".to_string()]);
    assert!(count_files(&s.path().join("corrupt")) >= 1);
}

#[test]
fn a_corrupt_store_without_a_backup_is_replaced_by_an_empty_store() {
    let s = Scratch::new("corrupt-empty");
    {
        let mut store = open(s.path());
        store.learn(&rec("你好", "ni hao"), 10).expect("learn");
    }
    corrupt_db(s.path());

    let (store, report) = UserStore::open(s.path()).expect("recovered open");
    assert_eq!(report.recovered, Some(Recovery::Empty));
    assert!(store.is_empty().expect("is_empty"));
    assert!(count_files(&s.path().join("corrupt")) >= 1);
}

#[test]
fn a_store_from_a_newer_schema_is_refused_and_left_untouched() {
    let s = Scratch::new("too-new");
    {
        let mut store = open(s.path());
        store.learn(&rec("你好", "ni hao"), 10).expect("learn");
    }
    {
        let conn = rusqlite::Connection::open(s.path().join(DB)).expect("open for the test");
        conn.pragma_update(None, "user_version", 99)
            .expect("set a newer version");
    }

    let err = match UserStore::open(s.path()) {
        Ok(_) => panic!("a newer schema must be refused"),
        Err(e) => e,
    };
    assert_eq!(err.code(), "E-08");

    let conn = rusqlite::Connection::open(s.path().join(DB)).expect("reopen");
    let version: i64 = conn
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .expect("read version");
    assert_eq!(version, 99);
    assert_eq!(count_files(&s.path().join("corrupt")), 0);
}

// ----------------------------------------------------------------------------- user layer (C-47, C-30)

#[test]
fn the_user_layer_compiles_to_a_readable_lexicon_with_last_used() {
    let s = Scratch::new("layer");
    let mut store = open(s.path());
    store.learn(&rec("你好", "ni hao"), 100).expect("learn");
    store.learn(&rec("你好", "ni hao"), 120).expect("learn");
    store.learn(&rec("头发", "tou fa"), 50).expect("learn");

    let bytes = store.compile_layer().expect("compile");
    let layer = CompiledLexicon::from_bytes(bytes).expect("readable layer");
    assert_eq!(layer.meta().kind, DataKind::UserLayer);
    assert_eq!(layer.len(), 2);
    layer.verify_checksum().expect("checksum");
}

#[test]
fn above_200000_entries_the_least_used_entry_is_evicted() {
    let s = Scratch::new("evict");
    let mut store = open(s.path());
    {
        let conn = rusqlite::Connection::open(s.path().join(DB)).expect("open for the test");
        conn.execute_batch("BEGIN").expect("begin");
        {
            let mut stmt = conn
                .prepare(
                    "INSERT INTO entries (text, syllables, count, last_used, created) VALUES (?1, 'ni', 1, 1, 1)",
                )
                .expect("prepare");
            for i in 0..200_000u32 {
                stmt.execute([format!("字{i}")]).expect("bulk insert");
            }
        }
        conn.execute_batch("COMMIT").expect("commit");
    }
    assert_eq!(store.len().expect("len"), 200_000);

    store.learn(&rec("你好", "ni hao"), 1000).expect("learn");
    assert_eq!(store.len().expect("len"), 200_000);
    assert!(texts(&store).contains(&"你好".to_string()));
}
