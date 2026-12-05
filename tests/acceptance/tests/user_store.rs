//! Acceptance tests: the learned user dictionary store (`rpy-dict` feature `store`).
//! Covers C-29, C-30, C-31, C-32, C-33, C-34, C-35, C-36, C-47 (layer compile), E-06, E-07,
//! E-08, E-09, E-10, E-12, INV-10. Portable.

use std::collections::BTreeSet;
use std::io::Cursor;
use std::path::Path;

use proptest::prelude::*;
use rpy_acceptance::*;
use rpy_dict::{CompiledLexicon, ImportReport, Recovery, UserEntry, UserStore};
use rpy_engine::{LearnRecord, LexiconSource, SourceKind, SyllablePattern};

const HEADER: &str = "# rustpinyin-userdict v1";

fn open(dir: &Path) -> UserStore {
    must(UserStore::open(dir), "UserStore::open").0
}

fn rec(text: &str, pinyin: &str) -> LearnRecord {
    LearnRecord {
        text: text.into(),
        syllables: syls(pinyin),
    }
}

fn rows(s: &UserStore) -> BTreeSet<(String, String, u32, u64)> {
    must(s.entries(), "entries")
        .into_iter()
        .map(|e: UserEntry| {
            let p: Vec<&str> = e.syllables.iter().map(|s| s.as_str()).collect();
            (e.text, p.join(" "), e.count, e.last_used)
        })
        .collect()
}

fn row(text: &str, pinyin: &str, count: u32, last_used: u64) -> (String, String, u32, u64) {
    (text.into(), pinyin.into(), count, last_used)
}

fn import_str(s: &mut UserStore, text: &str) -> Result<ImportReport, rpy_dict::DictError> {
    s.import(&mut Cursor::new(text.as_bytes().to_vec()))
}

fn export_string(s: &UserStore) -> (usize, String) {
    let mut buf = Vec::new();
    let n = must(s.export(&mut buf), "export");
    (n, String::from_utf8(buf).expect("C-34: export is UTF-8"))
}

/// Overwrites every regular file directly inside `dir` with garbage.
fn corrupt_store_files(dir: &Path) -> Vec<u8> {
    let garbage: Vec<u8> = (0..8192u32).map(|i| (i * 31 % 251) as u8).collect();
    let mut n = 0;
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        if e.path().is_file() {
            std::fs::write(e.path(), &garbage).unwrap();
            n += 1;
        }
    }
    assert!(n > 0, "the store keeps at least one file directly under dir");
    garbage
}

// ----------------------------------------------------------------------------- C-29

#[test]
fn c29_store_keeps_its_files_under_dir() {
    let dir = tempfile::tempdir().unwrap();
    {
        let (mut s, report) = must(UserStore::open(dir.path()), "open");
        assert_eq!(report.recovered, None, "C-32: a fresh store needs no recovery");
        must(s.learn(&rec("你好", "ni hao"), 100), "learn");
    }
    assert!(
        !files_under(dir.path()).is_empty(),
        "C-29: the store's files are under dir"
    );
    let s = open(dir.path());
    assert_eq!(
        rows(&s),
        BTreeSet::from([row("你好", "ni hao", 1, 100)]),
        "C-29: data persists across open"
    );
}

// ----------------------------------------------------------------------------- C-30 / E-12

#[test]
fn c30_learn_inserts_then_increments() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = open(dir.path());
    must(s.learn(&rec("你好", "ni hao"), 100), "learn");
    assert_eq!(
        rows(&s),
        BTreeSet::from([row("你好", "ni hao", 1, 100)]),
        "C-30: insert with count=1, last_used=now"
    );
    must(s.learn(&rec("你好", "ni hao"), 200), "learn");
    assert_eq!(
        rows(&s),
        BTreeSet::from([row("你好", "ni hao", 2, 200)]),
        "C-30: increment, last_used=max"
    );
    must(s.learn(&rec("你好", "ni hao"), 150), "learn");
    assert_eq!(
        rows(&s),
        BTreeSet::from([row("你好", "ni hao", 3, 200)]),
        "C-30: last_used = max(old, now)"
    );
    must(s.learn(&rec("你好", "ni hao"), 300), "learn");
    must(s.learn(&rec("你号", "ni hao"), 300), "learn");
    must(s.learn(&rec("你好", "ni hai"), 300), "learn");
    assert_eq!(rows(&s).len(), 3, "C-30: the key is (text, syllables)");
}

#[test]
fn c30_count_saturates() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = open(dir.path());
    must(
        import_str(&mut s, &format!("{HEADER}\n你好\tni hao\t{}\t5\n", u32::MAX)),
        "import",
    );
    must(s.learn(&rec("你好", "ni hao"), 6), "learn");
    assert_eq!(
        rows(&s),
        BTreeSet::from([row("你好", "ni hao", u32::MAX, 6)]),
        "C-30: count saturates"
    );
}

#[test]
fn e12_learn_and_forget_reject_invalid_records() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = open(dir.path());
    expect_err(s.learn(&rec("", "ni"), 1), "E-12", "E-12: empty text");
    let long = "好".repeat(33);
    expect_err(
        s.learn(&rec(&long, &"hao ".repeat(33)), 1),
        "E-12",
        "E-12: text over 32 chars",
    );
    expect_err(s.forget(&rec("", "ni")), "E-12", "E-12: forget with an invalid record");
    assert!(rows(&s).is_empty(), "E-12: rejected records change nothing");
    let ok = "好".repeat(32);
    must(s.learn(&rec(&ok, &"hao ".repeat(32)), 1), "C-15: 32 chars is valid");
}

#[test]
fn c30_evicts_above_200000_entries() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = open(dir.path());
    let mut text = String::with_capacity(200_000 * 24);
    text.push_str(HEADER);
    text.push('\n');
    text.push_str("victim\ta\t1\t5\n");
    for i in 1..200_000u32 {
        text.push_str(&format!("w{i}\ta\t2\t{}\n", 1_000_000 + i));
    }
    let r = must(import_str(&mut s, &text), "import 200,000 entries");
    assert_eq!(r.added, 200_000);
    must(
        s.learn(&rec("新词", "xin ci"), 2_000_000_000),
        "learn the 200,001st entry",
    );
    let all = must(s.entries(), "entries");
    assert_eq!(all.len(), 200_000, "C-30: above 200,000 entries the store evicts");
    assert!(
        !all.iter().any(|e| e.text == "victim"),
        "C-30: evicts the lowest (count, last_used) first"
    );
    assert!(all.iter().any(|e| e.text == "新词"), "C-30: the new entry is kept");
}

// ----------------------------------------------------------------------------- C-31

#[test]
fn c31_forget_removes_and_reports_existence() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = open(dir.path());
    must(s.learn(&rec("你好", "ni hao"), 1), "learn");
    must(s.learn(&rec("北京", "bei jing"), 1), "learn");
    assert!(
        must(s.forget(&rec("你好", "ni hao")), "forget"),
        "C-31: returns true when the entry existed"
    );
    assert!(
        !must(s.forget(&rec("你好", "ni hao")), "forget"),
        "C-31: returns false when it did not"
    );
    assert!(
        !must(s.forget(&rec("北京", "bei jin")), "forget"),
        "C-31: matches (text, syllables)"
    );
    assert_eq!(rows(&s), BTreeSet::from([row("北京", "bei jing", 1, 1)]));
}

// ----------------------------------------------------------------------------- C-32 / E-07 / E-08

#[test]
fn e07_corrupt_store_without_backup_recovers_empty() {
    let dir = tempfile::tempdir().unwrap();
    {
        let mut s = open(dir.path());
        must(s.learn(&rec("你好", "ni hao"), 1), "learn");
    }
    let garbage = corrupt_store_files(dir.path());
    let (s, report) = must(UserStore::open(dir.path()), "C-32: open returns Ok after recovery");
    assert_eq!(
        report.recovered,
        Some(Recovery::Empty),
        "C-32/E-07: no backup gives Empty"
    );
    assert!(rows(&s).is_empty(), "C-32: an empty store is created");
    let kept = files_under(&dir.path().join("corrupt"));
    assert!(!kept.is_empty(), "C-32: the corrupt file is moved to dir/corrupt/");
    assert!(
        kept.iter()
            .any(|p| std::fs::read(p).map(|b| b == garbage).unwrap_or(false)),
        "C-32: the corrupt file is kept as it was (never deleted)"
    );
}

#[test]
fn e07_corrupt_store_with_backup_restores_newest() {
    let dir = tempfile::tempdir().unwrap();
    {
        let mut s = open(dir.path());
        must(s.learn(&rec("你好", "ni hao"), 10), "learn");
        must(s.backup_now(1_000), "backup_now");
        must(s.learn(&rec("北京", "bei jing"), 20), "learn");
        must(s.backup_now(2_000), "backup_now");
        must(s.learn(&rec("上海", "shang hai"), 30), "learn");
    }
    corrupt_store_files(dir.path());
    let (s, report) = must(UserStore::open(dir.path()), "open");
    assert_eq!(
        report.recovered,
        Some(Recovery::FromBackup { backup_time: 2_000 }),
        "C-32: newest backup restored"
    );
    assert_eq!(
        rows(&s),
        BTreeSet::from([row("你好", "ni hao", 1, 10), row("北京", "bei jing", 1, 20)]),
        "C-32: contents of the newest backup"
    );
    assert!(
        !files_under(&dir.path().join("corrupt")).is_empty(),
        "C-32: corrupt file kept"
    );
}

#[test]
fn e08_newer_schema_is_rejected_and_left_untouched() {
    let dir = tempfile::tempdir().unwrap();
    {
        let mut s = open(dir.path());
        must(s.learn(&rec("你好", "ni hao"), 1), "learn");
    }
    let db = dir.path().join("userdict.sqlite3");
    assert!(db.exists(), "B.4: the user dictionary is data\\userdict.sqlite3");
    {
        let c = rusqlite::Connection::open(&db).expect("open sqlite");
        c.pragma_update(None, "journal_mode", "DELETE")
            .expect("leave WAL so the file is self-contained");
        c.pragma_update(None, "user_version", 99).expect("set user_version");
    }
    let before: Vec<(std::path::PathBuf, Vec<u8>)> = files_under(dir.path())
        .into_iter()
        .map(|p| {
            let b = std::fs::read(&p).unwrap();
            (p, b)
        })
        .collect();
    expect_err(
        UserStore::open(dir.path()),
        "E-08",
        "E-08: schema newer than this build",
    );
    let after: Vec<(std::path::PathBuf, Vec<u8>)> = files_under(dir.path())
        .into_iter()
        .map(|p| {
            let b = std::fs::read(&p).unwrap();
            (p, b)
        })
        .collect();
    assert_eq!(before, after, "C-32/E-08: the store is left untouched");
}

// ----------------------------------------------------------------------------- C-33 / E-06

#[test]
fn c33_backups_keep_three_newest_and_restore_newest() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = open(dir.path());
    let mut at_three = 0;
    for (i, t) in [100u64, 200, 300, 400, 500].iter().enumerate() {
        must(s.learn(&rec(&format!("词{i}"), "ci"), *t), "learn");
        must(s.backup_now(*t), "backup_now");
        if i == 2 {
            at_three = count_entries(&dir.path().join("backup"));
        }
    }
    assert!(at_three > 0, "C-33: backups are written to dir/backup/");
    assert_eq!(
        count_entries(&dir.path().join("backup")),
        at_three,
        "C-33: only the 3 newest backups are kept"
    );
    must(s.learn(&rec("之后", "zhi hou"), 600), "learn after the last backup");
    let t = must(s.restore_latest_backup(700), "restore_latest_backup");
    assert_eq!(t, 500, "C-33: restores the newest backup and returns its time");
    let r = rows(&s);
    assert_eq!(r.len(), 5, "C-33: contents of the newest backup");
    assert!(!r.iter().any(|x| x.0 == "之后"));
    assert!(
        !files_under(&dir.path().join("replaced")).is_empty(),
        "C-33: the current store moved to dir/replaced/"
    );
}

#[test]
fn e06_restore_without_backup() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = open(dir.path());
    must(s.learn(&rec("你好", "ni hao"), 1), "learn");
    expect_err(s.restore_latest_backup(2), "E-06", "E-06: no backup to restore");
    assert_eq!(rows(&s).len(), 1, "E-06: nothing changes");
}

// ----------------------------------------------------------------------------- C-34

#[test]
fn c34_export_format() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = open(dir.path());
    must(s.learn(&rec("北京", "bei jing"), 20), "learn");
    must(s.learn(&rec("你好", "ni hao"), 10), "learn");
    must(s.learn(&rec("你好", "ni hao"), 30), "learn");
    must(s.learn(&rec("你号", "ni hao"), 5), "learn");
    must(s.learn(&rec("你好", "ni hai"), 7), "learn");
    let (n, text) = export_string(&s);
    assert_eq!(n, 4, "C-34: returns the number of entries written");
    let mut lines = vec![
        ("你好", "ni hai", 1, 7),
        ("你好", "ni hao", 2, 30),
        ("你号", "ni hao", 1, 5),
        ("北京", "bei jing", 1, 20),
    ];
    lines.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));
    let mut want = format!("{HEADER}\n");
    for (t, p, c, l) in lines {
        want.push_str(&format!("{t}\t{p}\t{c}\t{l}\n"));
    }
    assert_eq!(
        text.replace("\r\n", "\n").trim_end(),
        want.trim_end(),
        "C-34: exact export format, sorted by (text, syllables)"
    );
}

#[test]
fn c34_export_empty_store() {
    let dir = tempfile::tempdir().unwrap();
    let s = open(dir.path());
    let (n, text) = export_string(&s);
    assert_eq!(n, 0);
    assert_eq!(text.trim_end(), HEADER, "C-34: header only");
}

// ----------------------------------------------------------------------------- C-35 / E-09 / E-10

#[test]
fn c35_import_valid_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = open(dir.path());
    let mut f = std::io::BufReader::new(std::fs::File::open(fixture("import_valid.txt")).unwrap());
    let r = must(s.import(&mut f), "import");
    assert_eq!(
        (r.added, r.merged, r.skipped.len()),
        (2, 0, 0),
        "C-35: two entries added"
    );
    assert_eq!(
        rows(&s),
        BTreeSet::from([
            row("你好", "ni hao", 3, 1_700_000_000),
            row("北京", "bei jing", 1, 1_700_000_100)
        ])
    );
}

#[test]
fn c35_import_merges_existing_entries() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = open(dir.path());
    must(s.learn(&rec("你好", "ni hao"), 1_800_000_000), "learn");
    must(s.learn(&rec("北京", "bei jing"), 1), "learn");
    let r = must(
        import_str(&mut s, &std::fs::read_to_string(fixture("import_valid.txt")).unwrap()),
        "import",
    );
    assert_eq!((r.added, r.merged), (0, 2), "C-35: existing entries are merged");
    assert_eq!(
        rows(&s),
        BTreeSet::from([
            row("你好", "ni hao", 4, 1_800_000_000),
            row("北京", "bei jing", 2, 1_700_000_100)
        ]),
        "C-35: count = existing + imported, last_used = the later"
    );
    must(
        import_str(&mut s, &format!("{HEADER}\n你好\tni hao\t{}\t1\n", u32::MAX)),
        "import",
    );
    assert!(
        rows(&s).contains(&row("你好", "ni hao", u32::MAX, 1_800_000_000)),
        "C-35: count saturates"
    );
}

#[test]
fn e10_invalid_lines_are_skipped_and_reported() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = open(dir.path());
    let r = must(
        import_str(&mut s, &std::fs::read_to_string(fixture("import_mixed.txt")).unwrap()),
        "import",
    );
    assert_eq!(r.added, 2, "C-35: valid lines are imported");
    let lines: Vec<usize> = r.skipped.iter().map(|l| l.line).collect();
    assert_eq!(
        lines,
        [3, 4, 5],
        "C-35/E-10: invalid lines are reported by (1-based) line number"
    );
    for l in &r.skipped {
        assert_eq!(l.error.id(), "E-10", "E-10: line {}", l.line);
    }
    assert_eq!(
        rows(&s),
        BTreeSet::from([
            row("你好", "ni hao", 3, 1_700_000_000),
            row("号", "hao", 2, 1_700_000_200)
        ])
    );
}

#[test]
fn e10_each_invalid_line_rule() {
    let long = "好".repeat(33);
    let many = "hao ".repeat(33);
    let bad_lines = [
        "\tni\t1\t1".to_string(),                 // empty text
        format!("{long}\thao\t1\t1"),             // text longer than 32 chars
        "好\u{7}字\tni hao\t1\t1".to_string(),    // control char in text
        "好\txyz\t1\t1".to_string(),              // invalid syllable
        "好\t\t1\t1".to_string(),                 // 0 syllables
        format!("好\t{}\t1\t1", many.trim_end()), // more than 32 syllables
        "好\thao\t-1\t1".to_string(),             // count does not parse
        "好\thao\tabc\t1".to_string(),            // count does not parse
        "好\thao\t1\tlater".to_string(),          // time does not parse
        "好\thao\t1".to_string(),                 // time missing
    ];
    for (i, l) in bad_lines.iter().enumerate() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = open(dir.path());
        let r = must(import_str(&mut s, &format!("{HEADER}\n{l}\n号\thao\t1\t1\n")), "import");
        assert_eq!(r.skipped.len(), 1, "E-10: case {i} {l:?} is skipped");
        assert_eq!(r.skipped[0].line, 2, "E-10: case {i} reported at line 2");
        assert_eq!(r.skipped[0].error.id(), "E-10");
        assert_eq!(r.added, 1, "E-10: the other lines still import (case {i})");
    }
}

#[test]
fn e09_whole_file_rejected_and_nothing_changes() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = open(dir.path());
    must(s.learn(&rec("北京", "bei jing"), 1), "learn");
    let before = rows(&s);

    let no_header = std::fs::read_to_string(fixture("import_no_header.txt")).unwrap();
    expect_err(import_str(&mut s, &no_header), "E-09", "E-09: missing header");

    let mut bad_utf8 = format!("{HEADER}\n").into_bytes();
    bad_utf8.extend_from_slice(b"\xff\xfe\tni\t1\t1\n");
    bad_utf8.extend_from_slice("号\thao\t1\t1\n".as_bytes());
    expect_err(s.import(&mut Cursor::new(bad_utf8)), "E-09", "E-09: not UTF-8");

    let mut big = format!("{HEADER}\n号\thao\t1\t1\n");
    let line = "你好\tni hao\t1\t1\n";
    while big.len() <= 50 * 1024 * 1024 {
        big.push_str(line);
    }
    expect_err(import_str(&mut s, &big), "E-09", "E-09: more than 50 MiB");

    assert_eq!(
        rows(&s),
        before,
        "C-35: the import is one transaction; on E-09 nothing changes"
    );
}

// ----------------------------------------------------------------------------- C-36

#[test]
fn c36_clear_removes_everything_and_keeps_backups() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = open(dir.path());
    must(s.learn(&rec("你好", "ni hao"), 1), "learn");
    must(s.backup_now(10), "backup_now");
    must(s.clear(), "clear");
    assert!(rows(&s).is_empty(), "C-36: clear removes every entry");
    assert!(count_entries(&dir.path().join("backup")) > 0, "C-36: backups are kept");
    assert_eq!(must(s.restore_latest_backup(20), "restore"), 10);
    assert_eq!(
        rows(&s).len(),
        1,
        "C-36: a clear can be undone with restore_latest_backup"
    );
}

// ----------------------------------------------------------------------------- C-47 (layer)

#[test]
fn c47_compile_layer_gives_a_user_layer_lexicon() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = open(dir.path());
    must(s.learn(&rec("你好", "ni hao"), 123), "learn");
    let bytes = must(s.compile_layer(), "compile_layer");
    let l = must(CompiledLexicon::from_bytes(bytes), "C-47: the layer is a valid .rpylex");
    assert_eq!(l.meta().kind, rpy_dict::DataKind::UserLayer, "C-47: kind UserLayer");
    assert_eq!(l.kind(), SourceKind::User);
    let mut out = Vec::new();
    l.lookup(
        &[
            SyllablePattern::AnyOf(vec![syl("ni")]),
            SyllablePattern::AnyOf(vec![syl("hao")]),
        ],
        &mut out,
    );
    let e = out
        .iter()
        .find(|e| e.text == "你好")
        .expect("C-47: learned entry is in the layer");
    assert_eq!(
        e.last_used,
        Some(123),
        "C-47: the layer carries last_used for ranking (C-11)"
    );
}

// ----------------------------------------------------------------------------- INV-10

proptest! {
    #![proptest_config(ProptestConfig { cases: 24, failure_persistence: None, .. ProptestConfig::default() })]

    /// INV-10: export, then import into an empty store, gives the same set of (text, syllables, count, last_used).
    #[test]
    fn inv10_export_import_round_trip(lines in prop::collection::btree_map(
        (prop::collection::vec(prop::char::range('\u{4e00}', '\u{4e40}'), 1..6).prop_map(|v| v.into_iter().collect::<String>()),
         prop::collection::vec(prop::sample::select(vec!["ni", "hao", "zhong", "guo", "a", "lve", "er", "shuang"]), 1..5).prop_map(|v| v.join(" "))),
        (1u32..10_000, 0u64..4_000_000_000), 0..40)) {
        let a_dir = tempfile::tempdir().unwrap();
        let mut a = open(a_dir.path());
        let mut text = format!("{HEADER}\n");
        for ((t, p), (c, l)) in &lines {
            text.push_str(&format!("{t}\t{p}\t{c}\t{l}\n"));
        }
        let r = must(import_str(&mut a, &text), "import");
        prop_assert_eq!(r.skipped.len(), 0);
        let (_, exported) = export_string(&a);
        let b_dir = tempfile::tempdir().unwrap();
        let mut b = open(b_dir.path());
        must(import_str(&mut b, &exported), "re-import");
        prop_assert_eq!(rows(&a), rows(&b), "INV-10: round trip");
        prop_assert_eq!(rows(&a).len(), lines.len());
    }

    /// INV-09: import never panics on arbitrary input.
    #[test]
    fn inv09_import_total(body in prop::collection::vec(any::<u8>(), 0..2048), with_header in any::<bool>()) {
        let dir = tempfile::tempdir().unwrap();
        let mut s = open(dir.path());
        let mut input = if with_header { format!("{HEADER}\n").into_bytes() } else { Vec::new() };
        input.extend_from_slice(&body);
        let _ = s.import(&mut Cursor::new(input));
    }

    /// INV-09: import never panics on near-valid lines.
    #[test]
    fn inv09_import_total_text(lines in prop::collection::vec("[^\n]{0,40}", 0..20)) {
        let dir = tempfile::tempdir().unwrap();
        let mut s = open(dir.path());
        let text = format!("{HEADER}\n{}\n", lines.join("\n"));
        let _ = import_str(&mut s, &text);
    }
}
