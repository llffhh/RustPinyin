//! Acceptance tests: `.rpylex` / `.rpyconv` data files and their safe readers.
//! Covers C-26, C-27, INV-08, E-03, E-04, E-05, and the A.2 `LexiconSource::has_prefix` rule
//! (revision 3) for `CompiledLexicon` and `MemoryLexicon`. Portable.

use proptest::prelude::*;
use rpy_acceptance::*;
use rpy_dict::{CompiledConverter, CompiledLexicon, DataKind, LexiconMeta, compile_converter, compile_lexicon};
use rpy_engine::{Initial, LexEntry, LexiconSource, MemoryLexicon, ScriptConverter, SourceKind, SyllablePattern};

const MARKER: &str = "校验标记词";

fn meta(kind: DataKind) -> LexiconMeta {
    LexiconMeta {
        kind,
        id: "test-lexicon".into(),
        license: "LGPL-3.0".into(),
        source: "rime/rime-luna-pinyin@0123abcd".into(),
    }
}

fn sample_entries() -> Vec<LexEntry> {
    let mut v = fixture_system_entries();
    v.push(entry(MARKER, "xiao yan biao ji ci", 42));
    v
}

fn user_layer_entries() -> Vec<LexEntry> {
    vec![
        user_entry("你好", "ni hao", 1_700_000_000),
        user_entry("北京", "bei jing", 1_700_000_100),
    ]
}

fn lex_bytes() -> Vec<u8> {
    must(
        compile_lexicon(&meta(DataKind::SystemLexicon), &sample_entries()),
        "compile_lexicon",
    )
}

fn conv_bytes() -> Vec<u8> {
    let phrases = read_opencc(&fixture("opencc_STPhrases.txt"));
    let chars: Vec<(char, Vec<char>)> = read_opencc(&fixture("opencc_STCharacters.txt"))
        .into_iter()
        .map(|(k, v)| {
            (
                k.chars().next().unwrap(),
                v.iter().map(|s| s.chars().next().unwrap()).collect(),
            )
        })
        .collect();
    let m = LexiconMeta {
        kind: DataKind::Converter,
        id: "s2t".into(),
        license: "Apache-2.0".into(),
        source: "BYVoid/OpenCC@0123abcd".into(),
    };
    must(compile_converter(&m, &phrases, &chars), "compile_converter")
}

fn exact(pinyin: &str) -> Vec<SyllablePattern> {
    syls(pinyin)
        .into_iter()
        .map(|s| SyllablePattern::AnyOf(vec![s]))
        .collect()
}

fn find(bytes: &[u8], needle: &[u8]) -> Option<usize> {
    bytes.windows(needle.len()).position(|w| w == needle)
}

/// Exercises every reader method; must never panic.
fn exercise(l: &CompiledLexicon) {
    let _ = l.len();
    let _ = l.meta();
    let _ = l.verify_checksum();
    let _ = l.kind();
    let mut out = Vec::new();
    for p in ["ni", "ni hao", "shi", "bei jing", "a", "xiao yan biao ji ci"] {
        l.lookup(&exact(p), &mut out);
        let _ = l.has_prefix(&exact(p));
    }
    l.lookup(
        &[
            SyllablePattern::Initial(rpy_engine::Initial::B),
            SyllablePattern::Initial(rpy_engine::Initial::J),
        ],
        &mut out,
    );
}

// ----------------------------------------------------------------------------- C-26

#[test]
fn c26_lexicon_round_trips_every_entry() {
    let src = sample_entries();
    let l = must(CompiledLexicon::from_bytes(lex_bytes()), "from_bytes");
    assert_eq!(l.len(), src.len(), "C-26: entry count");
    assert_eq!(
        l.meta(),
        &meta(DataKind::SystemLexicon),
        "C-26: LexiconMeta round-trips"
    );
    assert_eq!(l.kind(), SourceKind::System, "C-26: a SystemLexicon is a System source");
    must(l.verify_checksum(), "C-26: checksum of a fresh file verifies");
    for e in &src {
        let mut out = Vec::new();
        let pinyin: Vec<&str> = e.syllables.iter().map(|s| s.as_str()).collect();
        l.lookup(&exact(&pinyin.join(" ")), &mut out);
        assert!(
            out.contains(e),
            "C-26: {e:?} must round-trip exactly; lookup gave {out:?}"
        );
    }
}

#[test]
fn c26_user_layer_round_trips_last_used() {
    let m = meta(DataKind::UserLayer);
    let bytes = must(compile_lexicon(&m, &user_layer_entries()), "compile_lexicon(UserLayer)");
    let l = must(CompiledLexicon::from_bytes(bytes), "from_bytes");
    assert_eq!(l.kind(), SourceKind::User, "C-26: a UserLayer is a User source");
    for e in user_layer_entries() {
        let mut out = Vec::new();
        let pinyin: Vec<&str> = e.syllables.iter().map(|s| s.as_str()).collect();
        l.lookup(&exact(&pinyin.join(" ")), &mut out);
        assert!(out.contains(&e), "C-26: last_used round-trips: {out:?}");
    }
}

#[test]
fn c26_lookup_matches_by_pattern() {
    let l = must(CompiledLexicon::from_bytes(lex_bytes()), "from_bytes");
    let mut out = Vec::new();
    l.lookup(&exact("bei jing"), &mut out);
    let t: Vec<_> = out.iter().map(|e| e.text.as_str()).collect();
    assert!(t.contains(&"北京") && t.contains(&"背景"), "lookup bei jing: {t:?}");
    assert!(
        !t.contains(&"北"),
        "lookup returns entries of the pattern's length: {t:?}"
    );
}

#[test]
fn c26_files_carry_magic() {
    assert!(
        find(&lex_bytes(), b"RPYLEX").is_some(),
        "C-26: .rpylex carries the RPYLEX magic"
    );
    assert!(
        find(&conv_bytes(), b"RPYCNV").is_some(),
        "C-26: .rpyconv carries the RPYCNV magic"
    );
}

#[test]
fn c26_compile_is_deterministic() {
    assert_eq!(lex_bytes(), lex_bytes(), "C-26/C-28: same input, same bytes");
    assert_eq!(conv_bytes(), conv_bytes());
}

#[test]
fn c26_converter_round_trips() {
    let c = must(
        CompiledConverter::from_bytes(conv_bytes()),
        "CompiledConverter::from_bytes",
    );
    assert_eq!(c.to_traditional("头发"), "頭髮");
    assert_eq!(c.to_traditional("中国人"), "中國人");
    assert_eq!(c.to_traditional("国时号"), "國時號");
}

#[test]
fn c26_open_reads_from_disk() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("system.rpylex");
    std::fs::write(&p, lex_bytes()).unwrap();
    let l = must(CompiledLexicon::open(&p), "CompiledLexicon::open");
    assert_eq!(l.len(), sample_entries().len());
    let p = dir.path().join("s2t.rpyconv");
    std::fs::write(&p, conv_bytes()).unwrap();
    let c = must(CompiledConverter::open(&p), "CompiledConverter::open");
    assert_eq!(c.to_traditional("发展"), "發展");
}

// ----------------------------------------------------------------------------- A.2 has_prefix (revision 3)

fn prefix_entries() -> Vec<LexEntry> {
    vec![
        entry("你好", "ni hao", 10),
        entry("北京", "bei jing", 10),
        entry("北京大学", "bei jing da xue", 10),
        entry("是", "shi", 10),
    ]
}

fn any_of(pinyins: &[&str]) -> SyllablePattern {
    SyllablePattern::AnyOf(pinyins.iter().map(|p| syl(p)).collect())
}

/// (pattern, expected, why) per the A.2 definition: true when some entry has at least
/// `pattern.len()` syllables and its first `pattern.len()` syllables match element by element.
fn prefix_cases() -> Vec<(Vec<SyllablePattern>, bool, &'static str)> {
    vec![
        (exact("ni"), true, "first syllable of 你好"),
        (exact("ni hao"), true, "an entry of exactly pattern.len() counts"),
        (exact("ni hao ma"), false, "longer than every matching entry"),
        (exact("hao"), false, "matches a later syllable, not the first"),
        (exact("bei jing da"), true, "prefix of 北京大学"),
        (exact("bei jing da xue"), true, "the whole of 北京大学"),
        (exact("bei jing xue"), false, "element-by-element, no skipping"),
        (exact("shi"), true, "single-syllable entry"),
        (exact("shi shi"), false, "是 has only one syllable"),
        (exact("ma"), false, "no entry starts with ma"),
        (
            vec![any_of(&["nu", "ni"])],
            true,
            "AnyOf matches when the set holds the syllable",
        ),
        (vec![any_of(&["nu", "na"])], false, "AnyOf without the syllable"),
        (
            vec![
                SyllablePattern::Initial(Initial::B),
                SyllablePattern::Initial(Initial::J),
            ],
            true,
            "initials b j match 北京",
        ),
        (
            vec![
                SyllablePattern::Initial(Initial::B),
                SyllablePattern::Initial(Initial::D),
            ],
            false,
            "initials b d match nothing",
        ),
        (
            vec![
                SyllablePattern::Initial(Initial::B),
                any_of(&["jing"]),
                SyllablePattern::Initial(Initial::D),
            ],
            true,
            "mixed patterns",
        ),
        (vec![], true, "an empty pattern: every entry has at least 0 syllables"),
    ]
}

fn check_prefix(l: &dyn LexiconSource, what: &str) {
    for (pattern, want, why) in prefix_cases() {
        assert_eq!(
            l.has_prefix(&pattern),
            want,
            "A.2 has_prefix ({what}): {why}: {pattern:?}"
        );
    }
}

#[test]
fn has_prefix_compiled_lexicon() {
    let bytes = must(
        compile_lexicon(&meta(DataKind::SystemLexicon), &prefix_entries()),
        "compile_lexicon",
    );
    let l = must(CompiledLexicon::from_bytes(bytes), "from_bytes");
    check_prefix(&l, "CompiledLexicon");
}

#[test]
fn has_prefix_memory_lexicon() {
    let l = MemoryLexicon::new(SourceKind::System, prefix_entries());
    check_prefix(&l, "MemoryLexicon");
}

#[test]
fn has_prefix_empty_lexicon() {
    let l = MemoryLexicon::new(SourceKind::System, vec![]);
    assert!(
        !l.has_prefix(&[]),
        "A.2 has_prefix: no entry, so false even for an empty pattern"
    );
    assert!(!l.has_prefix(&exact("ni")));
    let bytes = must(
        compile_lexicon(&meta(DataKind::SystemLexicon), &[]),
        "compile_lexicon(empty)",
    );
    let c = must(CompiledLexicon::from_bytes(bytes), "from_bytes(empty)");
    assert!(!c.has_prefix(&[]), "A.2 has_prefix (CompiledLexicon): empty lexicon");
}

// ----------------------------------------------------------------------------- C-27 / E-03 / E-04 / E-05

#[test]
fn e03_missing_file() {
    let dir = tempfile::tempdir().unwrap();
    expect_err(
        CompiledLexicon::open(&dir.path().join("nope.rpylex")),
        "E-03",
        "E-03: missing lexicon",
    );
    expect_err(
        CompiledConverter::open(&dir.path().join("nope.rpyconv")),
        "E-03",
        "E-03: missing converter",
    );
    expect_err(
        CompiledLexicon::open(dir.path()),
        "E-03",
        "E-03: a directory is unreadable as a file",
    );
}

#[test]
fn e04_wrong_magic() {
    let mut b = lex_bytes();
    let at = find(&b, b"RPYLEX").expect("magic");
    b[at..at + 6].copy_from_slice(b"XXXXXX");
    expect_err(CompiledLexicon::from_bytes(b), "E-04", "E-04: wrong magic");
    expect_err(
        CompiledLexicon::from_bytes(conv_bytes()),
        "E-04",
        "E-04: a converter is not a lexicon",
    );
    expect_err(
        CompiledConverter::from_bytes(lex_bytes()),
        "E-04",
        "E-04: a lexicon is not a converter",
    );
    let mut b = conv_bytes();
    let at = find(&b, b"RPYCNV").expect("magic");
    b[at..at + 6].copy_from_slice(b"RPYXXX");
    expect_err(CompiledConverter::from_bytes(b), "E-04", "E-04: wrong converter magic");
}

#[test]
fn e04_wrong_magic_on_disk() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("bad.rpylex");
    std::fs::write(&p, b"not a lexicon file at all, just some text that is long enough....").unwrap();
    expect_err(CompiledLexicon::open(&p), "E-04", "E-04: wrong magic via open");
}

#[test]
fn e05_truncated_file() {
    let b = lex_bytes();
    for cut in [b.len() - 1, b.len() / 2, b.len() * 3 / 4] {
        let t = b[..cut].to_vec();
        expect_err(
            CompiledLexicon::from_bytes(t),
            "E-05",
            &format!("E-05: truncated at {cut}"),
        );
    }
    // Very short prefixes may already lose the header: a structural (E-05) or format (E-04) error.
    for cut in [0, 3, 16, 64] {
        expect_err_in(
            CompiledLexicon::from_bytes(b[..cut].to_vec()),
            &["E-04", "E-05"],
            &format!("C-27: truncated at {cut}"),
        );
    }
    let b = conv_bytes();
    expect_err(
        CompiledConverter::from_bytes(b[..b.len() - 1].to_vec()),
        "E-05",
        "E-05: truncated converter",
    );
}

#[test]
fn e05_checksum_mismatch() {
    let mut b = lex_bytes();
    let at = find(&b, MARKER.as_bytes()).expect("entry text is stored in the body as UTF-8");
    b[at + 1] ^= 0x01; // still the same length; the body checksum no longer matches
    match CompiledLexicon::from_bytes(b) {
        Err(e) => assert_eq!(e.id(), "E-05", "E-05: structural or checksum failure"),
        Ok(l) => {
            expect_err(l.verify_checksum(), "E-05", "E-05: verify_checksum after a body change");
        }
    }
}

#[test]
fn c27_reader_never_panics_on_every_single_byte_flip() {
    let b = lex_bytes();
    for i in 0..b.len() {
        let mut m = b.clone();
        m[i] ^= 0xFF;
        match CompiledLexicon::from_bytes(m) {
            Ok(l) => exercise(&l),
            Err(e) => assert!(
                ["E-04", "E-05"].contains(&e.id().as_str()),
                "C-27/INV-08: byte {i}: {}",
                e.id()
            ),
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 512, failure_persistence: None, .. ProptestConfig::default() })]

    /// INV-08: any bytes give Ok or E-04/E-05, and later lookups never panic.
    #[test]
    fn inv08_lexicon_reader_total(bytes in prop::collection::vec(any::<u8>(), 0..4096)) {
        match CompiledLexicon::from_bytes(bytes) {
            Ok(l) => exercise(&l),
            Err(e) => prop_assert!(["E-04", "E-05"].contains(&e.id().as_str()), "INV-08: got {}", e.id()),
        }
    }

    /// INV-08: mutated valid files give Ok or E-04/E-05; never panic.
    #[test]
    fn inv08_lexicon_reader_total_mutated(flips in prop::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..16), cut in any::<prop::sample::Index>(), truncate in any::<bool>()) {
        let mut b = lex_bytes();
        for (i, v) in flips { let n = b.len(); b[i.index(n)] = v; }
        if truncate { let n = b.len(); b.truncate(cut.index(n)); }
        match CompiledLexicon::from_bytes(b) {
            Ok(l) => exercise(&l),
            Err(e) => prop_assert!(["E-04", "E-05"].contains(&e.id().as_str()), "INV-08: got {}", e.id()),
        }
    }

    /// INV-08: the converter reader is total too.
    #[test]
    fn inv08_converter_reader_total(flips in prop::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 0..16), random in prop::collection::vec(any::<u8>(), 0..1024), use_random in any::<bool>(), s in ".{0,32}") {
        let b = if use_random { random } else {
            let mut b = conv_bytes();
            for (i, v) in flips { let n = b.len(); b[i.index(n)] = v; }
            b
        };
        match CompiledConverter::from_bytes(b) {
            Ok(c) => { let _ = c.to_traditional(&s); let _ = c.to_traditional("头发展中国人"); }
            Err(e) => prop_assert!(["E-04", "E-05"].contains(&e.id().as_str()), "INV-08: got {}", e.id()),
        }
    }
}
