//! Acceptance tests on the shipped data (design.md revision 5, release 0.1.2, B.7 "Release-only tests").
//! Covers the shipped-data parts of C-19, C-27, C-94, C-95, C-96, C-97, C-98, INV-21, INV-22, INV-23 (revision 6),
//! and J-10 at the engine level (the smoke test J-10 checks the installed product).
//!
//! Uses `RPY_SYSTEM_LEXICON`, `RPY_S2T_CONVERTER` and `RPY_T2S_CONVERTER` (built from the vendored sources by
//! `rpy-dictc` as in `sdlc-ci.yml`) and the pinned sources in `data/sources/`. A missing variable fails the test.
//! In debug builds the tests are ignored; run them with `cargo test -p rpy-acceptance --release`.
//!
//! Written by the Phase 1.5 Reviewer. Read-only for the Coder.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use rpy_acceptance::real::{self, taiwan};
use rpy_acceptance::*;
use rpy_dict::{CompiledConverter, CompiledLexicon, DataKind};
use rpy_engine::{
    Engine, LexEntry, LexiconSet, LexiconSource, Script, ScriptConverter, SimplifiedConverter, SyllablePattern,
};

struct Shipped {
    lex: Arc<CompiledLexicon>,
    s2t: Arc<CompiledConverter>,
    t2s: Arc<CompiledConverter>,
}

fn shipped() -> &'static Shipped {
    static S: OnceLock<Shipped> = OnceLock::new();
    S.get_or_init(|| Shipped {
        lex: Arc::new(real::open_system("B.7 real data")),
        s2t: Arc::new(real::open_s2t("B.7 real data")),
        t2s: Arc::new(real::open_t2s("B.7 real data")),
    })
}

/// Every entry of the shipped lexicon, grouped by text.
fn by_text() -> &'static BTreeMap<String, Vec<LexEntry>> {
    static M: OnceLock<BTreeMap<String, Vec<LexEntry>>> = OnceLock::new();
    M.get_or_init(|| {
        let lex = &shipped().lex;
        let all = real::all_entries(lex.as_ref());
        assert_eq!(
            all.len(),
            lex.len(),
            "helper: every entry of system.rpylex is enumerated"
        );
        let mut m: BTreeMap<String, Vec<LexEntry>> = BTreeMap::new();
        for e in all {
            m.entry(e.text.clone()).or_default().push(e);
        }
        m
    })
}

fn essay() -> &'static HashMap<String, u32> {
    static E: OnceLock<HashMap<String, u32>> = OnceLock::new();
    E.get_or_init(real::essay)
}

fn shipped_engine(script: Script, user: Vec<LexEntry>) -> Engine {
    let s = shipped();
    let system: Arc<dyn LexiconSource> = s.lex.clone();
    let conv: Arc<dyn ScriptConverter> = s.s2t.clone();
    let simp: Arc<dyn SimplifiedConverter> = s.t2s.clone();
    let user: Option<Arc<dyn LexiconSource>> = if user.is_empty() {
        None
    } else {
        Some(Arc::new(rpy_engine::MemoryLexicon::new(
            rpy_engine::SourceKind::User,
            user,
        )))
    };
    let mut e = engine(
        config(9, false, vec![]),
        LexiconSet {
            system: Some(system),
            user,
            converter: Some(conv),
            simplifier: Some(simp),
        },
    );
    e.set_script(script);
    e
}

fn has_reading(text: &str, pinyin: &str) -> bool {
    let pat: Vec<SyllablePattern> = syls(pinyin)
        .into_iter()
        .map(|s| SyllablePattern::AnyOf(vec![s]))
        .collect();
    let mut out = Vec::new();
    shipped().lex.lookup(&pat, &mut out);
    out.iter().any(|e| e.text == text && e.syllables == syls(pinyin))
}

fn index_in(v: &[String], s: &str) -> Option<usize> {
    v.iter().position(|t| t == s)
}

/// Types the syllables of `e` with `'` between them (C-04) and pages until `want` is shown.
fn shown_for_reading(eng: &mut Engine, syllables: &[rpy_engine::Syllable], want: &str) -> bool {
    let input = syllables.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("'");
    eng.reset();
    type_str(eng, &input);
    for _ in 0..2000 {
        let v = eng.view();
        if v.candidates.iter().any(|c| c.text == want) {
            return true;
        }
        if !v.has_next_page {
            return false;
        }
        eng.page(true);
    }
    false
}

// ----------------------------------------------------------------------------- C-27, C-66 ids

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "release-only, real data (design.md B.7): cargo test -p rpy-acceptance --release"
)]
fn c27_c28_shipped_files_carry_their_ids() {
    let s = shipped();
    assert_eq!(s.lex.meta().id, "system", "C-28: system.rpylex id");
    assert_eq!(s.s2t.meta().kind, DataKind::Converter);
    assert_eq!(s.s2t.meta().id, "s2t", "C-27/C-66: s2t.rpyconv has id s2t");
    assert_eq!(s.t2s.meta().kind, DataKind::Converter);
    assert_eq!(s.t2s.meta().id, "t2s", "C-27/C-66: t2s.rpyconv has id t2s");
}

// ----------------------------------------------------------------------------- C-95

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "release-only, real data (design.md B.7): cargo test -p rpy-acceptance --release"
)]
fn c95_shipped_s2t_simplified_only_chars() {
    let c = &shipped().s2t;
    for t in ["发", "说", "没"] {
        assert!(c.is_simplified(t), "C-95: with the s2t data, {t} is Simplified-only");
    }
    for t in ["干", "后", "里", "于", "制", "板", "核", "了"] {
        assert!(
            !c.is_simplified(t),
            "C-95: with the s2t data, {t} is also a valid Traditional character"
        );
    }
    assert!(
        !c.is_simplified("倒霉"),
        "C-97: 倒霉 is not a Simplified spelling under C-95"
    );
    for t in [
        "證明了",
        "傢伙",
        "干擾",
        "干預",
        "考核",
        "公里",
        "皇后",
        "於是",
        "于是",
        "看着",
        "了解",
        "瞭解",
    ] {
        assert!(!c.is_simplified(t), "C-95/C-19: {t} holds no Simplified-only char");
    }
    assert!(c.is_simplified("发展"), "C-95: an imported 发展 is Simplified");
}

// ----------------------------------------------------------------------------- C-19

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "release-only, real data (design.md B.7): cargo test -p rpy-acceptance --release"
)]
fn c19_shipped_traditional_display() {
    let mut e = shipped_engine(Script::Traditional, vec![]);
    let mut failures = Vec::new();
    for (input, want, wrong) in [
        ("zhengmingle", "證明了", "證明瞭"),
        ("jiahuo", "傢伙", "傢夥"),
        ("ganrao", "干擾", "幹擾"),
        ("ganyu", "干預", "幹預"),
        ("kaohe", "考核", "考覈"),
        ("gongli", "公里", "公裡"),
        ("huanghou", "皇后", "皇後"),
    ] {
        let t = all_texts_for(&mut e, input);
        if !t.contains(&want.to_string()) || t.contains(&wrong.to_string()) {
            failures.push(format!(
                "{input}: want {want}, never {wrong}; first: {:?}",
                &t[..t.len().min(12)]
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "C-19: shown as stored with the shipped data:\n  {}",
        failures.join("\n  ")
    );

    let mut e = shipped_engine(
        Script::Traditional,
        vec![
            user_entry("发展", "fa zhan", 30),
            user_entry("于是", "yu shi", 20),
            user_entry("看着", "kan zhe", 10),
        ],
    );
    assert_eq!(
        first_candidate(&mut e, "fazhan"),
        "發展",
        "C-19: an imported 发展 is displayed as 發展"
    );
    assert_eq!(
        first_candidate(&mut e, "yushi"),
        "于是",
        "C-19: an imported 于是 stays as it is"
    );
    assert_eq!(
        first_candidate(&mut e, "kanzhe"),
        "看着",
        "C-19: an imported 看着 stays as it is"
    );
}

// ----------------------------------------------------------------------------- C-94

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "release-only, real data (design.md B.7): cargo test -p rpy-acceptance --release"
)]
fn c94_shipped_simplified_display() {
    let mut e = shipped_engine(Script::Simplified, vec![]);
    let mut failures = Vec::new();
    for (input, want, wrong) in [
        ("kanzhe", "看着", "看著"),
        ("zhaoji", "着急", "著急"),
        ("zhuzuo", "著作", "着作"),
        ("zhuming", "著名", "着名"),
        ("fazhan", "发展", "發展"),
        ("hou", "后", "後"),
        ("qiankun", "乾坤", "干坤"),
        ("xuexi", "学习", "學習"),
    ] {
        let t = all_texts_for(&mut e, input);
        if !t.contains(&want.to_string()) || t.contains(&wrong.to_string()) {
            failures.push(format!(
                "{input}: want {want}, never {wrong}; first: {:?}",
                &t[..t.len().min(12)]
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "C-94: shipped-data examples:\n  {}",
        failures.join("\n  ")
    );
    let mut e = shipped_engine(Script::Simplified, vec![user_entry("发展", "fa zhan", 30)]);
    assert_eq!(
        first_candidate(&mut e, "fazhan"),
        "发展",
        "C-94: Simplified text stays as it is"
    );
}

// ----------------------------------------------------------------------------- C-96

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "release-only, real data (design.md B.7): cargo test -p rpy-acceptance --release"
)]
fn c96_shipped_top_1000_essay_words_are_covered() {
    let m = by_text();
    let top = real::top_multichar_essay_words(essay(), 1000);
    assert_eq!(top.len(), 1000);
    let missing: Vec<String> = top
        .iter()
        .filter(|(w, _)| !m.contains_key(&taiwan(w)))
        .map(|(w, c)| format!("{w} ({c})"))
        .collect();
    assert!(
        missing.is_empty(),
        "C-96 step 7: {} of the 1,000 multi-character essay words with the highest weights are not in the lexicon \
         (after C-97): {:?}",
        missing.len(),
        &missing[..missing.len().min(40)]
    );
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "release-only, real data (design.md B.7): cargo test -p rpy-acceptance --release"
)]
fn c96_shipped_common_words_with_multi_reading_chars_are_present() {
    let mut missing = Vec::new();
    for (t, p) in [
        ("學習", "xue xi"),
        ("國家", "guo jia"),
        ("需要", "xu yao"),
        ("遊戲", "you xi"),
        ("沒有", "mei you"),
        ("了解", "liao jie"),
        ("瞭解", "liao jie"),
        ("證明", "zheng ming"),
        ("看著", "kan zhe"),
        ("著作", "zhu zuo"),
        ("於是", "yu shi"),
        ("于是", "yu shi"),
    ] {
        if !has_reading(t, p) {
            missing.push(format!("{t} {p}"));
        }
    }
    assert!(
        missing.is_empty(),
        "C-96/R-05: common words missing from system.rpylex: {missing:?}"
    );
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "release-only, real data (design.md B.7): cargo test -p rpy-acceptance --release"
)]
fn c96_shipped_readings_bound_and_weights() {
    let m = by_text();
    let essay = essay();
    let dict = real::dict_readings();
    // Origins of each normalised text: dict texts and essay-only words.
    let mut origins: HashMap<String, usize> = HashMap::new();
    for t in dict.keys() {
        *origins.entry(taiwan(t)).or_default() += 1;
    }
    for w in essay.keys().filter(|w| !dict.contains_key(*w)) {
        *origins.entry(taiwan(w)).or_default() += 1;
    }
    let mut failures = Vec::new();
    let mut checked = 0usize;
    for (w, &weight) in essay.iter() {
        if dict.contains_key(w) || w.chars().count() < 2 || origins.get(&taiwan(w)) != Some(&1) {
            continue;
        }
        let Some(entries) = m.get(&taiwan(w)) else {
            continue; // dropped: no reading for some char (counted by rpy-dictc)
        };
        checked += 1;
        if entries.len() > 8 {
            failures.push(format!("{w}: {} entries > 8 (step 5)", entries.len()));
        }
        let max = entries.iter().map(|e| e.weight).max().unwrap_or(0);
        if max != weight && max != weight.saturating_add(1) {
            failures.push(format!("{w}: likeliest weight {max}, essay weight {weight} (step 4)"));
        }
        if weight > 0 && entries.iter().any(|e| e.weight == 0) {
            failures.push(format!(
                "{w}: a weight of 0 from essay weight {weight} (step 4: at least 1)"
            ));
        }
        if failures.len() > 40 {
            break;
        }
    }
    assert!(checked > 100_000, "C-96: essay-only words checked: {checked}");
    // Dict words keep exactly the readings the dict lists.
    for (t, readings) in &dict {
        if origins.get(&taiwan(t)) != Some(&1) {
            continue;
        }
        let got: HashSet<Vec<rpy_engine::Syllable>> = m
            .get(&taiwan(t))
            .map(|v| v.iter().map(|e| e.syllables.clone()).collect())
            .unwrap_or_default();
        let want: HashSet<Vec<rpy_engine::Syllable>> = readings.iter().cloned().collect();
        if got != want {
            failures.push(format!(
                "dict word {t}: readings {} in the lexicon, {} in the dict",
                got.len(),
                want.len()
            ));
        }
        if failures.len() > 40 {
            break;
        }
    }
    assert!(
        failures.is_empty(),
        "C-96 with the pinned data:\n  {}",
        failures.join("\n  ")
    );
}

// ----------------------------------------------------------------------------- C-97

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "release-only, real data (design.md B.7): cargo test -p rpy-acceptance --release"
)]
fn c97_shipped_traditional_spelling_ranks_first() {
    let mut e = shipped_engine(Script::Traditional, vec![]);
    for (input, first, second) in [
        ("yushi", "於是", "于是"),
        ("laoban", "老闆", "老板"),
        ("zhizuo", "製作", "制作"),
    ] {
        let t = all_texts_for(&mut e, input);
        let (a, b) = (index_in(&t, first), index_in(&t, second));
        assert!(
            a.is_some() && b.is_some(),
            "C-97/Q-14: both {first} and {second} are offered in Traditional: {:?}",
            &t[..t.len().min(12)]
        );
        assert!(
            a < b,
            "C-97 tie rule: {first} ranks ahead of {second} in Traditional: {:?}",
            &t[..t.len().min(12)]
        );
    }
    let mut e = shipped_engine(Script::Simplified, vec![]);
    for (input, shown, never) in [
        ("yushi", "于是", "於是"),
        ("laoban", "老板", "老闆"),
        ("zhizuo", "制作", "製作"),
    ] {
        let t = all_texts_for(&mut e, input);
        assert_eq!(
            t.iter().filter(|x| x.as_str() == shown).count(),
            1,
            "C-97/C-09: in Simplified both spellings show as one {shown}: {:?}",
            &t[..t.len().min(12)]
        );
        assert!(!t.contains(&never.to_string()), "C-94: no {never} in Simplified");
    }
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "release-only, real data (design.md B.7): cargo test -p rpy-acceptance --release"
)]
fn c97_shipped_lexicon_has_no_variant_chars() {
    let variants: HashSet<char> = real::TAIWAN_TABLE.iter().map(|(k, _)| *k).collect();
    let bad: Vec<&String> = by_text()
        .keys()
        .filter(|t| t.chars().any(|c| variants.contains(&c)))
        .take(40)
        .collect();
    assert!(
        bad.is_empty(),
        "C-97: lexicon texts with a char the Taiwan table normalises: {bad:?}"
    );
    assert!(has_reading("考核", "kao he"), "C-97: 考覈 and 考核 both give 考核");
}

// ----------------------------------------------------------------------------- C-98

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "release-only, real data (design.md B.7): cargo test -p rpy-acceptance --release"
)]
fn c98_shipped_file_sizes_and_load_time() {
    const MIB: u64 = 1024 * 1024;
    let lex = real::env_path("RPY_SYSTEM_LEXICON", "C-98");
    let t2s = real::env_path("RPY_T2S_CONVERTER", "C-98");
    let lex_size = std::fs::metadata(&lex).unwrap().len();
    let t2s_size = std::fs::metadata(&t2s).unwrap().len();
    assert!(lex_size <= 24 * MIB, "C-98: system.rpylex is {lex_size} bytes > 24 MiB");
    assert!(t2s_size <= MIB, "C-98: t2s.rpyconv is {t2s_size} bytes > 1 MiB");
    let mut runs: Vec<Duration> = (0..5)
        .map(|_| {
            let t = Instant::now();
            let l = must(CompiledLexicon::open(&lex), "C-98: open system.rpylex");
            let d = t.elapsed();
            assert_ne!(l.len(), 0);
            d
        })
        .collect();
    runs.sort();
    let median = runs[2];
    println!("C-98: system.rpylex {lex_size} bytes, t2s.rpyconv {t2s_size} bytes, open median {median:?} ({runs:?})");
    assert!(
        median <= Duration::from_millis(500),
        "C-98: median of 5 CompiledLexicon::open runs is {median:?} > 500 ms ({runs:?})"
    );
}

// ----------------------------------------------------------------------------- INV-21, INV-22

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "release-only, real data (design.md B.7): cargo test -p rpy-acceptance --release"
)]
fn inv21_shipped_simplified_output_holds_no_traditional_only_char() {
    // INV-21 (revision 6): the closed list of exceptions, each with the exact text it is displayed as.
    const EXCEPTIONS: [(&str, &str); 5] = [
        ("八濛山", "八濛山"),
        ("薴", "苧"),
        ("薴悴", "苧悴"),
        ("薴烯", "苧烯"),
        ("薺薴", "荠苧"),
    ];
    let rows = real::ts_char_rows();
    let t2s = &shipped().t2s;
    let mut bad = Vec::new();
    let mut wrong_exception = Vec::new();
    let mut n = 0usize;
    for entries in by_text().values() {
        for e in entries {
            n += 1;
            // Displayed in Simplified: C-94 steps 1 and 2.
            let shown = t2s.to_simplified(&real::zhe_by_reading(&e.text, &e.syllables));
            if let Some((_, want)) = EXCEPTIONS.iter().find(|(t, _)| *t == e.text) {
                if shown != *want {
                    wrong_exception.push(format!("{} → {shown} (want {want})", e.text));
                }
                continue;
            }
            if let Some(c) = shown.chars().find(|c| rows.get(c).is_some_and(|v| !v.contains(c)))
                && bad.len() < 40
            {
                bad.push(format!("{} → {shown} ({c})", e.text));
            }
        }
    }
    assert!(n == shipped().lex.len());
    assert!(
        wrong_exception.is_empty(),
        "INV-21: the five listed exceptions are displayed exactly as listed: {wrong_exception:?}"
    );
    assert!(
        bad.is_empty(),
        "INV-21: entries outside the closed list of five displayed in Simplified with a char that has a t2s row \
         and is not one of its values: {bad:?}"
    );
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "release-only, real data (design.md B.7): cargo test -p rpy-acceptance --release"
)]
fn inv22_shipped_top_1000_not_rewritten_in_traditional() {
    let s2t = &shipped().s2t;
    let m = by_text();
    let top = real::top_multichar_essay_words(essay(), 1000);
    let mut e = shipped_engine(Script::Traditional, vec![]);
    let mut bad = Vec::new();
    for (w, _) in &top {
        let t = taiwan(w);
        if s2t.is_simplified(&t) {
            bad.push(format!("{t}: is_simplified is true"));
            continue;
        }
        let Some(entries) = m.get(&t) else {
            bad.push(format!("{t}: not in the lexicon (C-96 step 7)"));
            continue;
        };
        if !shown_for_reading(&mut e, &entries[0].syllables, &t) {
            bad.push(format!("{t}: not displayed as stored in Traditional"));
        }
        if bad.len() >= 40 {
            break;
        }
    }
    assert!(
        bad.is_empty(),
        "INV-22: the 1,000 multi-character essay words with the highest weights, after C-97: {bad:?}"
    );
}

// ----------------------------------------------------------------------------- J-10 (engine level)

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "release-only, real data (design.md B.7): cargo test -p rpy-acceptance --release"
)]
fn j10_engine_xuexi_first_in_both_scripts() {
    let mut e = shipped_engine(Script::Simplified, vec![]);
    assert_eq!(
        first_candidate(&mut e, "xuexi"),
        "学习",
        "J-10: in Simplified, xuexi then Space commits 学习"
    );
    let o = press(&mut e, rpy_engine::Key::Space);
    assert_eq!(o.commit.as_deref(), Some("学习"), "J-10");
    e.set_script(Script::Traditional);
    assert_eq!(
        first_candidate(&mut e, "xuexi"),
        "學習",
        "J-10: in Traditional, xuexi then Space commits 學習"
    );
    let o = press(&mut e, rpy_engine::Key::Space);
    assert_eq!(o.commit.as_deref(), Some("學習"), "J-10");
}

// ----------------------------------------------------------------------------- INV-23 (shipped data)

fn initial_named(t: &str) -> Option<rpy_engine::Initial> {
    use rpy_engine::Initial::*;
    Some(match t {
        "b" => B,
        "p" => P,
        "m" => M,
        "f" => F,
        "d" => D,
        "t" => T,
        "n" => N,
        "l" => L,
        "g" => G,
        "k" => K,
        "h" => H,
        "j" => J,
        "q" => Q,
        "x" => X,
        "zh" => Zh,
        "ch" => Ch,
        "sh" => Sh,
        "r" => R,
        "z" => Z,
        "c" => C,
        "s" => S,
        "y" => Y,
        "w" => W,
        "0" => Zero,
        _ => return None,
    })
}

/// `"zh guo r|ren"`: an initial name gives `Initial`, a syllable gives `AnyOf([it])`, `a|b` gives `AnyOf([a, b])`.
fn pattern_of(spec: &str) -> Vec<SyllablePattern> {
    spec.split(' ')
        .map(|t| match initial_named(t) {
            Some(i) => SyllablePattern::Initial(i),
            None => SyllablePattern::AnyOf(t.split('|').map(syl).collect()),
        })
        .collect()
}

fn pattern_matches(p: &[SyllablePattern], s: &[rpy_engine::Syllable]) -> bool {
    s.iter().zip(p).all(|(s, p)| match p {
        SyllablePattern::AnyOf(v) => v.contains(s),
        SyllablePattern::Initial(i) => s.initial() == *i,
    })
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "release-only, real data (design.md B.7): cargo test -p rpy-acceptance --release"
)]
fn inv23_shipped_lookup_equals_a_plain_scan() {
    let all: Vec<&LexEntry> = by_text().values().flatten().collect();
    let lex = &shipped().lex;
    let specs = [
        "b j",
        "zh g",
        "zh h r m g h g",
        "zh h r m g h guo",
        "x x",
        "s",
        "sh",
        "zh",
        "y",
        "w",
        "0",
        "b j d x",
        "zi|zhi j",
        "ni h",
        "zh guo r",
        "d d d d",
        "lv|nv j",
        "sh sh sh",
        "y y y y",
        "j s j",
        "zh h m z",
        "b p m d",
        "x s",
        "s s",
        "y g",
        "q b",
        "shi",
        "shi j",
        "zhong guo",
        "l l l l l l l",
    ];
    let mut bad = Vec::new();
    for spec in specs {
        let p = pattern_of(spec);
        let want: Vec<&LexEntry> = all
            .iter()
            .copied()
            .filter(|e| e.syllables.len() == p.len() && pattern_matches(&p, &e.syllables))
            .collect();
        let mut got = Vec::new();
        lex.lookup(&p, &mut got);
        let mut again = Vec::new();
        lex.lookup(&p, &mut again);
        let key = |e: &LexEntry| (e.text.clone(), e.syllables.clone(), e.weight, e.last_used);
        if got.iter().map(key).collect::<Vec<_>>() != again.iter().map(key).collect::<Vec<_>>() {
            bad.push(format!("{spec}: order differs between two calls"));
        }
        let mut g: Vec<_> = got.iter().map(key).collect();
        let mut w: Vec<_> = want.iter().map(|e| key(e)).collect();
        g.sort();
        w.sort();
        if w.len() <= 10_000 {
            if g != w {
                bad.push(format!("{spec}: lookup {} entries, plain scan {}", g.len(), w.len()));
            }
        } else if g.len() != 10_000 || g.iter().any(|k| w.binary_search(k).is_err()) {
            bad.push(format!(
                "{spec}: {} match, lookup returned {} (want 10,000 of them)",
                w.len(),
                g.len()
            ));
        }
        let hp = lex.has_prefix(&p);
        let want_hp = all
            .iter()
            .any(|e| e.syllables.len() >= p.len() && pattern_matches(&p, &e.syllables));
        if hp != want_hp {
            bad.push(format!("{spec}: has_prefix {hp}, plain scan {want_hp}"));
        }
    }
    assert!(
        bad.is_empty(),
        "INV-23: on system.rpylex, lookup and has_prefix equal a plain scan of its entries: {bad:?}"
    );
}
