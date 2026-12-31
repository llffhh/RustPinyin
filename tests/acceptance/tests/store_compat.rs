//! Acceptance tests (design.md revision 5, release 0.1.2): the user store keeps source text in either script, and
//! 0.1.2 keeps the 0.1.1 versions. Covers C-29 (revision 5 wording), C-100 (protocol version, store
//! `user_version`) and the INV-18 rule that the store holds source text. Portable. Green guards: these hold before
//! the 0.1.2 work and must still hold after it.
//!
//! Written by the Phase 1.5 Reviewer. Read-only for the Coder.

use std::collections::BTreeSet;
use std::io::Cursor;
use std::path::Path;

use rpy_acceptance::*;
use rpy_dict::UserStore;
use rpy_engine::LearnRecord;

fn open(dir: &Path) -> UserStore {
    must(UserStore::open(dir), "UserStore::open").0
}

fn rec(text: &str, pinyin: &str) -> LearnRecord {
    LearnRecord {
        text: text.into(),
        syllables: syls(pinyin),
    }
}

fn texts(s: &UserStore) -> BTreeSet<(String, String)> {
    must(s.entries(), "entries")
        .into_iter()
        .map(|e| {
            let p: Vec<&str> = e.syllables.iter().map(|s| s.as_str()).collect();
            (e.text, p.join(" "))
        })
        .collect()
}

fn pair(t: &str, p: &str) -> (String, String) {
    (t.into(), p.into())
}

#[test]
fn c29_store_keeps_both_scripts_as_learned() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = open(dir.path());
    for (t, p) in [
        ("發展", "fa zhan"),
        ("发展", "fa zhan"),
        ("看着", "kan zhe"),
        ("看著", "kan zhe"),
        ("后", "hou"),
    ] {
        must(s.learn(&rec(t, p), 100), "learn");
    }
    assert_eq!(
        texts(&s),
        [
            pair("發展", "fa zhan"),
            pair("发展", "fa zhan"),
            pair("看着", "kan zhe"),
            pair("看著", "kan zhe"),
            pair("后", "hou"),
        ]
        .into_iter()
        .collect(),
        "C-29: entries hold source text exactly as learned, in either script; never converted or merged"
    );
    drop(s);
    let s = open(dir.path());
    assert_eq!(texts(&s).len(), 5, "C-29/C-100: every entry survives a reopen");
}

#[test]
fn c29_import_keeps_both_scripts() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = open(dir.path());
    let file = "# rustpinyin-userdict v1\n發展\tfa zhan\t2\t100\n发展\tfa zhan\t3\t200\n于是\tyu shi\t1\t300\n於是\tyu shi\t1\t300\n";
    let r = must(s.import(&mut Cursor::new(file.as_bytes().to_vec())), "import");
    assert_eq!(
        r.added, 4,
        "C-29/C-35: four distinct entries, none merged because of its script"
    );
    assert_eq!(r.merged, 0);
    let mut buf = Vec::new();
    assert_eq!(must(s.export(&mut buf), "export"), 4, "C-34: four entries exported");
    let out = String::from_utf8(buf).unwrap();
    for t in ["發展", "发展", "于是", "於是"] {
        assert!(out.contains(&format!("{t}\t")), "C-29: {t} exported as imported: {out}");
    }
}

#[test]
fn c100_protocol_and_store_versions_are_kept() {
    assert_eq!(rpy_core::ipc::PROTOCOL_VERSION, 1, "C-100: PROTOCOL_VERSION stays 1");
    let dir = tempfile::tempdir().unwrap();
    {
        let mut s = open(dir.path());
        must(s.learn(&rec("學習", "xue xi"), 1), "learn");
    }
    let db = dir.path().join("userdict.sqlite3");
    assert!(db.exists(), "B.4: the user dictionary is data\\userdict.sqlite3");
    let c = rusqlite::Connection::open(&db).expect("open sqlite");
    let v: i64 = c
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .expect("read user_version");
    assert_eq!(
        v, 1,
        "C-100: the store's user_version stays 1 (a 0.1.1 broker opens it after a downgrade)"
    );
}
