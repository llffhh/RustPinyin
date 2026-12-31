//! Acceptance tests (design.md revision 5, release 0.1.2): source text and displayed text in the engine.
//! Covers C-09 (revision 5 note), C-10 rule 3, C-11 rule 4, C-14, C-15, C-18, C-19, C-94, INV-07, INV-18 and
//! INV-22 (property part). Portable.
//!
//! The fixture lexicon `lexicon_traditional.tsv` holds Traditional source text, as the shipped lexicon does (A.1).
//! The `t2s` converter is a `MemoryConverter` built from excerpts of the pinned OpenCC `TS*` files. Where a test
//! needs a `ScriptConverter` whose `is_simplified` follows C-95 (and not the provided body), it uses
//! [`TaiwanAware`], defined here.
//!
//! Written by the Phase 1.5 Reviewer. Read-only for the Coder.

use std::collections::HashSet;
use std::sync::Arc;

use proptest::prelude::*;
use rpy_acceptance::*;
use rpy_engine::{
    Engine, FuzzyPair, Key, LearnRecord, LexEntry, MemoryConverter, Script, ScriptConverter, SimplifiedConverter,
    SourceKind,
};

/// A `ScriptConverter` whose `to_traditional` is the C-25 conversion of its tables and whose `is_simplified` is true
/// only for the listed Simplified-only chars, the way C-95 treats a real `s2t` table (干, 后, 里, 于, 了, 着 and 伙 are
/// also valid Traditional characters, so they are not listed).
struct TaiwanAware {
    tables: MemoryConverter,
    simplified_only: Vec<char>,
}

impl ScriptConverter for TaiwanAware {
    fn to_traditional(&self, simplified: &str) -> String {
        self.tables.to_traditional(simplified)
    }
    fn is_simplified(&self, text: &str) -> bool {
        text.chars().any(|c| self.simplified_only.contains(&c))
    }
}

fn aware() -> TaiwanAware {
    TaiwanAware {
        tables: MemoryConverter::new(
            vec![
                ("头发".into(), "頭髮".into()),
                ("发展".into(), "發展".into()),
                ("明了".into(), "明瞭".into()),
                ("里发".into(), "裏髮".into()),
            ],
            vec![
                ('发', '發'),
                ('头', '頭'),
                ('干', '幹'),
                ('后', '後'),
                ('里', '裏'),
                ('于', '於'),
                ('着', '著'),
                ('伙', '夥'),
                ('预', '預'),
            ],
        ),
        simplified_only: vec!['发', '头', '预'],
    }
}

fn s2t_aware() -> Option<Arc<dyn ScriptConverter>> {
    Some(Arc::new(aware()))
}

fn t2s() -> Option<Arc<dyn SimplifiedConverter>> {
    Some(Arc::new(t2s_fixture_converter()))
}

/// Traditional-source fixture lexicon with both converters (the shipped layout of revision 5).
fn both(system: Vec<LexEntry>, user: Vec<LexEntry>) -> Engine {
    engine(plain(), set2(system, user, s2t_aware(), t2s()))
}

fn shipped_like() -> Engine {
    both(fixture_traditional_entries(), vec![])
}

fn count(v: &[String], s: &str) -> usize {
    v.iter().filter(|t| t.as_str() == s).count()
}

// ----------------------------------------------------------------------------- C-94

#[test]
fn c94_simplified_output_converts_source_text() {
    let mut e = shipped_like();
    assert_eq!(e.script(), Script::Simplified);
    for (input, want, not) in [
        ("fazhan", "发展", "發展"),
        ("hou", "后", "後"),
        ("toufa", "头发", "頭髮"),
        ("xuexi", "学习", "學習"),
        ("guojia", "国家", "國家"),
        ("meiyou", "没有", "沒有"),
        ("youxi", "游戏", "遊戲"),
    ] {
        let t = all_texts_for(&mut e, input);
        assert!(
            t.contains(&want.to_string()),
            "C-94 step 2: {input}: the Traditional source is shown as {want}; got {t:?}"
        );
        assert!(
            !t.contains(&not.to_string()),
            "C-94: {input}: Simplified mode shows no {not}; got {t:?}"
        );
    }
    assert_eq!(first_candidate(&mut e, "fazhan"), "发展", "C-94: 發展 → 发展");
}

#[test]
fn c94_zhe_by_reading() {
    let mut e = shipped_like();
    for (input, want) in [
        ("kanzhe", "看着"),
        ("zhaoji", "着急"),
        ("zhuzuo", "著作"),
        ("zhuming", "著名"),
    ] {
        assert_eq!(
            first_candidate(&mut e, input),
            want,
            "C-94 step 1: 著 read zhu stays 著, any other reading gives 着 ({input})"
        );
    }
    let t = all_texts_for(&mut e, "kanzhe");
    assert!(
        !t.contains(&"看著".to_string()),
        "C-94: 看著 kan zhe is shown as 看着 only: {t:?}"
    );
    let t = all_texts_for(&mut e, "zhuzuo");
    assert!(
        !t.contains(&"着作".to_string()),
        "C-94: 著作 zhu zuo is never 着作: {t:?}"
    );
}

#[test]
fn c94_zhe_uses_stored_syllables_not_typed_letters() {
    // Abbreviation: kzh matches 看著 (kan zhe) by initials; the stored reading zhe decides.
    let mut e = engine(
        config(5, true, vec![]),
        set2(entries(&[("看著", "kan zhe", 100)]), vec![], s2t_aware(), t2s()),
    );
    assert_eq!(
        first_candidate(&mut e, "kzh"),
        "看着",
        "C-94 step 1: stored syllables, not the typed letters"
    );
    // Fuzzy z/zh: zuzuo matches 著作 (zhu zuo); ze matches 著 (zhe).
    let mut e = engine(
        config(5, false, vec![FuzzyPair::ZZh]),
        set2(
            entries(&[("著作", "zhu zuo", 100), ("著", "zhe", 100)]),
            vec![],
            s2t_aware(),
            t2s(),
        ),
    );
    assert_eq!(
        first_candidate(&mut e, "zuzuo"),
        "著作",
        "C-94 step 1: 著作 zhu zuo typed as zuzuo"
    );
    assert_eq!(first_candidate(&mut e, "ze"), "着", "C-94 step 1: 著 zhe typed as ze");
}

#[test]
fn c94_zhe_left_alone_when_counts_differ() {
    // An import whose syllable count differs from its char count (possible only for imports).
    let mut odd = entry("著急", "zhao", 1);
    odd.last_used = Some(5);
    let mut e = both(vec![], vec![odd]);
    assert_eq!(
        first_candidate(&mut e, "zhao"),
        "著急",
        "C-94 step 1: in a word whose counts differ, 著 is left alone"
    );
}

#[test]
fn c94_consecutive_words_convert_as_one_run() {
    // Only single-char words: the sentence 乾+坤 is converted as one run, so the phrase 乾坤 → 乾坤 applies
    // (word by word it would be 干坤).
    let mut e = both(entries(&[("乾", "qian", 100), ("坤", "kun", 100)]), vec![]);
    let v = {
        e.reset();
        type_str(&mut e, "qiankun");
        e.view()
    };
    assert_eq!(
        v.candidates[0].source,
        SourceKind::Sentence,
        "fixture: a two-word sentence"
    );
    assert_eq!(
        v.candidates[0].text, "乾坤",
        "C-94 step 2: consecutive lexicon words convert as one run"
    );
    // Step 1 still applies per word inside a run.
    let mut e = both(
        entries(&[("看", "kan", 100), ("著", "zhe", 100), ("作", "zuo", 100)]),
        vec![],
    );
    assert_eq!(first_candidate(&mut e, "kanzhe"), "看着", "C-94: 看+著(zhe) in one run");
    let mut e = both(entries(&[("著", "zhu", 100), ("作", "zuo", 100)]), vec![]);
    assert_eq!(first_candidate(&mut e, "zhuzuo"), "著作", "C-94: 著(zhu)+作 in one run");
}

#[test]
fn c94_literal_segments_are_not_converted() {
    let simp: Arc<dyn SimplifiedConverter> = Arc::new(MemoryConverter::new(vec![], vec![('發', '发'), ('Q', 'Z')]));
    let mut e = engine(plain(), set2(entries(&[("發", "fa", 100)]), vec![], None, Some(simp)));
    assert_eq!(
        first_candidate(&mut e, "faQ"),
        "发Q",
        "C-94: literal segments are not converted"
    );
}

#[test]
fn c94_already_simplified_text_stays() {
    let mut e = both(
        vec![],
        vec![user_entry("发展", "fa zhan", 9), user_entry("看着", "kan zhe", 8)],
    );
    assert_eq!(
        first_candidate(&mut e, "fazhan"),
        "发展",
        "C-94: Simplified text stays as it is"
    );
    assert_eq!(first_candidate(&mut e, "kanzhe"), "看着");
}

#[test]
fn c94_c18_without_simplifier_neither_step_runs() {
    let mut e = engine(plain(), set2(fixture_traditional_entries(), vec![], s2t_aware(), None));
    assert_eq!(e.script(), Script::Simplified);
    assert_eq!(
        first_candidate(&mut e, "kanzhe"),
        "看著",
        "C-94/C-18: with simplifier None, step 1 does not run either"
    );
    assert_eq!(
        first_candidate(&mut e, "fazhan"),
        "發展",
        "C-18: simplifier None in Simplified shows source text unconverted"
    );
}

// ----------------------------------------------------------------------------- C-19

#[test]
fn c19_traditional_shows_source_text_as_stored() {
    let mut e = both(
        entries(&[
            ("證明了", "zheng ming le", 100),
            ("傢伙", "jia huo", 100),
            ("干擾", "gan rao", 100),
            ("干預", "gan yu", 100),
            ("考核", "kao he", 100),
            ("公里", "gong li", 100),
            ("皇后", "huang hou", 100),
        ]),
        vec![],
    );
    e.set_script(Script::Traditional);
    for (input, want) in [
        ("zhengmingle", "證明了"),
        ("jiahuo", "傢伙"),
        ("ganrao", "干擾"),
        ("ganyu", "干預"),
        ("kaohe", "考核"),
        ("gongli", "公里"),
        ("huanghou", "皇后"),
    ] {
        assert_eq!(
            first_candidate(&mut e, input),
            want,
            "C-19: a word with no Simplified-only char (C-95) is displayed as stored, not through s2t"
        );
    }
}

#[test]
fn c19_imported_simplified_word_converts() {
    let mut e = both(
        vec![],
        vec![
            user_entry("发展", "fa zhan", 9),
            user_entry("于是", "yu shi", 8),
            user_entry("看着", "kan zhe", 7),
        ],
    );
    e.set_script(Script::Traditional);
    assert_eq!(
        first_candidate(&mut e, "fazhan"),
        "發展",
        "C-19: an imported word with a Simplified-only char goes through to_traditional"
    );
    assert_eq!(
        first_candidate(&mut e, "yushi"),
        "于是",
        "C-19: an imported word without a Simplified-only char stays as it is"
    );
    assert_eq!(first_candidate(&mut e, "kanzhe"), "看着", "C-19: 看着 stays as it is");
}

#[test]
fn c19_runs_only_join_words_with_simplified_only_chars() {
    // 头+发: both are of that kind, so they convert as one run (phrase 头发 → 頭髮; word by word 頭發).
    let mut e = both(entries(&[("头", "tou", 100), ("发", "fa", 100)]), vec![]);
    e.set_script(Script::Traditional);
    assert_eq!(
        first_candidate(&mut e, "toufa"),
        "頭髮",
        "C-19: consecutive words of that kind convert as one run"
    );
    // 里+发: 里 is not of that kind, so it is never part of a run (the phrase 里发 → 裏髮 must not apply).
    let mut e = both(entries(&[("里", "li", 100), ("发", "fa", 100)]), vec![]);
    e.set_script(Script::Traditional);
    assert_eq!(
        first_candidate(&mut e, "lifa"),
        "里發",
        "C-19: a word that is not of that kind is never part of a run"
    );
    // 證明 + 了: the s2t phrase 明了 → 明瞭 must not join a Traditional word with the next one.
    let mut e = both(entries(&[("證明", "zheng ming", 100), ("了", "le", 100)]), vec![]);
    e.set_script(Script::Traditional);
    assert_eq!(first_candidate(&mut e, "zhengmingle"), "證明了", "C-19: no 證明瞭");
}

#[test]
fn c19_literal_segments_are_not_converted_with_traditional_source() {
    let mut e = both(entries(&[("干", "gan", 100), ("发", "fa", 100)]), vec![]);
    e.set_script(Script::Traditional);
    assert_eq!(first_candidate(&mut e, "ganQ"), "干Q", "C-19: as stored, literal kept");
    assert_eq!(
        first_candidate(&mut e, "faQ"),
        "發Q",
        "C-19: converted word, literal kept"
    );
}

#[test]
fn c19_every_entry_is_offered_in_both_scripts() {
    let mut e = both(
        fixture_traditional_entries(),
        vec![user_entry("发展", "fa zhan", 9), user_entry("頭髮", "tou fa", 8)],
    );
    // User entries rank first for their whole input (C-11).
    assert_eq!(first_candidate(&mut e, "fazhan"), "发展");
    assert_eq!(
        first_candidate(&mut e, "toufa"),
        "头发",
        "C-19/C-94: a Traditional import shown in Simplified"
    );
    e.set_script(Script::Traditional);
    assert_eq!(
        first_candidate(&mut e, "fazhan"),
        "發展",
        "C-19: a Simplified import shown in Traditional"
    );
    assert_eq!(first_candidate(&mut e, "toufa"), "頭髮");
}

// ----------------------------------------------------------------------------- C-09 (revision 5 note)

#[test]
fn c09_duplicates_by_displayed_text_in_simplified() {
    let mut e = both(entries(&[("後", "hou", 500), ("后", "hou", 400)]), vec![]);
    e.set_learning(true);
    let t = all_texts_for(&mut e, "hou");
    assert_eq!(count(&t, "后"), 1, "C-09: 後 and 后 both show 后, once: {t:?}");
    assert!(!t.contains(&"後".to_string()), "C-94: no 後 in Simplified: {t:?}");
    let o = e.select(index_of(&e, "后"));
    assert_eq!(o.commit.as_deref(), Some("后"));
    assert_eq!(
        o.learn,
        Some(LearnRecord {
            text: "後".into(),
            syllables: syls("hou")
        }),
        "C-09 note: the survivor is the higher-ranked entry (後, weight 500); its source text is learned"
    );
    // In Traditional both are shown (后 is not a Simplified-only char, C-95).
    e.set_script(Script::Traditional);
    let t = all_texts_for(&mut e, "hou");
    assert!(
        count(&t, "後") == 1 && count(&t, "后") == 1,
        "C-09/C-19: 後 and 后 are two candidates in Traditional: {t:?}"
    );
}

#[test]
fn c09_same_source_different_syllables() {
    // 著 zhe shows 着 and 著 zhu shows 著 in Simplified: two candidates. In Traditional both show 著: one.
    let mut e = engine(
        config(9, true, vec![]),
        set2(
            entries(&[("著", "zhe", 500), ("著", "zhu", 400)]),
            vec![],
            s2t_aware(),
            t2s(),
        ),
    );
    let t = all_texts_for(&mut e, "zh");
    assert!(
        count(&t, "着") == 1 && count(&t, "著") == 1,
        "C-09 note: same source, different syllables, different displayed text: both kept: {t:?}"
    );
    e.set_script(Script::Traditional);
    let t = all_texts_for(&mut e, "zh");
    assert_eq!(
        count(&t, "著"),
        1,
        "C-09 note: equal displayed text: one candidate: {t:?}"
    );
    assert!(!t.contains(&"着".to_string()), "{t:?}");
}

// ----------------------------------------------------------------------------- C-10, C-11

#[test]
fn c10_c11_ties_break_by_source_text() {
    // Equal weight: 法 (U+6CD5) < 發 (U+767C) by source; displayed, 发 (U+53D1) < 法. Source order decides.
    let mut e = both(entries(&[("發", "fa", 100), ("法", "fa", 100)]), vec![]);
    assert_eq!(
        all_texts_for(&mut e, "fa"),
        vec!["法".to_string(), "发".to_string()],
        "C-10 rule 3 (#1) and C-11 rule 4 (the rest) compare source text in code-point order"
    );
    e.set_script(Script::Traditional);
    assert_eq!(all_texts_for(&mut e, "fa"), vec!["法".to_string(), "發".to_string()]);
}

// ----------------------------------------------------------------------------- C-14, C-15

#[test]
fn c14_partial_selection_commits_displayed_and_learns_source() {
    let mut e = shipped_like();
    e.set_learning(true);
    type_str(&mut e, "fazhan");
    e.select(index_of(&e, "发"));
    assert_eq!(
        e.view().inline_text,
        "发zhan",
        "C-14: displayed text becomes the selected prefix"
    );
    let o = e.select(index_of(&e, "展"));
    assert_eq!(
        o.commit.as_deref(),
        Some("发展"),
        "C-14/INV-18: the displayed texts are committed"
    );
    assert_eq!(
        o.learn,
        Some(LearnRecord {
            text: "發展".into(),
            syllables: syls("fa zhan")
        }),
        "C-14: the concatenated source texts are learned"
    );
    // The C-14 example: picking 发展 commits 发展 and learns the lexicon's 發展.
    type_str(&mut e, "fazhan");
    let o = e.select(index_of(&e, "发展"));
    assert_eq!(o.commit.as_deref(), Some("发展"));
    assert_eq!(o.learn.map(|r| r.text), Some("發展".to_string()), "C-14 example");
}

#[test]
fn c15_forget_record_holds_source_text() {
    let mut e = shipped_like();
    e.set_learning(true);
    type_str(&mut e, "fazhan");
    e.select(index_of(&e, "发展"));
    type_str(&mut e, "fazhan");
    assert_eq!(e.view().candidates[0].text, "发展");
    let o = e.handle_key(&ctrl(Key::Delete));
    assert!(o.handled);
    assert_eq!(
        o.forget,
        Some(LearnRecord {
            text: "發展".into(),
            syllables: syls("fa zhan")
        }),
        "C-15: the forget record holds the source text"
    );
}

#[test]
fn c15_ctrl_delete_then_the_other_learned_spelling_takes_its_place() {
    // Learn 後面 and then 后面 (in Traditional without a converter, where they show apart), then in Simplified both
    // show 后面: Ctrl+Delete removes the newest, the other takes its place, a second Ctrl+Delete removes that one.
    let mut e = engine(
        plain(),
        set2(
            entries(&[("後面", "hou mian", 300), ("后面", "hou mian", 200)]),
            vec![],
            None,
            t2s(),
        ),
    );
    e.set_learning(true);
    e.set_script(Script::Traditional);
    type_str(&mut e, "houmian");
    assert_eq!(
        e.select(index_of(&e, "後面")).learn.map(|r| r.text),
        Some("後面".to_string())
    );
    type_str(&mut e, "houmian");
    assert_eq!(
        e.select(index_of(&e, "后面")).learn.map(|r| r.text),
        Some("后面".to_string())
    );
    e.set_script(Script::Simplified);
    type_str(&mut e, "houmian");
    let t = all_texts(&mut e);
    assert_eq!(count(&t, "后面"), 1, "C-09: one 后面 in Simplified: {t:?}");
    assert_eq!(e.view().candidates[0].text, "后面");
    let rec = |t: &str| {
        Some(LearnRecord {
            text: t.into(),
            syllables: syls("hou mian"),
        })
    };
    let o = e.handle_key(&ctrl(Key::Delete));
    assert_eq!(o.forget, rec("后面"), "C-15: the newest learned entry is removed first");
    assert!(e.view().composing, "C-15: the composition continues");
    assert_eq!(
        e.view().candidates[0].text,
        "后面",
        "C-15: the other learned entry takes its place"
    );
    let o = e.handle_key(&ctrl(Key::Delete));
    assert_eq!(o.forget, rec("後面"), "C-15: a second Ctrl+Delete removes that one");
    let o = e.handle_key(&ctrl(Key::Delete));
    assert!(o.handled);
    assert_eq!(
        o.forget, None,
        "C-15: what remains is a system candidate: nothing to forget"
    );
}

// ----------------------------------------------------------------------------- C-18

#[test]
fn c18_script_switch_rerenders_with_both_converters() {
    let mut e = shipped_like();
    type_str(&mut e, "fazhan");
    assert_eq!(e.view().candidates[0].text, "发展");
    e.set_script(Script::Traditional);
    let v = e.view();
    assert!(v.composing, "C-18: the composition continues");
    assert_eq!(v.candidates[0].text, "發展", "C-18/C-19: re-rendered as stored");
    e.set_script(Script::Simplified);
    assert_eq!(
        e.view().candidates[0].text,
        "发展",
        "C-18/C-94: re-rendered through t2s"
    );
    e.select(index_of(&e, "发"));
    assert_eq!(e.view().inline_text, "发zhan");
    e.set_script(Script::Traditional);
    assert_eq!(
        e.view().inline_text,
        "發zhan",
        "C-18: the selected prefix is re-rendered"
    );
}

#[test]
fn c18_missing_converter_shows_source_text() {
    // simplifier None in Simplified: source shown unconverted (green before revision 5 work: guard).
    let mut e = engine(plain(), set2(fixture_traditional_entries(), vec![], None, None));
    assert_eq!(first_candidate(&mut e, "xuexi"), "學習", "C-18: simplifier None");
    e.set_script(Script::Traditional);
    assert_eq!(first_candidate(&mut e, "xuexi"), "學習", "C-18: converter None");
    // converter None in Traditional with an imported Simplified word: shown unconverted.
    let mut e = engine(
        plain(),
        set2(vec![], vec![user_entry("发展", "fa zhan", 1)], None, t2s()),
    );
    e.set_script(Script::Traditional);
    assert_eq!(first_candidate(&mut e, "fazhan"), "发展", "C-18: converter None");
}

// ----------------------------------------------------------------------------- INV-07, INV-18, INV-22

/// Char-only converters, so a displayed text can be checked segment by segment.
fn char_only_t2s() -> MemoryConverter {
    let chars = read_opencc(&fixture("opencc_TSCharacters.txt"))
        .into_iter()
        .map(|(k, v)| (k.chars().next().unwrap(), v[0].chars().next().unwrap()))
        .collect();
    MemoryConverter::new(vec![], chars)
}

fn char_only_s2t() -> MemoryConverter {
    let chars = read_opencc(&fixture("opencc_STCharacters.txt"))
        .into_iter()
        .map(|(k, v)| (k.chars().next().unwrap(), v[0].chars().next().unwrap()))
        .collect();
    MemoryConverter::new(vec![], chars)
}

fn displayed(text: &str, syllables: &[rpy_engine::Syllable], script: Script) -> String {
    match script {
        Script::Simplified => char_only_t2s().to_simplified(&real::zhe_by_reading(text, syllables)),
        Script::Traditional => char_only_s2t().to_traditional(text),
    }
}

/// One case of the INV-07/INV-18 property. Returns whether the commit learned (no `Literal` segment was selected).
fn inv07_inv18_case(
    input: &str,
    picks: &[usize],
    commit_script: Script,
    retype_script: Script,
) -> Result<bool, TestCaseError> {
    let system = fixture_traditional_entries();
    let source_chars: HashSet<char> = system.iter().flat_map(|e| e.text.chars()).collect();
    let s2t: Arc<dyn ScriptConverter> = Arc::new(char_only_s2t());
    let t2s: Arc<dyn SimplifiedConverter> = Arc::new(char_only_t2s());
    let mut e = engine(plain(), set2(system, vec![], Some(s2t), Some(t2s)));
    e.set_learning(true);
    e.set_script(commit_script);
    type_str(&mut e, input);
    let mut pieces: Vec<String> = Vec::new();
    let mut literal = false;
    let mut commit = None;
    let mut learn = None;
    for p in picks.iter().chain(std::iter::repeat_n(&0, 20)) {
        let v = e.view();
        prop_assert!(!v.candidates.is_empty());
        let i = p % v.candidates.len();
        pieces.push(v.candidates[i].text.clone());
        literal |= v.candidates[i].source == SourceKind::Literal;
        let o = e.select(i);
        if o.commit.is_some() {
            commit = o.commit;
            learn = o.learn;
            break;
        }
    }
    let commit = commit.expect("selection eventually commits");
    prop_assert_eq!(
        &commit,
        &pieces.concat(),
        "INV-18: commit equals the concatenated selected displayed texts"
    );
    if literal {
        // C-15: no part of a learned text may come from a Literal segment, so nothing is learned. INV-18's text rule
        // is the assertion above.
        prop_assert!(
            learn.is_none(),
            "C-15: a commit with a Literal segment ({:?}) learns nothing, got {:?}",
            &pieces,
            &learn
        );
        return Ok(false);
    }
    let learn = learn.expect("C-15: a selection commit of lexicon words learns");
    prop_assert!(
        learn.text.chars().all(|c| source_chars.contains(&c)),
        "INV-18: LearnRecord.text {:?} is source text (only chars of the source lexicon), not displayed text {:?}",
        &learn.text,
        &commit
    );
    let text: Vec<char> = learn.text.chars().collect();
    prop_assert_eq!(text.len(), learn.syllables.len(), "fixture: one syllable per char");
    prop_assert_eq!(text.len(), commit.chars().count(), "fixture converters keep lengths");
    let mut at = 0;
    for piece in &pieces {
        let n = piece.chars().count();
        let src: String = text[at..at + n].iter().collect();
        prop_assert_eq!(
            &displayed(&src, &learn.syllables[at..at + n], commit_script),
            piece,
            "INV-18/C-14: the learned source of each selected segment displays as that segment ({:?})",
            &src
        );
        at += n;
    }
    e.set_script(retype_script);
    type_str(&mut e, input);
    prop_assert_eq!(
        &e.view().candidates[0].text,
        &displayed(&learn.text, &learn.syllables, retype_script),
        "INV-07: the learned source text, displayed for the current script, is candidate #1"
    );
    Ok(true)
}

/// INV-18: every committed text from selection is the concatenation of the selected displayed texts, and the
/// LearnRecord holds source text. INV-07: typing the input again shows that source text, displayed for the current
/// script, as candidate #1, in either script. Traditional source, both converters. C-15: a commit that selected a
/// `Literal` segment learns nothing. At least a quarter of the cases must reach the learning branch.
#[test]
fn inv07_inv18_source_text_learned_and_shown_first() {
    use proptest::test_runner::{Config, TestRunner};
    let cases = 256u32;
    let mut runner = TestRunner::new(Config {
        cases,
        failure_persistence: None,
        ..Config::default()
    });
    let strategy = (
        prop::sample::select(vec![
            "fazhan", "kanzhe", "zhuzuo", "zhaoji", "hou", "houmian", "xuexi", "guojia", "meiyou", "youxi", "qiankun",
            "yushi", "toufa", "zhuming", "jiahuo",
        ]),
        prop::collection::vec(0usize..5, 1..6),
        prop::sample::select(vec![Script::Simplified, Script::Traditional]),
        prop::sample::select(vec![Script::Simplified, Script::Traditional]),
    );
    let learned = std::cell::Cell::new(0u32);
    let run = std::cell::Cell::new(0u32);
    let result = runner.run(&strategy, |(input, picks, commit_script, retype_script)| {
        let l = inv07_inv18_case(input, &picks, commit_script, retype_script)?;
        run.set(run.get() + 1);
        learned.set(learned.get() + u32::from(l));
        Ok(())
    });
    if let Err(e) = result {
        panic!("INV-07/INV-18/C-15: {e}");
    }
    eprintln!("INV-07/INV-18: {} of {} cases learned", learned.get(), run.get());
    assert!(
        learned.get() * 4 >= run.get(),
        "INV-07/INV-18: the learning branch must not be vacuous: {} of {} cases learned",
        learned.get(),
        run.get()
    );
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 64, failure_persistence: None, .. ProptestConfig::default() })]

    /// INV-22 (and C-19): for any source text for which is_simplified is false, the text displayed in Traditional
    /// equals the source text; otherwise it is to_traditional(source).
    #[test]
    fn inv22_traditional_does_not_rewrite_traditional_text(
        chars in prop::collection::vec(prop::sample::select(vec![
            '干', '擾', '了', '證', '明', '後', '后', '里', '于', '是', '着', '傢', '伙', '发', '头', '预', '你',
        ]), 1..=10),
    ) {
        let text: String = chars.iter().collect();
        let n = chars.len();
        let pinyin = vec!["shi"; n].join(" ");
        let mut e = both(vec![], vec![user_entry(&text, &pinyin, 3)]);
        e.set_script(Script::Traditional);
        let shown = first_candidate(&mut e, &"shi".repeat(n));
        let conv = aware();
        let want = if conv.is_simplified(&text) { conv.to_traditional(&text) } else { text.clone() };
        prop_assert_eq!(shown, want, "INV-22/C-19 for {:?}", &text);
    }
}
