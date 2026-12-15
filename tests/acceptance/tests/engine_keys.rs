//! Acceptance tests: engine key handling, paging, selection keys, punctuation, mode switch,
//! would_handle and configuration changes.
//! Covers C-07, C-08, C-12, C-13, C-16, C-17, C-20, C-21, E-01. Portable.

use std::sync::Arc;

use rpy_acceptance::*;
use rpy_engine::{Engine, EngineConfig, FuzzyPair, InputMode, Key, KeyEvent, Script, SourceKind, chinese_punctuation};

const PUNCT_TABLE: &[(char, &str)] = &[
    (',', "，"),
    ('.', "。"),
    ('?', "？"),
    ('!', "！"),
    (';', "；"),
    (':', "："),
    ('(', "（"),
    (')', "）"),
    ('<', "《"),
    ('>', "》"),
    ('[', "【"),
    (']', "】"),
    ('\\', "、"),
    ('^', "……"),
    ('_', "——"),
    ('$', "￥"),
    ('~', "～"),
    ('`', "·"),
];

const UNMAPPED_PUNCT: &[char] = &['@', '#', '%', '&', '*', '+', '{', '}', '|', '/', '-', '='];

// ----------------------------------------------------------------------------- C-07

#[test]
fn c07_new_engine_is_idle_in_chinese_mode() {
    let e = fixture_engine();
    assert_eq!(
        e.mode(),
        InputMode::Chinese,
        "C-07/C-17: a new engine starts in Chinese mode"
    );
    assert!(!e.view().composing, "C-07: a new engine is idle");
}

#[test]
fn c07_lowercase_letter_starts_a_composition() {
    for c in 'a'..='z' {
        let mut e = fixture_engine();
        let o = e.handle_key(&ev(Key::Letter(c)));
        assert!(o.handled, "C-07: Letter({c}) is handled while idle");
        assert!(e.view().composing, "C-07: Letter({c}) starts a composition");
        assert_eq!(o.commit, None);
    }
}

#[test]
fn c07_uppercase_and_modified_letters_do_not_start_a_composition() {
    let mut e = fixture_engine();
    let o = e.handle_key(&KeyEvent {
        key: Key::Letter('N'),
        shift: true,
        ctrl: false,
        alt: false,
    });
    assert!(!o.handled, "C-07: uppercase Letter while idle is not handled");
    assert!(!e.view().composing);
    let o = e.handle_key(&ctrl(Key::Letter('n')));
    assert!(!o.handled, "C-07: Ctrl+letter is not handled");
    assert!(!e.view().composing);
    let o = e.handle_key(&alt(Key::Letter('n')));
    assert!(!o.handled, "C-07: Alt+letter is not handled");
    assert!(!e.view().composing);
}

#[test]
fn c07_english_mode_handles_only_shift_tap() {
    let mut e = fixture_engine();
    e.set_mode(InputMode::English);
    let keys = [
        Key::Letter('n'),
        Key::Letter('N'),
        Key::Digit(1),
        Key::Punct(','),
        Key::Punct('.'),
        Key::Punct('"'),
        Key::Punct('\''),
        Key::Space,
        Key::Enter,
        Key::Escape,
        Key::Backspace,
        Key::PageDown,
        Key::Other,
    ];
    for k in keys {
        assert!(
            !e.handle_key(&ev(k)).handled,
            "C-07: {k:?} is not handled in English mode"
        );
        assert!(!e.view().composing, "C-07: no composition in English mode");
    }
    assert!(
        e.handle_key(&ev(Key::ShiftTap)).handled,
        "C-07: ShiftTap is handled in English mode"
    );
    assert_eq!(e.mode(), InputMode::Chinese);
}

// ----------------------------------------------------------------------------- C-08

#[test]
fn c08_letters_and_separator_append_to_raw_input() {
    let mut e = fixture_engine();
    for o in type_str(&mut e, "ni'hao") {
        assert!(o.handled, "C-08: letters and ' are handled while composing");
    }
    assert_eq!(e.view().inline_text, "ni'hao");
}

#[test]
fn c08_uppercase_letter_is_a_literal_segment() {
    let mut e = fixture_engine();
    type_str(&mut e, "ni");
    let o = e.handle_key(&char_key('A'));
    assert!(o.handled, "C-08: an uppercase letter is handled while composing");
    assert_eq!(e.view().inline_text, "niA", "C-08: appended as a literal segment");
    assert!(e.view().composing);
}

#[test]
fn c08_backspace_removes_last_raw_char_then_ends_without_commit() {
    let mut e = fixture_engine();
    type_str(&mut e, "nih");
    let o = press(&mut e, Key::Backspace);
    assert!(o.handled);
    assert_eq!(e.view().inline_text, "ni", "C-08: Backspace removes the last raw char");
    press(&mut e, Key::Backspace);
    assert_eq!(e.view().inline_text, "n");
    let o = press(&mut e, Key::Backspace);
    assert!(o.handled, "C-08: the last Backspace is handled");
    assert_eq!(o.commit, None, "C-08: the composition ends with no commit");
    assert!(!e.view().composing, "C-08: nothing left ends the composition");
}

#[test]
fn c08_backspace_undoes_latest_partial_selection() {
    let mut e = engine(
        plain(),
        set(entries(&[("你", "ni", 100), ("好", "hao", 100)]), vec![], None),
    );
    type_str(&mut e, "nihao");
    let i = index_of(&e, "你");
    let o = e.select(i);
    assert_eq!(o.commit, None, "C-14: a partial selection does not commit");
    assert_eq!(e.view().inline_text, "你hao");
    for _ in 0..3 {
        press(&mut e, Key::Backspace);
    }
    assert_eq!(e.view().inline_text, "你", "C-08: raw input removed first");
    assert!(e.view().composing);
    press(&mut e, Key::Backspace);
    assert_eq!(
        e.view().inline_text,
        "ni",
        "C-08: Backspace with empty raw input undoes the latest partial selection"
    );
    assert!(e.view().composing);
}

#[test]
fn c08_raw_input_is_capped_at_64_chars() {
    let mut e = fixture_engine();
    let s = "a".repeat(70);
    for (i, o) in type_str(&mut e, &s).iter().enumerate() {
        assert!(o.handled, "C-08: extra chars are handled (key {i})");
    }
    assert_eq!(
        e.view().inline_text.chars().count(),
        64,
        "C-08: raw input capped at 64 chars"
    );
}

// ----------------------------------------------------------------------------- C-12

fn shi_engine() -> Engine {
    let mut e = fixture_engine();
    type_str(&mut e, "shi");
    e
}

#[test]
fn c12_page_shape_and_labels() {
    let e = shi_engine();
    let v = e.view();
    assert_eq!(v.candidates.len(), 5, "C-12: page_size 5");
    let labels: Vec<_> = v.candidates.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(labels, ["1", "2", "3", "4", "5"], "C-12: labels 1..5");
    assert_eq!((v.page, v.highlighted), (0, 0));
    assert!(!v.has_prev_page && v.has_next_page);
}

#[test]
fn c12_page_keys() {
    let mut e = shi_engine();
    for (key, page) in [
        (Key::PageDown, 1),
        (Key::PageDown, 2),
        (Key::PageUp, 1),
        (Key::Punct('/'), 2),
        (Key::Punct('.'), 1),
        (Key::Down, 2),
        (Key::Up, 1),
        (Key::Up, 0),
    ] {
        let o = press(&mut e, key);
        assert!(o.handled, "C-12: {key:?} is handled");
        let v = e.view();
        assert_eq!(v.page, page, "C-12: {key:?} goes to page {page}");
        assert_eq!(v.highlighted, 0, "C-12: highlight at index 0 after paging");
        assert!(v.composing, "C-12: paging does not end the composition");
    }
}

#[test]
fn c12_paging_past_either_end_is_handled_and_does_nothing() {
    let mut e = shi_engine();
    let before = view_sig(&e.view());
    for k in [Key::PageUp, Key::Punct('.'), Key::Up] {
        let o = press(&mut e, k);
        assert!(o.handled, "C-12: {k:?} on the first page is handled");
        assert_eq!(view_sig(&e.view()), before, "C-12: and does nothing");
    }
    while e.view().has_next_page {
        press(&mut e, Key::PageDown);
    }
    let last = view_sig(&e.view());
    for k in [Key::PageDown, Key::Punct('/'), Key::Down] {
        assert!(press(&mut e, k).handled, "C-12: {k:?} on the last page is handled");
        assert_eq!(view_sig(&e.view()), last, "C-12: and does nothing");
    }
    let o = e.page(true);
    assert!(o.handled, "C-12: Engine::page past the end is handled");
    assert_eq!(view_sig(&e.view()), last);
}

#[test]
fn c12_left_right_move_highlight_across_pages() {
    let mut e = shi_engine();
    let page0 = page_texts(&e);
    for i in 1..5 {
        press(&mut e, Key::Right);
        assert_eq!(e.view().highlighted, i, "C-12: Right moves the highlight");
        assert_eq!(e.view().page, 0);
    }
    press(&mut e, Key::Right);
    assert_eq!(
        (e.view().page, e.view().highlighted),
        (1, 0),
        "C-12: Right past the end continues on the next page"
    );
    press(&mut e, Key::Left);
    assert_eq!(
        (e.view().page, e.view().highlighted),
        (0, 4),
        "C-12: Left past the start continues on the previous page"
    );
    assert_eq!(page_texts(&e), page0);
}

#[test]
fn c12_highlight_resets_when_list_changes() {
    let mut e = fixture_engine();
    type_str(&mut e, "sh");
    press(&mut e, Key::PageDown);
    press(&mut e, Key::Right);
    type_str(&mut e, "i");
    let v = e.view();
    assert_eq!(
        (v.page, v.highlighted),
        (0, 0),
        "C-12: highlight back to index 0 of page 0 when the list changes"
    );
}

// ----------------------------------------------------------------------------- C-13

#[test]
fn c13_digit_selects_candidate() {
    let mut e = shi_engine();
    let t = page_texts(&e);
    let o = press(&mut e, Key::Digit(3));
    assert!(o.handled);
    assert_eq!(
        o.commit.as_deref(),
        Some(t[2].as_str()),
        "C-13: Digit(3) selects candidate 3"
    );
    assert!(!e.view().composing, "INV-05: idle after commit");
}

#[test]
fn c13_out_of_range_digits_are_handled_and_do_nothing() {
    let mut e = shi_engine();
    while e.view().has_next_page {
        press(&mut e, Key::PageDown);
    }
    let n = e.view().candidates.len();
    assert!(n < 5, "fixture: last page of shi is short");
    let before = view_sig(&e.view());
    for d in [0u8, (n as u8) + 1, 9] {
        let o = press(&mut e, Key::Digit(d));
        assert!(o.handled, "C-13: Digit({d}) is handled");
        assert_eq!(o.commit, None, "C-13: Digit({d}) does nothing");
        assert_eq!(view_sig(&e.view()), before, "C-13: Digit({d}) does nothing");
    }
}

#[test]
fn c13_space_selects_highlighted() {
    let mut e = shi_engine();
    let t = page_texts(&e);
    press(&mut e, Key::Right);
    let o = press(&mut e, Key::Space);
    assert_eq!(
        o.commit.as_deref(),
        Some(t[1].as_str()),
        "C-13: Space selects the highlighted candidate"
    );
}

#[test]
fn c13_enter_commits_inline_text_without_learning() {
    let mut e = fixture_engine();
    e.set_learning(true);
    type_str(&mut e, "ni'hao");
    let o = press(&mut e, Key::Enter);
    assert!(o.handled);
    assert_eq!(
        o.commit.as_deref(),
        Some("ni'hao"),
        "C-13: Enter commits inline_text as shown"
    );
    assert_eq!(o.learn, None, "C-13/C-15: Enter never learns");
    assert!(!e.view().composing);
}

#[test]
fn c13_enter_commits_selected_prefix_as_shown() {
    let mut e = engine(
        plain(),
        set(entries(&[("你", "ni", 100), ("好", "hao", 100)]), vec![], None),
    );
    e.set_learning(true);
    type_str(&mut e, "nihao");
    let i = index_of(&e, "你");
    e.select(i);
    let o = press(&mut e, Key::Enter);
    assert_eq!(
        o.commit.as_deref(),
        Some("你hao"),
        "C-13: Enter commits inline_text as shown"
    );
    assert_eq!(o.learn, None);
}

#[test]
fn c13_escape_commits_nothing() {
    let mut e = shi_engine();
    let o = press(&mut e, Key::Escape);
    assert!(o.handled);
    assert_eq!(o.commit, None, "C-13: Escape commits nothing");
    assert!(!e.view().composing, "C-13/INV-05: Escape ends the composition");
}

#[test]
fn c13_tab_home_end_delete_are_handled_and_do_nothing() {
    let mut e = shi_engine();
    press(&mut e, Key::Right);
    let before = view_sig(&e.view());
    for k in [Key::Tab, Key::Home, Key::End, Key::Delete] {
        let o = press(&mut e, k);
        assert!(o.handled, "C-13: {k:?} is handled while composing");
        assert_eq!(o.commit, None);
        assert_eq!(view_sig(&e.view()), before, "C-13: {k:?} does nothing");
    }
}

#[test]
fn c13_ctrl_and_alt_keys_are_not_handled() {
    let mut e = shi_engine();
    let before = view_sig(&e.view());
    for k in [
        ctrl(Key::Letter('a')),
        ctrl(Key::Digit(1)),
        alt(Key::Space),
        alt(Key::Letter('x')),
        ctrl(Key::Enter),
    ] {
        let o = e.handle_key(&k);
        assert!(!o.handled, "C-13: {k:?} is not handled");
        assert_eq!(view_sig(&e.view()), before, "C-13: composition unchanged after {k:?}");
    }
}

// ----------------------------------------------------------------------------- C-16

#[test]
fn c16_chinese_punctuation_table() {
    for (c, s) in PUNCT_TABLE {
        assert_eq!(chinese_punctuation(*c), Some(*s), "C-16: chinese_punctuation({c:?})");
    }
    for c in UNMAPPED_PUNCT {
        assert_eq!(chinese_punctuation(*c), None, "C-16: {c:?} is not in the table");
    }
}

#[test]
fn c16_idle_chinese_punctuation_commits_mapped_text() {
    for (c, s) in PUNCT_TABLE {
        let mut e = fixture_engine();
        let o = press(&mut e, Key::Punct(*c));
        assert!(o.handled, "C-16: {c:?} is handled in Chinese mode");
        assert_eq!(o.commit.as_deref(), Some(*s), "C-16: {c:?} commits {s:?}");
        assert!(!e.view().composing);
    }
}

#[test]
fn c16_quotes_alternate_starting_with_opening_mark() {
    let mut e = fixture_engine();
    let got: Vec<_> = (0..4)
        .map(|_| press(&mut e, Key::Punct('"')).commit.unwrap_or_default())
        .collect();
    assert_eq!(got, ["“", "”", "“", "”"], "C-16: \" alternates");
    let got: Vec<_> = (0..3)
        .map(|_| press(&mut e, Key::Punct('\'')).commit.unwrap_or_default())
        .collect();
    assert_eq!(got, ["‘", "’", "‘"], "C-16: ' alternates");
}

#[test]
fn c16_unmapped_punctuation_is_not_handled() {
    for c in UNMAPPED_PUNCT {
        let mut e = fixture_engine();
        let o = press(&mut e, Key::Punct(*c));
        assert!(
            !o.handled,
            "C-16: {c:?} is not in the table and is not handled while idle"
        );
        assert_eq!(o.commit, None);
    }
}

#[test]
fn c16_punctuation_while_composing_commits_candidate_and_mark() {
    let mut e = fixture_engine();
    type_str(&mut e, "ni");
    let first = page_texts(&e)[0].clone();
    let o = press(&mut e, Key::Punct(','));
    assert!(o.handled);
    assert_eq!(
        o.commit,
        Some(format!("{first}，")),
        "C-16: highlighted candidate + mapped text as one commit"
    );
    assert!(!e.view().composing);
}

#[test]
fn c16_period_slash_apostrophe_keep_their_composing_meaning() {
    let mut e = shi_engine();
    let o = press(&mut e, Key::Punct('/'));
    assert_eq!(o.commit, None, "C-16: / pages while composing");
    assert_eq!(e.view().page, 1);
    let o = press(&mut e, Key::Punct('.'));
    assert_eq!(o.commit, None, "C-16: . pages while composing");
    assert_eq!(e.view().page, 0);
    assert!(
        !press(&mut e, Key::Punct('-')).handled,
        "C-16: - is not handled while composing"
    );
    assert!(
        !press(&mut e, Key::Punct('=')).handled,
        "C-16: = is not handled while composing"
    );
    let o = press(&mut e, Key::Punct('\''));
    assert_eq!(o.commit, None, "C-16: ' is the separator while composing");
    assert_eq!(e.view().inline_text, "shi'");
}

#[test]
fn c16_english_mode_handles_no_punctuation() {
    let mut e = fixture_engine();
    e.set_mode(InputMode::English);
    for (c, _) in PUNCT_TABLE {
        assert!(
            !press(&mut e, Key::Punct(*c)).handled,
            "C-16: {c:?} goes to the host in English mode"
        );
    }
    assert!(!press(&mut e, Key::Punct('"')).handled);
}

#[test]
fn c16_punctuation_same_in_traditional() {
    for (c, s) in PUNCT_TABLE {
        let mut e = fixture_engine();
        e.set_script(Script::Traditional);
        assert_eq!(
            press(&mut e, Key::Punct(*c)).commit.as_deref(),
            Some(*s),
            "C-16: {c:?} in Traditional"
        );
    }
}

// ----------------------------------------------------------------------------- C-17

#[test]
fn c17_shift_tap_toggles_mode() {
    let mut e = fixture_engine();
    let o = press(&mut e, Key::ShiftTap);
    assert!(o.handled);
    assert_eq!(e.mode(), InputMode::English, "C-17: ShiftTap toggles to English");
    press(&mut e, Key::ShiftTap);
    assert_eq!(e.mode(), InputMode::Chinese, "C-17: and back to Chinese");
}

#[test]
fn c17_shift_tap_while_composing_commits_inline_text_without_learning() {
    let mut e = fixture_engine();
    e.set_learning(true);
    type_str(&mut e, "ni");
    let o = press(&mut e, Key::ShiftTap);
    assert!(o.handled);
    assert_eq!(o.commit.as_deref(), Some("ni"), "C-17: commits inline_text as shown");
    assert_eq!(o.learn, None, "C-17/C-15: no learning");
    assert_eq!(e.mode(), InputMode::English);
    assert!(!e.view().composing);
}

#[test]
fn c17_set_mode_drops_composition_without_commit() {
    let mut e = fixture_engine();
    type_str(&mut e, "ni");
    e.set_mode(InputMode::English);
    assert_eq!(e.mode(), InputMode::English);
    assert!(!e.view().composing, "C-17: set_mode drops any composition");
    e.set_mode(InputMode::Chinese);
    assert!(!e.view().composing);
}

// ----------------------------------------------------------------------------- C-20

type StateFn = Box<dyn Fn() -> Engine>;

fn states() -> Vec<(&'static str, StateFn)> {
    vec![
        ("idle", Box::new(fixture_engine)),
        ("composing", Box::new(shi_engine)),
        (
            "composing-page1",
            Box::new(|| {
                let mut e = shi_engine();
                press(&mut e, Key::PageDown);
                e
            }),
        ),
        (
            "english",
            Box::new(|| {
                let mut e = fixture_engine();
                e.set_mode(InputMode::English);
                e
            }),
        ),
        (
            "partial",
            Box::new(|| {
                let mut e = fixture_engine();
                type_str(&mut e, "nihao");
                let i = index_of(&e, "你");
                e.select(i);
                e
            }),
        ),
    ]
}

fn all_keys() -> Vec<KeyEvent> {
    let mut ks = Vec::new();
    for k in [
        Key::Letter('a'),
        Key::Letter('z'),
        Key::Letter('Q'),
        Key::Digit(0),
        Key::Digit(1),
        Key::Digit(9),
        Key::Punct(','),
        Key::Punct('.'),
        Key::Punct('/'),
        Key::Punct('\''),
        Key::Punct('"'),
        Key::Punct('='),
        Key::Punct('-'),
        Key::Punct('@'),
        Key::Space,
        Key::Enter,
        Key::Escape,
        Key::Backspace,
        Key::Delete,
        Key::Tab,
        Key::Left,
        Key::Right,
        Key::Up,
        Key::Down,
        Key::PageUp,
        Key::PageDown,
        Key::Home,
        Key::End,
        Key::ShiftTap,
        Key::Other,
    ] {
        ks.push(ev(k));
        ks.push(ctrl(k));
        ks.push(alt(k));
    }
    ks
}

#[test]
fn c20_would_handle_matches_handle_key_and_changes_nothing() {
    for (name, make) in states() {
        for k in all_keys() {
            let mut e = make();
            let before = view_sig(&e.view());
            let w = e.would_handle(&k);
            assert_eq!(
                view_sig(&e.view()),
                before,
                "C-20: would_handle changes nothing ({name}, {k:?})"
            );
            let h = e.handle_key(&k).handled;
            assert_eq!(w, h, "C-20: would_handle == handle_key.handled ({name}, {k:?})");
        }
    }
}

// ----------------------------------------------------------------------------- C-21 / E-01

#[test]
fn c21_engine_config_defaults() {
    let d = EngineConfig::default();
    assert!(d.fuzzy.is_empty(), "A.2: default fuzzy is empty");
    assert!(!d.abbreviation, "A.2: default abbreviation is false");
    assert_eq!(d.page_size, 5, "A.2: default page_size is 5");
}

#[test]
fn e01_engine_new_rejects_out_of_range_page_size() {
    for ps in [0u8, 1, 2, 10, 255] {
        let r = Engine::new(config(ps, true, vec![]), empty_set());
        expect_err(r, "E-01", &format!("E-01/C-21: page_size {ps}"));
    }
    for ps in 3u8..=9 {
        must(
            Engine::new(config(ps, true, vec![]), empty_set()),
            "C-21: page_size in 3..=9 is valid",
        );
    }
}

#[test]
fn e01_set_config_failure_leaves_engine_unchanged() {
    let mut e = shi_engine();
    press(&mut e, Key::Right);
    let before = view_sig(&e.view());
    expect_err(
        e.set_config(config(2, true, vec![])),
        "E-01",
        "E-01: set_config page_size 2",
    );
    expect_err(
        e.set_config(config(10, true, vec![])),
        "E-01",
        "E-01: set_config page_size 10",
    );
    assert_eq!(view_sig(&e.view()), before, "C-21: on failure the engine is unchanged");
    assert_eq!(e.view().candidates.len(), 5);
}

#[test]
fn c21_set_config_success_applies_and_drops_composition() {
    let mut e = shi_engine();
    must(e.set_config(config(3, false, vec![])), "C-21: valid set_config");
    assert!(
        !e.view().composing,
        "C-21: success drops any composition with no commit"
    );
    type_str(&mut e, "shi");
    assert_eq!(e.view().candidates.len(), 3, "C-21: the new config applies");
}

#[test]
fn c21_duplicate_fuzzy_pairs_are_ignored() {
    let e = Engine::new(
        config(5, true, vec![FuzzyPair::ZZh, FuzzyPair::ZZh, FuzzyPair::AnAng]),
        empty_set(),
    );
    must(e, "A.2: duplicate fuzzy pairs are ignored, not an error");
}

#[test]
fn c21_empty_lexicon_set_gives_literal_candidates() {
    let mut e = engine(plain(), empty_set());
    type_str(&mut e, "nihao");
    let v = e.view();
    assert!(!v.candidates.is_empty(), "INV-03: list never empty while composing");
    assert!(
        v.candidates.iter().all(|c| c.source == SourceKind::Literal),
        "C-21: every candidate is literal"
    );
    assert_eq!(v.candidates[0].text, "nihao", "C-10: literal raw text");
    assert!(v.candidates[0].covers_all);
}

#[test]
fn c21_set_sources_applies_from_next_composition() {
    let mut e = engine(plain(), empty_set());
    type_str(&mut e, "ni");
    let before = view_sig(&e.view());
    e.set_sources(set(
        fixture_system_entries(),
        vec![],
        Some(Arc::new(fixture_converter())),
    ));
    assert_eq!(
        view_sig(&e.view()),
        before,
        "C-21: set_sources does not change the current composition"
    );
    press(&mut e, Key::Escape);
    type_str(&mut e, "ni");
    assert!(
        page_texts(&e).contains(&"你".to_string()),
        "C-21: new sources apply from the next composition"
    );
}
