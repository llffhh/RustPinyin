//! Acceptance tests (design.md revision 5, release 0.1.2): the two converter directions.
//! Covers C-25 (`to_simplified`), C-27 (`CompiledConverter::meta`), C-95 (`is_simplified`), INV-08 (the new
//! conversions on any bytes) and C-100 (file format version 1 kept). Portable.
//!
//! Written by the Phase 1.5 Reviewer. Read-only for the Coder.

use proptest::prelude::*;
use rpy_acceptance::*;
use rpy_dict::{CompiledConverter, CompiledLexicon, DataKind, LexiconMeta, compile_converter, compile_lexicon};
use rpy_engine::{MemoryConverter, ScriptConverter, SimplifiedConverter};

fn conv_meta(id: &str) -> LexiconMeta {
    LexiconMeta {
        kind: DataKind::Converter,
        id: id.into(),
        license: "Apache-2.0".into(),
        source: "BYVoid/OpenCC@test".into(),
    }
}

fn rows(name: &str) -> Vec<(char, Vec<char>)> {
    read_opencc(&fixture(name))
        .into_iter()
        .map(|(k, v)| {
            (
                k.chars().next().unwrap(),
                v.iter().map(|s| s.chars().next().unwrap()).collect(),
            )
        })
        .collect()
}

/// `t2s` compiled from the fixture excerpts of the pinned OpenCC `TS*` files.
fn compiled_t2s() -> CompiledConverter {
    let bytes = must(
        compile_converter(
            &conv_meta("t2s"),
            &read_opencc(&fixture("opencc_TSPhrases.txt")),
            &rows("opencc_TSCharacters.txt"),
        ),
        "compile_converter t2s",
    );
    must(
        CompiledConverter::from_bytes(bytes),
        "CompiledConverter::from_bytes t2s",
    )
}

/// An `s2t` character table with the shape of the pinned data (C-95 examples), compiled directly (no C-97 step).
fn compiled_s2t_rows() -> CompiledConverter {
    let chars: Vec<(char, Vec<char>)> = vec![
        ('发', vec!['發', '髮']),
        ('说', vec!['說']),
        ('没', vec!['沒']),
        ('干', vec!['幹', '乾', '干', '榦']),
        ('后', vec!['後', '后']),
        ('里', vec!['裏', '里', '哩']),
        ('于', vec!['於', '于']),
        ('制', vec!['制', '製']),
        ('板', vec!['板', '闆']),
        ('核', vec!['核', '覈']),
        ('了', vec!['了', '瞭']),
    ];
    let phrases = vec![
        ("头发".to_string(), vec!["頭髮".to_string()]),
        ("明了".to_string(), vec!["明瞭".to_string()]),
    ];
    let bytes = must(
        compile_converter(&conv_meta("s2t"), &phrases, &chars),
        "compile_converter s2t",
    );
    must(
        CompiledConverter::from_bytes(bytes),
        "CompiledConverter::from_bytes s2t",
    )
}

// ----------------------------------------------------------------------------- C-25

#[test]
fn c25_memory_converter_to_simplified_follows_the_algorithm() {
    let m = MemoryConverter::new(
        vec![
            ("乾坤".into(), "乾坤".into()),
            ("頭髮".into(), "头发".into()),
            ("乾坤大".into(), "乾坤大!".into()),
        ],
        vec![('乾', '干'), ('發', '发'), ('髮', '发'), ('頭', '头')],
    );
    assert_eq!(
        m.to_simplified("頭髮乾坤發x"),
        "头发乾坤发x",
        "C-25: longest phrase, then chars, else kept"
    );
    assert_eq!(m.to_simplified("乾坤大"), "乾坤大!", "C-25: the longest key wins");
    assert_eq!(
        m.to_simplified("乾淨"),
        "干淨",
        "C-25: char table when no phrase matches"
    );
    assert_eq!(m.to_simplified(""), "");
}

#[test]
fn c25_compiled_t2s_uses_first_value() {
    let c = compiled_t2s();
    assert_eq!(c.to_simplified("發展"), "发展", "C-25: char table, first value");
    assert_eq!(c.to_simplified("後"), "后");
    assert_eq!(c.to_simplified("於"), "于", "C-25: first value of 於 → 于 於");
    assert_eq!(c.to_simplified("夥"), "伙", "C-25: first value of 夥 → 伙 夥");
    assert_eq!(c.to_simplified("瞭"), "瞭", "C-25: first value of 瞭 → 瞭 了");
    assert_eq!(
        c.to_simplified("乾坤"),
        "乾坤",
        "C-25: phrase table first (乾坤 → 乾坤)"
    );
    assert_eq!(c.to_simplified("乾乾淨淨"), "干干净净", "C-25: the phrase value");
    assert_eq!(c.to_simplified("不瞭解"), "不了解");
    assert_eq!(c.to_simplified("乾"), "干");
    assert_eq!(
        c.to_simplified("學習x"),
        "学习x",
        "C-25: chars in neither table are kept"
    );
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 256, failure_persistence: None, .. ProptestConfig::default() })]

    /// C-25: MemoryConverter and CompiledConverter agree on to_simplified; unmapped chars are preserved.
    #[test]
    fn c25_to_simplified_memory_and_compiled_agree(s in "[乾坤發髮頭後學習於夥瞭解不一目然淨展好abc]{0,24}") {
        let compiled = compiled_t2s();
        prop_assert_eq!(compiled.to_simplified(&s), t2s_fixture_converter().to_simplified(&s));
    }

    #[test]
    fn c25_to_simplified_keeps_unmapped_chars(s in "[a-z0-9 好你展世]{0,40}") {
        prop_assert_eq!(compiled_t2s().to_simplified(&s), s.clone());
        prop_assert_eq!(t2s_fixture_converter().to_simplified(&s), s);
    }

    /// INV-08 (revision 5): the converter reader is total, and to_simplified and is_simplified never panic.
    #[test]
    fn inv08_t2s_reader_and_conversions_total(
        flips in prop::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 0..16),
        random in prop::collection::vec(any::<u8>(), 0..1024),
        use_random in any::<bool>(),
        s in ".{0,32}",
    ) {
        let b = if use_random { random } else {
            let mut b = must(
                compile_converter(&conv_meta("t2s"), &read_opencc(&fixture("opencc_TSPhrases.txt")), &rows("opencc_TSCharacters.txt")),
                "compile",
            );
            for (i, v) in flips { let n = b.len(); b[i.index(n)] = v; }
            b
        };
        match CompiledConverter::from_bytes(b) {
            Ok(c) => {
                let _ = c.to_simplified(&s);
                let _ = c.to_simplified("乾坤發展");
                let _ = c.is_simplified(&s);
            }
            Err(e) => prop_assert!(["E-04", "E-05"].contains(&e.id().as_str()), "INV-08: got {}", e.id()),
        }
    }
}

// ----------------------------------------------------------------------------- C-27 meta()

#[test]
fn c27_converter_meta_round_trips() {
    for id in ["s2t", "t2s"] {
        let m = conv_meta(id);
        let bytes = must(
            compile_converter(
                &m,
                &read_opencc(&fixture("opencc_TSPhrases.txt")),
                &rows("opencc_TSCharacters.txt"),
            ),
            "compile_converter",
        );
        let c = must(CompiledConverter::from_bytes(bytes.clone()), "from_bytes");
        assert_eq!(
            c.meta(),
            &m,
            "C-27/C-26 (revision 5): CompiledConverter::meta returns the file's LexiconMeta"
        );
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join(format!("{id}.rpyconv"));
        std::fs::write(&p, &bytes).unwrap();
        let c = must(CompiledConverter::open(&p), "open");
        assert_eq!(c.meta().id, id, "C-27: meta().id read from disk");
        assert_eq!(c.meta().kind, DataKind::Converter);
    }
    // A 0.1.1 converter carries the id the 0.1.2 TIP expects (C-66, C-100).
    let c = must(CompiledConverter::open(&fixture("golden_v011_s2t.rpyconv")), "open");
    assert_eq!(c.meta().id, "s2t", "C-66/C-100: the 0.1.1 converter has id s2t");
}

// ----------------------------------------------------------------------------- C-95

#[test]
fn c95_compiled_is_simplified_follows_the_character_table() {
    let c = compiled_s2t_rows();
    for t in ["发", "说", "没", "发展", "了发", "x说y"] {
        assert!(
            c.is_simplified(t),
            "C-95: {t:?} holds a char with a row that is not one of the row's values"
        );
    }
    for t in [
        "干",
        "后",
        "里",
        "于",
        "制",
        "板",
        "核",
        "了",
        "干擾",
        "證明了",
        "皇后",
        "公里",
        "考核",
        "abc",
        "",
    ] {
        assert!(
            !c.is_simplified(t),
            "C-95: {t:?} holds no Simplified-only char (干, 后, 里, 于, 制, 板, 核 and 了 are their own values)"
        );
    }
    assert!(
        !c.is_simplified("头"),
        "C-95: 头 has no row in this character table (only a phrase row), so it is not Simplified-only here"
    );
}

#[test]
fn c95_memory_converter_uses_the_provided_body() {
    let m = MemoryConverter::new(vec![], vec![('发', '發'), ('干', '幹')]);
    assert!(
        m.is_simplified("发"),
        "A.2: MemoryConverter: to_traditional(text) != text"
    );
    assert!(
        m.is_simplified("干"),
        "A.2: the provided body treats any mapped char as Simplified"
    );
    assert!(!m.is_simplified("發展"));
}

// ----------------------------------------------------------------------------- C-100

#[test]
fn c100_data_files_keep_format_version_1() {
    let lex = must(
        compile_lexicon(
            &LexiconMeta {
                kind: DataKind::SystemLexicon,
                id: "system".into(),
                license: "LGPL-3.0".into(),
                source: "test".into(),
            },
            &fixture_traditional_entries(),
        ),
        "compile_lexicon",
    );
    let conv = must(
        compile_converter(
            &conv_meta("t2s"),
            &read_opencc(&fixture("opencc_TSPhrases.txt")),
            &rows("opencc_TSCharacters.txt"),
        ),
        "compile_converter",
    );
    // The 0.1.1 header: magic (6 bytes), then the format version as u16 little-endian (C-26). A 0.1.1 TIP still
    // loaded in a running app reads 0.1.2 files (C-100), so the header stays as 0.1.1 wrote it.
    assert_eq!(&lex[..6], b"RPYLEX");
    assert_eq!(&lex[6..8], &[1, 0], "C-100: .rpylex format version 1");
    assert_eq!(&conv[..6], b"RPYCNV");
    assert_eq!(&conv[6..8], &[1, 0], "C-100: .rpyconv format version 1");
}

#[test]
fn c100_files_written_by_0_1_1_still_open() {
    // Golden files compiled by rpy-dict 0.1.1 (tag v0.1.1) from lexicon_system.tsv and the opencc_ST* excerpts.
    let l = must(
        CompiledLexicon::open(&fixture("golden_v011_system.rpylex")),
        "C-100: a 0.1.1 system.rpylex opens",
    );
    assert_eq!(l.len(), fixture_system_entries().len(), "C-100: every entry");
    let c = must(
        CompiledConverter::open(&fixture("golden_v011_s2t.rpyconv")),
        "C-100: a 0.1.1 s2t.rpyconv opens",
    );
    assert_eq!(c.to_traditional("头发"), "頭髮");
}
