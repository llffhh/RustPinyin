//! Acceptance tests (design.md revision 6, release 0.1.2): the compact readers.
//! Covers C-27 (revision 6: `open` and `from_bytes` verify the body checksum before returning `Ok`) and INV-23 (the
//! compact data gives the same results as a plain scan of the entries given, and `CompiledConverter` the same output
//! as `MemoryConverter`). Portable. The release-only INV-23 run on `system.rpylex` is in `real_data.rs`.
//!
//! Written by the Phase 1.5 Reviewer. Read-only for the Coder.

use std::collections::BTreeMap;

use proptest::prelude::*;
use rpy_acceptance::*;
use rpy_dict::{CompiledConverter, CompiledLexicon, DataKind, LexiconMeta, compile_converter, compile_lexicon};
use rpy_engine::{
    Initial, LexEntry, LexiconSource, MemoryConverter, ScriptConverter, SimplifiedConverter, Syllable, SyllablePattern,
};

const LEX_MARKER: &str = "校验标记词";
const CONV_MARKER: &str = "校驗標記短語";

fn lex_meta(kind: DataKind) -> LexiconMeta {
    LexiconMeta {
        kind,
        id: "test-lexicon".into(),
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

/// Finds `needle` in `bytes` as UTF-8, UTF-16LE or UTF-32LE (the body encoding is the Coder's choice).
fn find_text(bytes: &[u8], needle: &str) -> Option<(usize, usize)> {
    let utf8 = needle.as_bytes().to_vec();
    let utf16: Vec<u8> = needle.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    let utf32: Vec<u8> = needle.chars().flat_map(|c| (c as u32).to_le_bytes()).collect();
    for enc in [utf8, utf16, utf32] {
        if let Some(at) = bytes.windows(enc.len()).position(|w| w == enc.as_slice()) {
            return Some((at, enc.len()));
        }
    }
    None
}

// ----------------------------------------------------------------------------- C-27 (revision 6)

fn lexicon_with_marker() -> Vec<u8> {
    let mut v = fixture_system_entries();
    v.push(entry(LEX_MARKER, "xiao yan biao ji ci", 42));
    must(
        compile_lexicon(&lex_meta(DataKind::SystemLexicon), &v),
        "compile_lexicon",
    )
}

fn converter_with_marker() -> Vec<u8> {
    let mut phrases = read_opencc(&fixture("opencc_STPhrases.txt"));
    phrases.push(("校验标记短语".into(), vec![CONV_MARKER.into()]));
    let chars: Vec<(char, Vec<char>)> = read_opencc(&fixture("opencc_STCharacters.txt"))
        .into_iter()
        .map(|(k, v)| {
            (
                k.chars().next().unwrap(),
                v.iter().map(|s| s.chars().next().unwrap()).collect(),
            )
        })
        .collect();
    must(
        compile_converter(&conv_meta("s2t"), &phrases, &chars),
        "compile_converter",
    )
}

/// Changes one byte inside the stored marker text, keeping the length, so only the body checksum can tell.
fn corrupt(mut b: Vec<u8>, marker: &str) -> Vec<u8> {
    let (at, len) = find_text(&b, marker).expect("helper: the marker text is stored in the body");
    b[at + len - 1] ^= 0x01;
    b
}

#[test]
fn c27_lexicon_from_bytes_and_open_verify_the_body_checksum() {
    let good = lexicon_with_marker();
    must(
        CompiledLexicon::from_bytes(good.clone()),
        "C-27: an unchanged file opens",
    );
    let bad = corrupt(good, LEX_MARKER);
    expect_err(
        CompiledLexicon::from_bytes(bad.clone()),
        "E-05",
        "C-27 (revision 6): from_bytes verifies the body checksum before returning Ok",
    );
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("system.rpylex");
    std::fs::write(&p, &bad).unwrap();
    expect_err(
        CompiledLexicon::open(&p),
        "E-05",
        "C-27 (revision 6): open verifies the body checksum before returning Ok",
    );
}

#[test]
fn c27_user_layer_from_bytes_verifies_the_body_checksum() {
    let v = vec![
        user_entry(LEX_MARKER, "xiao yan biao ji ci", 1_700_000_000),
        user_entry("北京", "bei jing", 1_700_000_100),
    ];
    let good = must(
        compile_lexicon(&lex_meta(DataKind::UserLayer), &v),
        "compile_lexicon (user layer)",
    );
    expect_err(
        CompiledLexicon::from_bytes(corrupt(good, LEX_MARKER)),
        "E-05",
        "C-27 (revision 6): a changed user-layer body fails from_bytes with E-05",
    );
}

#[test]
fn c27_converter_from_bytes_and_open_verify_the_body_checksum() {
    let good = converter_with_marker();
    let c = must(
        CompiledConverter::from_bytes(good.clone()),
        "C-27: an unchanged file opens",
    );
    assert_eq!(
        c.to_traditional("校验标记短语"),
        CONV_MARKER,
        "helper: the marker row is used"
    );
    let bad = corrupt(good, CONV_MARKER);
    expect_err(
        CompiledConverter::from_bytes(bad.clone()),
        "E-05",
        "C-27 (revision 6): converter from_bytes verifies the body checksum before returning Ok",
    );
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("s2t.rpyconv");
    std::fs::write(&p, &bad).unwrap();
    expect_err(
        CompiledConverter::open(&p),
        "E-05",
        "C-27 (revision 6): converter open verifies the body checksum before returning Ok",
    );
}

#[test]
fn c27_verify_checksum_on_a_loaded_lexicon_reports_ok() {
    let l = must(CompiledLexicon::from_bytes(lexicon_with_marker()), "from_bytes");
    must(
        l.verify_checksum(),
        "C-27 (revision 6): verify_checksum on a loaded lexicon reports the load-time result",
    );
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("system.rpylex");
    std::fs::write(&p, lexicon_with_marker()).unwrap();
    let l = must(CompiledLexicon::open(&p), "open");
    std::fs::remove_file(&p).unwrap();
    must(
        l.verify_checksum(),
        "C-27 (revision 6): verify_checksum does not need the file or its bytes after loading",
    );
}

// ----------------------------------------------------------------------------- INV-23 reference

fn matches(p: &SyllablePattern, s: Syllable) -> bool {
    match p {
        SyllablePattern::AnyOf(v) => v.contains(&s),
        SyllablePattern::Initial(i) => s.initial() == *i,
    }
}

/// The plain scan: every entry whose syllable count equals the pattern's length and whose syllables match it.
fn scan(entries: &[LexEntry], pattern: &[SyllablePattern]) -> Vec<LexEntry> {
    entries
        .iter()
        .filter(|e| e.syllables.len() == pattern.len() && e.syllables.iter().zip(pattern).all(|(s, p)| matches(p, *s)))
        .cloned()
        .collect()
}

/// A.2 `has_prefix`, by a plain scan.
fn scan_prefix(entries: &[LexEntry], pattern: &[SyllablePattern]) -> bool {
    entries
        .iter()
        .any(|e| e.syllables.len() >= pattern.len() && e.syllables.iter().zip(pattern).all(|(s, p)| matches(p, *s)))
}

type Key = (String, Vec<Syllable>, u32, Option<u64>);

fn key(e: &LexEntry) -> Key {
    (e.text.clone(), e.syllables.clone(), e.weight, e.last_used)
}

fn multiset(v: &[LexEntry]) -> BTreeMap<Key, usize> {
    let mut m = BTreeMap::new();
    for e in v {
        *m.entry(key(e)).or_insert(0) += 1;
    }
    m
}

fn lookup(l: &dyn LexiconSource, pattern: &[SyllablePattern]) -> Vec<LexEntry> {
    let mut out = Vec::new();
    l.lookup(pattern, &mut out);
    out
}

/// Checks INV-23 for one pattern: exact multiset (or a 10,000-entry sub-multiset), the same order on every call,
/// and `has_prefix` as A.2 defines it.
fn check(l: &CompiledLexicon, entries: &[LexEntry], pattern: &[SyllablePattern], what: &str) -> Result<(), String> {
    let want = scan(entries, pattern);
    let got = lookup(l, pattern);
    let again = lookup(l, pattern);
    if got.iter().map(key).collect::<Vec<_>>() != again.iter().map(key).collect::<Vec<_>>() {
        return Err(format!("INV-23 {what}: the order differs between two calls"));
    }
    let (gm, wm) = (multiset(&got), multiset(&want));
    if want.len() <= 10_000 {
        if gm != wm {
            let missing: Vec<_> = wm.iter().filter(|(k, n)| gm.get(*k) != Some(n)).take(5).collect();
            let extra: Vec<_> = gm.iter().filter(|(k, n)| wm.get(*k) != Some(n)).take(5).collect();
            return Err(format!(
                "INV-23 {what}: lookup gave {} entries, the plain scan {}; differing (want) {missing:?}, (got) {extra:?}",
                got.len(),
                want.len()
            ));
        }
    } else {
        if got.len() != 10_000 {
            return Err(format!(
                "INV-23/C-23 {what}: {} entries match, lookup returned {} instead of 10,000",
                want.len(),
                got.len()
            ));
        }
        if let Some((k, n)) = gm.iter().find(|(k, n)| wm.get(*k).is_none_or(|w| w < n)) {
            return Err(format!(
                "INV-23 {what}: lookup returned {k:?} {n} times, more than given"
            ));
        }
    }
    let hp = l.has_prefix(pattern);
    if hp != scan_prefix(entries, pattern) {
        return Err(format!(
            "INV-23/A.2 {what}: has_prefix is {hp}, the plain scan says otherwise"
        ));
    }
    Ok(())
}

fn compiled(kind: DataKind, entries: &[LexEntry]) -> CompiledLexicon {
    let b = must(
        compile_lexicon(&lex_meta(kind), entries),
        "INV-23: compile_lexicon accepts the entries",
    );
    let l = must(CompiledLexicon::from_bytes(b), "from_bytes");
    assert_eq!(l.len(), entries.len(), "INV-23: len() is the number of entries given");
    l
}

fn of_initial(i: Initial) -> Vec<Syllable> {
    Syllable::all().iter().copied().filter(|s| s.initial() == i).collect()
}

/// A text of `n` chars, unique for each `seed`.
fn text_for(seed: usize, n: usize) -> String {
    (0..n)
        .map(|k| char::from_u32(0x4E00 + ((seed * 7 + k * 3) % 20_000) as u32).unwrap())
        .collect()
}

// ----------------------------------------------------------------------------- INV-23 deterministic cases

#[test]
fn inv23_duplicates_and_unsorted_entries_are_returned_as_given() {
    let mut v = vec![
        user_entry("北京", "bei jing", 1_700_000_100),
        user_entry("你好", "ni hao", 1_700_000_000),
        user_entry("你好", "ni hao", 1_700_000_000),
        user_entry("你好", "ni hao", 1_700_000_000),
        user_entry("背景", "bei jing", 1_700_000_200),
        user_entry("你", "ni", 1_700_000_300),
    ];
    v.reverse();
    let l = compiled(DataKind::UserLayer, &v);
    for p in ["ni hao", "bei jing", "ni", "hao"] {
        let pat: Vec<SyllablePattern> = syls(p).into_iter().map(|s| SyllablePattern::AnyOf(vec![s])).collect();
        check(&l, &v, &pat, p).unwrap();
    }
    let nh = lookup(
        &l,
        &[
            SyllablePattern::AnyOf(vec![syl("ni")]),
            SyllablePattern::AnyOf(vec![syl("hao")]),
        ],
    );
    assert_eq!(
        nh.len(),
        3,
        "INV-23: an entry given three times is returned three times"
    );
    check(
        &l,
        &v,
        &[
            SyllablePattern::Initial(Initial::B),
            SyllablePattern::Initial(Initial::J),
        ],
        "b j",
    )
    .unwrap();
}

#[test]
fn inv23_long_abbreviation_with_more_than_1024_partial_matches() {
    // Every b-, p- and m- syllable combination, followed by da (matches) or ta (does not): over 5,000 distinct
    // three-syllable prefixes, well above 1,024 partial matches per step.
    let (b, p, m) = (of_initial(Initial::B), of_initial(Initial::P), of_initial(Initial::M));
    let mut v = Vec::new();
    for (i, &s1) in b.iter().enumerate() {
        for (j, &s2) in p.iter().enumerate() {
            for (k, &s3) in m.iter().enumerate() {
                for (t, last) in ["da", "ta"].into_iter().enumerate() {
                    let seed = ((i * 64 + j) * 64 + k) * 2 + t;
                    v.push(LexEntry {
                        text: text_for(seed, 4),
                        syllables: vec![s1, s2, s3, syl(last)],
                        weight: (seed % 1000) as u32,
                        last_used: None,
                    });
                }
            }
        }
    }
    let n = b.len() * p.len() * m.len();
    assert!(n > 1024, "helper: {n} prefixes");
    // Unsorted, as the user layer arrives.
    let mut shuffled = Vec::with_capacity(v.len());
    let (mut lo, mut hi) = (0usize, v.len());
    while lo < hi {
        hi -= 1;
        shuffled.push(v[hi].clone());
        if lo < hi {
            shuffled.push(v[lo].clone());
            lo += 1;
        }
    }
    let l = compiled(DataKind::SystemLexicon, &shuffled);
    use SyllablePattern::{AnyOf, Initial as I};
    let cases: Vec<(&str, Vec<SyllablePattern>)> = vec![
        (
            "b p m d",
            vec![I(Initial::B), I(Initial::P), I(Initial::M), I(Initial::D)],
        ),
        (
            "b p m t",
            vec![I(Initial::B), I(Initial::P), I(Initial::M), I(Initial::T)],
        ),
        ("b p m", vec![I(Initial::B), I(Initial::P), I(Initial::M)]),
        (
            "b p m da",
            vec![I(Initial::B), I(Initial::P), I(Initial::M), AnyOf(vec![syl("da")])],
        ),
        (
            "b p m da|ta",
            vec![
                I(Initial::B),
                I(Initial::P),
                I(Initial::M),
                AnyOf(vec![syl("da"), syl("ta")]),
            ],
        ),
        (
            "ba p m d",
            vec![AnyOf(vec![syl("ba")]), I(Initial::P), I(Initial::M), I(Initial::D)],
        ),
        (
            "b p m d d",
            vec![
                I(Initial::B),
                I(Initial::P),
                I(Initial::M),
                I(Initial::D),
                I(Initial::D),
            ],
        ),
    ];
    for (what, pat) in cases {
        check(&l, &shuffled, &pat, what).unwrap();
    }
    let got = lookup(&l, &[I(Initial::B), I(Initial::P), I(Initial::M), I(Initial::D)]);
    assert_eq!(
        got.len(),
        n,
        "INV-23: every one of the {n} matching entries is returned"
    );
}

#[test]
fn inv23_more_than_10000_matches_return_exactly_10000() {
    let v: Vec<LexEntry> = (0..10_500)
        .map(|i| LexEntry {
            text: text_for(i, 2),
            syllables: vec![syl("ni"), syl(["hao", "men", "zi"][i % 3])],
            weight: (i % 977) as u32,
            last_used: None,
        })
        .collect();
    let l = compiled(DataKind::SystemLexicon, &v);
    use SyllablePattern::{AnyOf, Initial as I};
    check(&l, &v, &[AnyOf(vec![syl("ni")]), I(Initial::Zero)], "ni (zero initial)").unwrap();
    check(&l, &v, &[AnyOf(vec![syl("ni")]), I(Initial::H)], "ni h").unwrap();
    check(
        &l,
        &v,
        &[I(Initial::N), AnyOf(vec![syl("hao"), syl("men"), syl("zi")])],
        "n hao|men|zi",
    )
    .unwrap();
    check(&l, &v, &[I(Initial::N), I(Initial::M)], "n m").unwrap();
}

// ----------------------------------------------------------------------------- INV-23 properties

const POOL: [&str; 14] = [
    "ni", "hao", "shi", "zhi", "zi", "si", "ba", "bo", "ma", "da", "ta", "an", "wo", "yi",
];
const INITIALS: [Initial; 10] = [
    Initial::N,
    Initial::H,
    Initial::Sh,
    Initial::Zh,
    Initial::Z,
    Initial::S,
    Initial::B,
    Initial::M,
    Initial::Zero,
    Initial::W,
];

fn arb_entry(user: bool) -> impl Strategy<Value = LexEntry> {
    (
        prop::collection::vec(0..POOL.len(), 1..=4),
        prop::collection::vec(0usize..12, 4),
        any::<u32>(),
        1_600_000_000u64..1_900_000_000,
    )
        .prop_map(move |(s, t, w, lu)| LexEntry {
            text: s
                .iter()
                .zip(&t)
                .map(|(_, c)| "你好是之子四吧波马大他安".chars().nth(*c).unwrap())
                .collect(),
            syllables: s.iter().map(|i| syl(POOL[*i])).collect(),
            weight: w,
            last_used: user.then_some(lu),
        })
}

fn arb_pattern() -> impl Strategy<Value = Vec<SyllablePattern>> {
    let elem = prop_oneof![
        prop::collection::btree_set(0..POOL.len(), 1..=3)
            .prop_map(|s| SyllablePattern::AnyOf(s.into_iter().map(|i| syl(POOL[i])).collect())),
        (0..INITIALS.len()).prop_map(|i| SyllablePattern::Initial(INITIALS[i])),
    ];
    prop::collection::vec(elem, 1..=5)
}

/// Entries with duplicates: a base list plus some of its own items repeated, in arbitrary order.
fn arb_entries(user: bool) -> impl Strategy<Value = Vec<LexEntry>> {
    (
        prop::collection::vec(arb_entry(user), 0..120),
        prop::collection::vec(any::<prop::sample::Index>(), 0..40),
    )
        .prop_map(|(mut v, dups)| {
            if !v.is_empty() {
                let extra: Vec<LexEntry> = dups.iter().map(|i| v[i.index(v.len())].clone()).collect();
                for (k, e) in extra.into_iter().enumerate() {
                    let at = (k * 31) % (v.len() + 1);
                    v.insert(at, e);
                }
            }
            v
        })
}

fn arb_text() -> impl Strategy<Value = String> {
    "[乾坤發髮頭後學習於夥瞭解不一目然淨展好发头后学习于伙了干净abc ]{0,24}"
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 256, failure_persistence: None, .. ProptestConfig::default() })]

    /// INV-23: for system entries in any order with duplicates, lookup equals a plain scan, has_prefix follows A.2.
    #[test]
    fn inv23_system_lookup_equals_a_plain_scan(entries in arb_entries(false), patterns in prop::collection::vec(arb_pattern(), 1..12)) {
        let Ok(b) = compile_lexicon(&lex_meta(DataKind::SystemLexicon), &entries) else { return Ok(()) };
        let l = must(CompiledLexicon::from_bytes(b), "INV-23: a compiled file opens");
        prop_assert_eq!(l.len(), entries.len(), "INV-23: len() is the number of entries given");
        for (k, p) in patterns.iter().enumerate() {
            if let Err(msg) = check(&l, &entries, p, &format!("pattern {k}: {p:?}")) {
                return Err(TestCaseError::fail(msg));
            }
        }
    }

    /// INV-23: the same for the user layer, with last_used kept unchanged.
    #[test]
    fn inv23_user_layer_lookup_equals_a_plain_scan(entries in arb_entries(true), patterns in prop::collection::vec(arb_pattern(), 1..12)) {
        let Ok(b) = compile_lexicon(&lex_meta(DataKind::UserLayer), &entries) else { return Ok(()) };
        let l = must(CompiledLexicon::from_bytes(b), "INV-23: a compiled file opens");
        prop_assert_eq!(l.len(), entries.len(), "INV-23: len() is the number of entries given");
        for (k, p) in patterns.iter().enumerate() {
            if let Err(msg) = check(&l, &entries, p, &format!("pattern {k}: {p:?}")) {
                return Err(TestCaseError::fail(msg));
            }
        }
    }

    /// INV-23: CompiledConverter gives the same output as MemoryConverter with the same rows (first values).
    #[test]
    fn inv23_compiled_converter_equals_memory_converter(
        phrases in prop::collection::btree_map("[乾坤發髮頭後學習於夥瞭解不发头后学习于]{1,4}", prop::collection::vec("[乾坤发头后学习于干净了abc]{0,4}", 1..3), 0..24),
        chars in prop::collection::btree_map(prop::sample::select(vec!['乾','發','髮','頭','後','學','習','於','夥','瞭','发','头','后','于','了','干']), prop::collection::vec(prop::sample::select(vec!['干','发','头','后','学','习','于','伙','了','乾','發','於']), 1..3), 0..16),
        id_t2s in any::<bool>(),
        texts in prop::collection::vec(arb_text(), 1..8),
    ) {
        let p: Vec<(String, Vec<String>)> = phrases.into_iter().collect();
        let c: Vec<(char, Vec<char>)> = chars.into_iter().collect();
        let Ok(b) = compile_converter(&conv_meta(if id_t2s { "t2s" } else { "s2t" }), &p, &c) else { return Ok(()) };
        let compiled = must(CompiledConverter::from_bytes(b), "INV-23: a compiled converter opens");
        let memory = MemoryConverter::new(
            p.iter().map(|(k, v)| (k.clone(), v[0].clone())).collect(),
            c.iter().map(|(k, v)| (*k, v[0])).collect(),
        );
        // The file decides the direction (A.3), so each file is compared in its own direction.
        for t in &texts {
            if id_t2s {
                prop_assert_eq!(compiled.to_simplified(t), memory.to_simplified(t), "INV-23: t2s to_simplified of {:?}", t);
            } else {
                prop_assert_eq!(compiled.to_traditional(t), memory.to_traditional(t), "INV-23: s2t to_traditional of {:?}", t);
            }
        }
    }
}
