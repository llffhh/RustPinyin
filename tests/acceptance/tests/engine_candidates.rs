//! Acceptance tests: candidate list, sentence candidate, ranking, partial selection,
//! learning records, script switch, Traditional output, session overlay, conversion.
//! Covers C-09, C-10, C-11, C-14, C-15, C-18, C-19, C-22, C-25, E-02. Portable.

use std::collections::HashSet;
use std::sync::Arc;

use proptest::prelude::*;
use rpy_acceptance::*;
use rpy_engine::{Engine, FuzzyPair, Key, LearnRecord, LexEntry, MemoryConverter, Script, ScriptConverter, SourceKind};

fn conv() -> Option<Arc<dyn ScriptConverter>> {
    Some(Arc::new(fixture_converter()))
}

fn learning_engine() -> Engine {
    let mut e = fixture_engine();
    e.set_learning(true);
    e
}

// ----------------------------------------------------------------------------- E-02

#[test]
fn e02_lex_entry_parse_rejects_bad_input() {
    expect_err(LexEntry::parse("你", "nix", 1), "E-02", "E-02: unknown syllable");
    expect_err(LexEntry::parse("你", "ni3", 1), "E-02", "E-02: tone digit");
    expect_err(LexEntry::parse("", "ni", 1), "E-02", "E-02: empty text");
    expect_err(LexEntry::parse("你", "", 1), "E-02", "E-02: empty pinyin");
    expect_err(LexEntry::parse("你", "   ", 1), "E-02", "E-02: blank pinyin");
}

#[test]
fn e02_lex_entry_parse_accepts_valid_input() {
    let e = must(LexEntry::parse("北京", "bei jing", 7), "LexEntry::parse");
    assert_eq!(e.text, "北京");
    assert_eq!(e.syllables, syls("bei jing"));
    assert_eq!(e.weight, 7);
    assert_eq!(e.last_used, None);
}

// ----------------------------------------------------------------------------- C-09

#[test]
fn c09_first_candidate_covers_all_then_words_from_first_position() {
    let mut e = engine(
        plain(),
        set(
            entries(&[("你", "ni", 100), ("好", "hao", 100), ("尼", "ni", 100)]),
            vec![],
            None,
        ),
    );
    type_str(&mut e, "nihao");
    let all = all_candidates(&mut e);
    assert!(all[0].covers_all, "C-09/C-10: candidate #1 covers the whole input");
    assert_eq!(all[0].text, "你好");
    let rest: Vec<_> = all[1..].iter().map(|c| c.text.as_str()).collect();
    assert_eq!(
        rest,
        ["你", "尼"],
        "C-09: words matched from the first unconverted position, ranked (C-11)"
    );
    assert!(all[1..].iter().all(|c| !c.covers_all));
}

#[test]
fn c09_duplicates_removed_by_displayed_text() {
    // 你好 is both the sentence (你+好 or 你好) and a word: it appears once.
    let mut e = engine(plain(), set(fixture_system_entries(), vec![], conv()));
    type_str(&mut e, "nihao");
    let t = all_texts(&mut e);
    let uniq: HashSet<_> = t.iter().collect();
    assert_eq!(uniq.len(), t.len(), "C-09: no displayed text twice: {t:?}");
    // Two Simplified words that convert to the same Traditional text appear once in Traditional.
    let conv: Arc<dyn ScriptConverter> = Arc::new(MemoryConverter::new(vec![], vec![('后', '後'), ('後', '後')]));
    let mut e = engine(
        plain(),
        set(entries(&[("后", "hou", 100), ("後", "hou", 50)]), vec![], Some(conv)),
    );
    e.set_script(Script::Traditional);
    type_str(&mut e, "hou");
    let t = all_texts(&mut e);
    assert_eq!(
        t.iter().filter(|s| s.as_str() == "後").count(),
        1,
        "C-09: dedup by displayed text: {t:?}"
    );
}

#[test]
fn c09_list_holds_at_least_200_candidates() {
    let words: Vec<LexEntry> = (0..250u32)
        .map(|i| entry(&char::from_u32(0x4E00 + i).unwrap().to_string(), "shi", 1000 - i))
        .collect();
    let mut e = engine(config(9, false, vec![]), set(words, vec![], None));
    type_str(&mut e, "shi");
    let t = all_texts(&mut e);
    assert!(
        t.len() >= 200,
        "C-09: at least the first 200 candidates, got {}",
        t.len()
    );
}

// ----------------------------------------------------------------------------- C-10

#[test]
fn c10_single_word_sentence_has_word_source() {
    let mut e = engine(
        plain(),
        set(
            entries(&[("你好", "ni hao", 100), ("你", "ni", 100), ("好", "hao", 100)]),
            vec![],
            None,
        ),
    );
    type_str(&mut e, "nihao");
    let c = &e.view().candidates[0];
    assert_eq!(c.text, "你好", "C-10 rule 1: among equal weights, fewer words win");
    assert_eq!(
        c.source,
        SourceKind::System,
        "C-10: one-word path has the word's source"
    );
    assert!(c.covers_all);
}

#[test]
fn c10_multi_word_sentence_has_sentence_source() {
    let mut e = engine(
        plain(),
        set(
            entries(&[
                ("你好", "ni hao", 100),
                ("你", "ni", 100),
                ("好", "hao", 100),
                ("世界", "shi jie", 100),
            ]),
            vec![],
            None,
        ),
    );
    type_str(&mut e, "nihaoshijie");
    let c = &e.view().candidates[0];
    assert_eq!(c.text, "你好世界", "C-10: best path, fewer words among equal weights");
    assert_eq!(
        c.source,
        SourceKind::Sentence,
        "C-10: several words give source Sentence"
    );
    assert!(c.covers_all);
}

#[test]
fn c10_literal_when_no_word_matches() {
    let mut e = engine(plain(), set(entries(&[("你", "ni", 100)]), vec![], None));
    type_str(&mut e, "nixq");
    let c = &e.view().candidates[0];
    assert_eq!(c.text, "你xq", "C-10: literal raw text for spans no word matches");
    assert!(c.covers_all);
    let mut e = engine(plain(), set(entries(&[("你", "ni", 100)]), vec![], None));
    type_str(&mut e, "xq");
    let c = &e.view().candidates[0];
    assert_eq!(c.source, SourceKind::Literal, "C-10: Literal when no word matched");
    assert_eq!(c.text, "xq");
}

#[test]
fn c10_tie_break_fewer_fuzzy_edges() {
    // 宗 zong (exact) vs 中 zhong (fuzzy via z/zh). 中 has the lower code point, so only rule 2 picks 宗.
    let mut e = engine(
        config(5, false, vec![FuzzyPair::ZZh]),
        set(entries(&[("宗", "zong", 100), ("中", "zhong", 100)]), vec![], None),
    );
    type_str(&mut e, "zong");
    assert_eq!(e.view().candidates[0].text, "宗", "C-10 rule 2: fewer fuzzy edges win");
}

#[test]
fn c10_tie_break_code_point_order() {
    let mut e = engine(
        plain(),
        set(
            entries(&[("背景", "bei jing", 100), ("北京", "bei jing", 100)]),
            vec![],
            None,
        ),
    );
    type_str(&mut e, "beijing");
    assert_eq!(
        e.view().candidates[0].text,
        "北京",
        "C-10 rule 3: lower Simplified code point order wins"
    );
}

#[test]
fn c10_tie_break_uses_simplified_text_in_traditional() {
    // 发 (U+53D1) < 罚 (U+7F5A) in Simplified; they display as 發 / 罰.
    let conv: Arc<dyn ScriptConverter> = Arc::new(MemoryConverter::new(vec![], vec![('发', '發'), ('罚', '罰')]));
    let mut e = engine(
        plain(),
        set(entries(&[("罚", "fa", 100), ("发", "fa", 100)]), vec![], Some(conv)),
    );
    e.set_script(Script::Traditional);
    type_str(&mut e, "fa");
    assert_eq!(
        e.view().candidates[0].text,
        "發",
        "C-10 rule 3 compares Simplified text"
    );
}

// ----------------------------------------------------------------------------- C-11

#[test]
fn c11_coverage_first() {
    let mut e = engine(
        config(9, true, vec![]),
        set(
            entries(&[
                ("中国", "zhong guo", 100),
                ("中", "zhong", 100),
                ("钟", "zhong", 100),
                ("种", "zhong", 100),
                ("国", "guo", 100),
                ("知", "zhi", 100),
            ]),
            vec![],
            None,
        ),
    );
    type_str(&mut e, "zhongguo");
    let t = all_texts(&mut e);
    assert_eq!(t[0], "中国", "C-10: fewer words among equal weights");
    assert_eq!(
        &t[1..],
        ["中", "种", "钟", "知"],
        "C-11: coverage first (5 chars before 2), then code point order"
    );
}

#[test]
fn c11_system_entries_by_weight() {
    let mut e = engine(
        plain(),
        set(
            entries(&[
                ("你好", "ni hao", 1),
                ("尼", "ni", 300),
                ("你", "ni", 900),
                ("泥", "ni", 200),
            ]),
            vec![],
            None,
        ),
    );
    type_str(&mut e, "nihao");
    let t = all_texts(&mut e);
    assert_eq!(
        &t[1..4],
        ["你", "尼", "泥"],
        "C-11 rule 2: system entries by weight, highest first"
    );
}

#[test]
fn c11_user_layer_before_system_by_last_used() {
    let mut e = engine(
        plain(),
        set(
            entries(&[("你", "ni", 900), ("尼", "ni", 300), ("好", "hao", 100)]),
            vec![user_entry("尼", "ni", 10), user_entry("泥", "ni", 20)],
            None,
        ),
    );
    type_str(&mut e, "nihao");
    let t = all_texts(&mut e);
    let pos = |s: &str| {
        t.iter()
            .position(|x| x == s)
            .unwrap_or_else(|| panic!("{s} missing from {t:?}"))
    };
    assert!(
        pos("泥") < pos("尼") && pos("尼") < pos("你"),
        "C-11 rule 2: user entries by last_used, then system: {t:?}"
    );
    assert_eq!(
        t.iter().filter(|s| s.as_str() == "尼").count(),
        1,
        "C-09: 尼 appears once"
    );
    let all = all_candidates(&mut e);
    let ni = all.iter().find(|c| c.text == "尼").unwrap();
    assert_eq!(
        ni.source,
        SourceKind::User,
        "C-09: the duplicate keeps the higher-ranked (user) entry"
    );
}

#[test]
fn c11_session_learned_before_user_layer() {
    let mut e = engine(
        plain(),
        set(
            entries(&[("你", "ni", 900), ("泥", "ni", 200), ("好", "hao", 100)]),
            vec![user_entry("尼", "ni", 10)],
            None,
        ),
    );
    e.set_learning(true);
    type_str(&mut e, "ni");
    let i = index_of(&e, "泥");
    let o = e.select(i);
    assert!(o.learn.is_some());
    type_str(&mut e, "nihao");
    let t = all_texts(&mut e);
    let pos = |s: &str| t.iter().position(|x| x == s).unwrap();
    assert!(
        pos("泥") < pos("尼") && pos("尼") < pos("你"),
        "C-11 rule 2: session-learned, then user, then system: {t:?}"
    );
}

#[test]
fn c11_exact_before_fuzzy_then_code_point() {
    // 资 zi exact (U+8D44) and 知 zhi fuzzy (U+77E5, lower). Equal weight and coverage: rule 3 puts 资 first.
    let mut e = engine(
        config(5, false, vec![FuzzyPair::ZZh]),
        set(
            entries(&[("知", "zhi", 100), ("资", "zi", 100), ("好", "hao", 100)]),
            vec![],
            None,
        ),
    );
    type_str(&mut e, "zihao");
    let t = all_texts(&mut e);
    let pos = |s: &str| t.iter().position(|x| x == s).unwrap();
    assert!(pos("资") < pos("知"), "C-11 rule 3: exact before fuzzy: {t:?}");

    let mut e = engine(
        plain(),
        set(
            entries(&[("泥", "ni", 100), ("尼", "ni", 100), ("好", "hao", 100)]),
            vec![],
            None,
        ),
    );
    type_str(&mut e, "nihao");
    let t = all_texts(&mut e);
    assert_eq!(&t[1..3], ["尼", "泥"], "C-11 rule 4: code point order");
}

#[test]
fn c11_learned_whole_input_entry_goes_first() {
    let mut e = learning_engine();
    type_str(&mut e, "ni");
    let i = index_of(&e, "泥");
    e.select(i);
    type_str(&mut e, "ni");
    let c = &e.view().candidates[0];
    assert_eq!(
        c.text, "泥",
        "C-11 exception / INV-07: the just-learned whole-input entry is #1"
    );
    assert!(c.covers_all);

    let mut e = engine(
        plain(),
        set(fixture_system_entries(), vec![user_entry("泥", "ni", 5)], None),
    );
    type_str(&mut e, "ni");
    assert_eq!(
        e.view().candidates[0].text,
        "泥",
        "C-11 exception: a user entry covering the whole input is #1"
    );
}

// ----------------------------------------------------------------------------- C-14

#[test]
fn c14_partial_selection_builds_a_phrase() {
    let mut e = engine(
        plain(),
        set(
            entries(&[("你", "ni", 100), ("好", "hao", 100), ("号", "hao", 90)]),
            vec![],
            None,
        ),
    );
    e.set_learning(true);
    type_str(&mut e, "nihao");
    let o = e.select(index_of(&e, "你"));
    assert_eq!(o.commit, None, "C-14: partial selection does not commit");
    let v = e.view();
    assert_eq!(
        v.inline_text, "你hao",
        "C-14: displayed text becomes the selected prefix"
    );
    assert!(v.composing);
    assert!(
        texts(&v).contains(&"号".to_string()),
        "C-14: candidates computed again for the rest"
    );
    let o = e.select(index_of(&e, "号"));
    assert_eq!(
        o.commit.as_deref(),
        Some("你号"),
        "C-14: concatenated displayed texts are committed"
    );
    assert_eq!(
        o.learn,
        Some(LearnRecord {
            text: "你号".into(),
            syllables: syls("ni hao")
        }),
        "C-14: one LearnRecord with the concatenated text and syllables"
    );
    assert!(!e.view().composing);
}

#[test]
fn c14_partial_selection_in_traditional_commits_displayed_learns_simplified() {
    let mut e = engine(
        plain(),
        set(entries(&[("你", "ni", 100), ("号", "hao", 90)]), vec![], conv()),
    );
    e.set_learning(true);
    e.set_script(Script::Traditional);
    type_str(&mut e, "nihao");
    e.select(index_of(&e, "你"));
    let o = e.select(index_of(&e, "號"));
    assert_eq!(
        o.commit.as_deref(),
        Some("你號"),
        "C-14/INV-18: exactly what was shown is committed"
    );
    assert_eq!(
        o.learn.map(|r| r.text),
        Some("你号".to_string()),
        "C-14/INV-18: learn record holds Simplified text"
    );
}

// ----------------------------------------------------------------------------- C-15

#[test]
fn c15_learning_is_off_by_default() {
    let mut e = fixture_engine();
    type_str(&mut e, "ni");
    let o = press(&mut e, Key::Space);
    assert!(o.commit.is_some());
    assert_eq!(o.learn, None, "C-15: learning defaults to false");
}

#[test]
fn c15_selection_commit_learns_when_enabled() {
    let mut e = learning_engine();
    type_str(&mut e, "ni");
    let o = press(&mut e, Key::Digit(1));
    let c = o.commit.clone().expect("commit");
    assert_eq!(
        o.learn,
        Some(LearnRecord {
            text: c,
            syllables: syls("ni")
        }),
        "C-15: selection commit learns"
    );
}

#[test]
fn c15_text_length_limit() {
    let mut e = engine(plain(), set(entries(&[("啊", "a", 100)]), vec![], None));
    e.set_learning(true);
    type_str(&mut e, &"a".repeat(32));
    let o = press(&mut e, Key::Space);
    assert_eq!(o.commit.as_ref().map(|s| s.chars().count()), Some(32));
    assert!(o.learn.is_some(), "C-15: 32 chars may be learned");

    type_str(&mut e, &"a".repeat(33));
    let o = press(&mut e, Key::Space);
    assert_eq!(o.commit.as_ref().map(|s| s.chars().count()), Some(33));
    assert_eq!(o.learn, None, "C-15: more than 32 chars is never learned");
}

#[test]
fn c15_literal_segments_are_never_learned() {
    let mut e = engine(plain(), set(entries(&[("你", "ni", 100)]), vec![], None));
    e.set_learning(true);
    type_str(&mut e, "nixq");
    let o = press(&mut e, Key::Space);
    assert_eq!(o.commit.as_deref(), Some("你xq"));
    assert_eq!(o.learn, None, "C-15: no part may come from a Literal segment");

    type_str(&mut e, "niA");
    let o = press(&mut e, Key::Space);
    assert!(o.commit.is_some());
    assert_eq!(o.learn, None, "C-15: uppercase literal segment is never learned");
}

#[test]
fn c15_enter_shift_tap_and_punctuation_never_learn() {
    let mut e = learning_engine();
    type_str(&mut e, "ni");
    assert_eq!(press(&mut e, Key::Enter).learn, None, "C-15: Enter never learns");
    type_str(&mut e, "ni");
    assert_eq!(press(&mut e, Key::ShiftTap).learn, None, "C-15: ShiftTap never learns");
    press(&mut e, Key::ShiftTap);
    assert_eq!(
        press(&mut e, Key::Punct(',')).learn,
        None,
        "C-15: idle punctuation never learns"
    );
}

#[test]
fn c15_punctuation_while_composing_learns_the_candidate() {
    let mut e = learning_engine();
    type_str(&mut e, "ni");
    let first = page_texts(&e)[0].clone();
    let o = press(&mut e, Key::Punct('.'));
    assert_eq!(o.commit, Some(format!("{first}。")));
    assert_eq!(
        o.learn.map(|r| r.text),
        Some(first),
        "C-16/C-15: the candidate (not the mark) is learned"
    );
}

#[test]
fn c15_ctrl_delete_forgets_learned_candidate() {
    let mut e = learning_engine();
    type_str(&mut e, "ni");
    e.select(index_of(&e, "泥"));
    type_str(&mut e, "ni");
    assert_eq!(e.view().candidates[0].text, "泥");
    let o = e.handle_key(&ctrl(Key::Delete));
    assert!(o.handled, "C-15: Ctrl+Delete is handled");
    assert_eq!(
        o.forget,
        Some(LearnRecord {
            text: "泥".into(),
            syllables: syls("ni")
        }),
        "C-15: forget record"
    );
    press(&mut e, Key::Escape);
    type_str(&mut e, "ni");
    assert_ne!(
        e.view().candidates[0].text,
        "泥",
        "C-15: removed from the session overlay"
    );
}

#[test]
fn c15_ctrl_delete_forgets_user_candidate_and_ignores_system() {
    let mut e = engine(
        plain(),
        set(fixture_system_entries(), vec![user_entry("泥", "ni", 5)], None),
    );
    type_str(&mut e, "ni");
    assert_eq!(e.view().candidates[0].source, SourceKind::User);
    let o = e.handle_key(&ctrl(Key::Delete));
    assert!(o.handled);
    assert_eq!(
        o.forget.map(|r| r.text),
        Some("泥".to_string()),
        "C-15: user-layer candidate is forgotten"
    );

    let mut e = fixture_engine();
    type_str(&mut e, "ni");
    let before = view_sig(&e.view());
    let o = e.handle_key(&ctrl(Key::Delete));
    assert!(o.handled, "C-15: Ctrl+Delete on a system candidate is handled");
    assert_eq!(o.forget, None, "C-15: and does nothing");
    assert_eq!(view_sig(&e.view()), before);
}

// ----------------------------------------------------------------------------- C-18

#[test]
fn c18_new_engine_is_simplified() {
    assert_eq!(
        fixture_engine().script(),
        Script::Simplified,
        "C-18: a new engine starts in Simplified"
    );
}

#[test]
fn c18_set_script_rerenders_without_ending_composition() {
    let mut e = fixture_engine();
    type_str(&mut e, "fazhan");
    assert_eq!(e.view().candidates[0].text, "发展");
    e.set_script(Script::Traditional);
    assert_eq!(e.script(), Script::Traditional);
    let v = e.view();
    assert!(v.composing, "C-18: the composition continues");
    assert_eq!(v.candidates[0].text, "發展", "C-18: candidates re-rendered");
    e.set_script(Script::Simplified);
    assert_eq!(e.view().candidates[0].text, "发展");
}

#[test]
fn c18_set_script_keeps_highlight_and_page() {
    let mut e = fixture_engine();
    type_str(&mut e, "shi");
    press(&mut e, Key::PageDown);
    press(&mut e, Key::Right);
    press(&mut e, Key::Right);
    let (p, h) = (e.view().page, e.view().highlighted);
    e.set_script(Script::Traditional);
    assert_eq!(
        (e.view().page, e.view().highlighted),
        (p, h),
        "C-18: highlight and page are kept"
    );
}

#[test]
fn c18_selected_prefix_is_rerendered() {
    let mut e = fixture_engine();
    type_str(&mut e, "fazhan");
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
fn c18_traditional_without_converter_shows_simplified() {
    let mut e = engine(plain(), set(fixture_system_entries(), vec![], None));
    e.set_script(Script::Traditional);
    type_str(&mut e, "fazhan");
    assert_eq!(
        e.view().candidates[0].text,
        "发展",
        "C-18: converter None shows Simplified"
    );
}

// ----------------------------------------------------------------------------- C-19

#[test]
fn c19_traditional_display_uses_converter() {
    let mut e = fixture_engine();
    e.set_script(Script::Traditional);
    type_str(&mut e, "toufa");
    assert_eq!(e.view().candidates[0].text, "頭髮", "C-19/C-25: phrase table first");
    press(&mut e, Key::Escape);
    type_str(&mut e, "shi");
    let t = all_texts(&mut e);
    assert!(
        t.contains(&"時".to_string()) && t.contains(&"師".to_string()),
        "C-19: chars converted: {t:?}"
    );
    assert!(
        !t.contains(&"时".to_string()),
        "C-19: no Simplified text when a mapping exists"
    );
}

#[test]
fn c19_literal_segments_are_not_converted() {
    let conv: Arc<dyn ScriptConverter> = Arc::new(MemoryConverter::new(vec![], vec![('发', '發'), ('Q', 'Z')]));
    let mut e = engine(plain(), set(entries(&[("发", "fa", 100)]), vec![], Some(conv)));
    e.set_script(Script::Traditional);
    type_str(&mut e, "faQ");
    assert_eq!(
        e.view().candidates[0].text,
        "發Q",
        "C-19: literal segments are not converted"
    );
}

#[test]
fn c19_learned_in_traditional_is_offered_in_simplified() {
    let mut e = learning_engine();
    e.set_script(Script::Traditional);
    type_str(&mut e, "fa");
    let o = e.select(index_of(&e, "發"));
    assert_eq!(
        o.learn.as_ref().map(|r| r.text.as_str()),
        Some("发"),
        "C-19: overlay holds Simplified text"
    );
    e.set_script(Script::Simplified);
    type_str(&mut e, "fa");
    assert_eq!(
        e.view().candidates[0].text,
        "发",
        "C-19/INV-07: learned word offered in the other script"
    );
}

#[test]
fn c19_traditional_entries_pass_through() {
    let mut e = engine(plain(), set(vec![], vec![user_entry("頭髮", "tou fa", 9)], conv()));
    e.set_script(Script::Traditional);
    type_str(&mut e, "toufa");
    assert_eq!(
        e.view().candidates[0].text,
        "頭髮",
        "C-19: entries already Traditional pass unchanged"
    );
    e.set_script(Script::Simplified);
    assert_eq!(
        e.view().candidates[0].text,
        "頭髮",
        "C-19: stored text is shown as is in Simplified"
    );
}

// ----------------------------------------------------------------------------- C-22

#[test]
fn c22_overlay_survives_set_sources() {
    let mut e = learning_engine();
    type_str(&mut e, "ni");
    e.select(index_of(&e, "泥"));
    e.set_sources(set(fixture_system_entries(), vec![], conv()));
    type_str(&mut e, "ni");
    assert_eq!(e.view().candidates[0].text, "泥", "C-22: set_sources keeps the overlay");
}

#[test]
fn c22_learned_record_ranks_immediately() {
    let mut e = learning_engine();
    type_str(&mut e, "nihao");
    e.select(index_of(&e, "尼"));
    let o = e.select(index_of(&e, "号"));
    assert_eq!(o.commit.as_deref(), Some("尼号"));
    type_str(&mut e, "nihao");
    assert_eq!(
        e.view().candidates[0].text,
        "尼号",
        "C-22: emitted LearnRecord joins the overlay straight away"
    );
}

// ----------------------------------------------------------------------------- C-25

fn mc() -> MemoryConverter {
    MemoryConverter::new(
        vec![
            ("头发".into(), "頭髮".into()),
            ("发展".into(), "發展".into()),
            ("中国".into(), "中國".into()),
            ("中国人".into(), "中國人!".into()),
        ],
        vec![('发', '發'), ('头', '頭'), ('国', '國')],
    )
}

#[test]
fn c25_longest_phrase_then_chars_then_unchanged() {
    let c = mc();
    assert_eq!(
        c.to_traditional("头发展"),
        "頭髮展",
        "C-25: longest phrase at each position, left to right"
    );
    assert_eq!(c.to_traditional("发展头"), "發展頭");
    assert_eq!(c.to_traditional("中国人"), "中國人!", "C-25: longest key wins");
    assert_eq!(c.to_traditional("中国"), "中國");
    assert_eq!(
        c.to_traditional("发a国b"),
        "發a國b",
        "C-25: chars not in a table are kept"
    );
    assert_eq!(c.to_traditional(""), "");
}

#[test]
fn c25_compiled_converter_uses_first_value() {
    let meta = rpy_dict::LexiconMeta {
        kind: rpy_dict::DataKind::Converter,
        id: "s2t-test".into(),
        license: "Apache-2.0".into(),
        source: "BYVoid/OpenCC@test".into(),
    };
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
    let bytes = must(
        rpy_dict::compile_converter(&meta, &phrases, &chars),
        "compile_converter",
    );
    let c = must(
        rpy_dict::CompiledConverter::from_bytes(bytes),
        "CompiledConverter::from_bytes",
    );
    assert_eq!(c.to_traditional("发"), "發", "C-25: first value of the char table");
    assert_eq!(c.to_traditional("后"), "後");
    assert_eq!(c.to_traditional("头发"), "頭髮", "C-25: phrase table");
    assert_eq!(c.to_traditional("中国人"), "中國人");
    assert_eq!(c.to_traditional("展x"), "展x");
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, .. ProptestConfig::default() })]

    /// C-25: chars in neither table are preserved, in order; never panics.
    #[test]
    fn c25_unmapped_chars_preserved(s in "[a-z0-9 好你展世]{0,40}") {
        prop_assert_eq!(mc().to_traditional(&s), s);
    }

    #[test]
    fn c25_never_panics(s in ".{0,64}") {
        let _ = mc().to_traditional(&s);
        let _ = fixture_converter().to_traditional(&s);
    }

    /// C-25: MemoryConverter and CompiledConverter agree.
    #[test]
    fn c25_memory_and_compiled_agree(s in "[头发展中国人后时号师诗abc]{0,24}") {
        let meta = rpy_dict::LexiconMeta { kind: rpy_dict::DataKind::Converter, id: "t".into(), license: "Apache-2.0".into(), source: "t".into() };
        let phrases = read_opencc(&fixture("opencc_STPhrases.txt"));
        let chars: Vec<(char, Vec<char>)> = read_opencc(&fixture("opencc_STCharacters.txt"))
            .into_iter()
            .map(|(k, v)| (k.chars().next().unwrap(), v.iter().map(|s| s.chars().next().unwrap()).collect()))
            .collect();
        let compiled = must(rpy_dict::CompiledConverter::from_bytes(must(rpy_dict::compile_converter(&meta, &phrases, &chars), "compile")), "open");
        prop_assert_eq!(compiled.to_traditional(&s), fixture_converter().to_traditional(&s));
    }
}
