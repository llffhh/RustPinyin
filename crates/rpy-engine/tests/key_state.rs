//! Unit tests for the engine's key state machine (C-07 to C-17, C-20) and the punctuation table (C-16). They use only
//! the public API and in-memory lexicons, so they run on every platform (INV-17).

use std::sync::Arc;

use rpy_engine::{
    Engine, EngineConfig, EngineError, InputMode, Key, KeyEvent, LexEntry, LexiconSet,
    LexiconSource, MemoryConverter, MemoryLexicon, Script, ScriptConverter, SourceKind,
    chinese_punctuation,
};

fn entry(text: &str, pinyin: &str, weight: u32) -> LexEntry {
    LexEntry::parse(text, pinyin, weight).expect("a valid test entry")
}

fn sources() -> LexiconSet {
    let lexicon: Arc<dyn LexiconSource> = Arc::new(MemoryLexicon::new(
        SourceKind::System,
        vec![
            entry("你好", "ni hao", 100),
            entry("你", "ni", 90),
            entry("拟", "ni", 80),
            entry("泥", "ni", 70),
            entry("尼", "ni", 65),
            entry("逆", "ni", 50),
            entry("腻", "ni", 40),
            entry("好", "hao", 60),
            entry("头发", "tou fa", 50),
        ],
    ));
    let converter: Arc<dyn ScriptConverter> = Arc::new(MemoryConverter::new(
        vec![("你好".to_string(), "妳好".to_string())],
        vec![('你', '妳'), ('头', '頭'), ('发', '發')],
    ));
    LexiconSet {
        system: Some(lexicon),
        user: None,
        converter: Some(converter),
        simplifier: None,
    }
}

fn engine() -> Engine {
    Engine::new(EngineConfig::default(), sources()).expect("default config is valid")
}

fn key(k: Key) -> KeyEvent {
    KeyEvent {
        key: k,
        shift: false,
        ctrl: false,
        alt: false,
    }
}

fn letter(c: char) -> KeyEvent {
    key(Key::Letter(c))
}

fn punct(c: char) -> KeyEvent {
    key(Key::Punct(c))
}

fn type_text(e: &mut Engine, text: &str) {
    for c in text.chars() {
        e.handle_key(&letter(c));
    }
}

// ----------------------------------------------------------------------------- starting and editing (C-07, C-08)

#[test]
fn a_lowercase_letter_starts_a_composition_in_chinese_mode() {
    let mut e = engine();
    let out = e.handle_key(&letter('n'));
    assert!(out.handled);
    let view = e.view();
    assert!(view.composing);
    assert_eq!(view.inline_text, "n");
}

#[test]
fn an_uppercase_letter_is_not_handled_while_idle() {
    let mut e = engine();
    assert!(!e.handle_key(&letter('N')).handled);
    assert!(!e.view().composing);
}

#[test]
fn a_letter_with_ctrl_or_alt_is_not_handled_while_idle() {
    let mut e = engine();
    let ctrl = KeyEvent {
        key: Key::Letter('n'),
        shift: false,
        ctrl: true,
        alt: false,
    };
    let alt = KeyEvent {
        key: Key::Letter('n'),
        shift: false,
        ctrl: false,
        alt: true,
    };
    assert!(!e.handle_key(&ctrl).handled);
    assert!(!e.handle_key(&alt).handled);
}

#[test]
fn english_mode_handles_no_letters() {
    let mut e = engine();
    e.set_mode(InputMode::English);
    assert!(!e.handle_key(&letter('n')).handled);
    assert!(!e.would_handle(&letter('n')));
}

#[test]
fn backspace_removes_the_last_char_and_ends_an_empty_composition() {
    let mut e = engine();
    type_text(&mut e, "ni");
    e.handle_key(&key(Key::Backspace));
    assert_eq!(e.view().inline_text, "n");
    assert!(e.view().composing);
    e.handle_key(&key(Key::Backspace));
    assert!(!e.view().composing);
}

#[test]
fn escape_ends_the_composition_and_commits_nothing() {
    let mut e = engine();
    type_text(&mut e, "ni");
    let out = e.handle_key(&key(Key::Escape));
    assert!(out.handled);
    assert_eq!(out.commit, None);
    assert!(!e.view().composing);
}

// ----------------------------------------------------------------------------- selection and commit (C-13, C-14)

#[test]
fn space_commits_the_highlighted_whole_input_candidate() {
    let mut e = engine();
    type_text(&mut e, "nihao");
    let out = e.handle_key(&key(Key::Space));
    assert_eq!(out.commit.as_deref(), Some("你好"));
    assert!(!e.view().composing);
}

#[test]
fn a_digit_selects_the_candidate_with_that_label() {
    let mut e = engine();
    type_text(&mut e, "ni");
    let labels: Vec<String> = e
        .view()
        .candidates
        .iter()
        .map(|c| c.label.clone())
        .collect();
    assert_eq!(labels.first().map(String::as_str), Some("1"));
    let out = e.handle_key(&key(Key::Digit(1)));
    assert!(out.handled);
    assert!(out.commit.is_some());
}

#[test]
fn a_digit_beyond_the_page_is_handled_and_changes_nothing() {
    let mut e = engine();
    type_text(&mut e, "ni");
    let before = e.view().candidates.len();
    let out = e.handle_key(&key(Key::Digit(9)));
    assert!(out.handled);
    assert_eq!(out.commit, None);
    assert!(e.view().composing);
    assert_eq!(e.view().candidates.len(), before);
}

#[test]
fn enter_commits_the_inline_text_as_typed_without_learning() {
    let mut e = engine();
    e.set_learning(true);
    type_text(&mut e, "ni");
    let out = e.handle_key(&key(Key::Enter));
    assert_eq!(out.commit.as_deref(), Some("ni"));
    assert_eq!(out.learn, None);
}

#[test]
fn tab_home_end_and_delete_are_handled_and_do_nothing() {
    let mut e = engine();
    type_text(&mut e, "ni");
    for k in [Key::Tab, Key::Home, Key::End, Key::Delete] {
        let out = e.handle_key(&key(k));
        assert!(out.handled);
        assert_eq!(out.commit, None);
    }
    assert_eq!(e.view().inline_text, "ni");
}

#[test]
fn right_and_left_move_the_highlight_within_the_page() {
    let mut e = engine();
    type_text(&mut e, "ni");
    let start = e.view().highlighted;
    e.handle_key(&key(Key::Right));
    assert_ne!(e.view().highlighted, start);
    e.handle_key(&key(Key::Left));
    assert_eq!(e.view().highlighted, start);
}

#[test]
fn partial_selection_consumes_the_covered_input_and_keeps_composing() {
    let mut e = engine();
    type_text(&mut e, "nihao");
    // Candidate 2 for "nihao" covers only part of the input, so the composition continues.
    let partial = e
        .view()
        .candidates
        .iter()
        .position(|c| !c.covers_all)
        .expect("a partial candidate exists");
    let out = e.handle_key(&key(Key::Digit(partial as u8 + 1)));
    assert_eq!(out.commit, None);
    assert!(e.view().composing);
}

// ----------------------------------------------------------------------------- paging (C-12)

#[test]
fn page_keys_move_between_pages_and_stop_at_the_ends() {
    let config = EngineConfig {
        page_size: 3,
        ..EngineConfig::default()
    };
    let mut e = Engine::new(config, sources()).expect("valid config");
    type_text(&mut e, "ni");
    assert_eq!(e.view().page, 0);
    assert!(!e.view().has_prev_page);
    assert!(e.view().has_next_page);
    e.handle_key(&key(Key::PageDown));
    assert_eq!(e.view().page, 1);
    assert!(e.view().has_prev_page);
    for _ in 0..5 {
        e.handle_key(&key(Key::PageDown));
    }
    let last = e.view().page;
    assert!(!e.view().has_next_page, "the last page has no next page");
    e.handle_key(&key(Key::PageDown));
    assert_eq!(
        e.view().page,
        last,
        "paging past the last page does nothing"
    );
    for _ in 0..5 {
        e.handle_key(&key(Key::PageUp));
    }
    assert_eq!(e.view().page, 0, "paging past the first page does nothing");
    assert!(!e.view().has_prev_page);
}

// ----------------------------------------------------------------------------- mode and shift tap (C-17)

#[test]
fn shift_tap_commits_the_inline_text_then_switches_mode() {
    let mut e = engine();
    type_text(&mut e, "ni");
    let out = e.handle_key(&key(Key::ShiftTap));
    assert_eq!(out.commit.as_deref(), Some("ni"));
    assert_eq!(out.learn, None);
    assert_eq!(e.mode(), InputMode::English);
    e.handle_key(&key(Key::ShiftTap));
    assert_eq!(e.mode(), InputMode::Chinese);
}

#[test]
fn set_mode_drops_a_composition_without_committing() {
    let mut e = engine();
    type_text(&mut e, "ni");
    e.set_mode(InputMode::English);
    assert!(!e.view().composing);
    assert_eq!(e.mode(), InputMode::English);
}

// ----------------------------------------------------------------------------- punctuation (C-16)

#[test]
fn punctuation_in_chinese_mode_commits_the_chinese_mark() {
    let mut e = engine();
    let out = e.handle_key(&punct(','));
    assert!(out.handled);
    assert_eq!(out.commit.as_deref(), Some("，"));
    assert_eq!(e.handle_key(&punct('?')).commit.as_deref(), Some("？"));
    assert_eq!(e.handle_key(&punct('(')).commit.as_deref(), Some("（"));
}

#[test]
fn double_quotes_alternate_starting_with_the_opening_mark() {
    let mut e = engine();
    assert_eq!(e.handle_key(&punct('"')).commit.as_deref(), Some("“"));
    assert_eq!(e.handle_key(&punct('"')).commit.as_deref(), Some("”"));
    assert_eq!(e.handle_key(&punct('"')).commit.as_deref(), Some("“"));
}

#[test]
fn single_quotes_alternate_starting_with_the_opening_mark() {
    let mut e = engine();
    assert_eq!(e.handle_key(&punct('\'')).commit.as_deref(), Some("‘"));
    assert_eq!(e.handle_key(&punct('\'')).commit.as_deref(), Some("’"));
}

#[test]
fn punctuation_in_english_mode_is_not_handled() {
    let mut e = engine();
    e.set_mode(InputMode::English);
    assert!(!e.handle_key(&punct(',')).handled);
    assert!(!e.would_handle(&punct(',')));
}

#[test]
fn punctuation_while_composing_commits_the_highlight_then_the_mark() {
    let mut e = engine();
    type_text(&mut e, "ni");
    let out = e.handle_key(&punct(','));
    assert_eq!(out.commit.as_deref(), Some("你，"));
    assert!(!e.view().composing);
}

#[test]
fn the_punctuation_table_covers_c16_and_leaves_the_control_keys_out() {
    assert_eq!(chinese_punctuation(','), Some("，"));
    assert_eq!(chinese_punctuation('.'), Some("。"));
    assert_eq!(chinese_punctuation('^'), Some("……"));
    assert_eq!(chinese_punctuation('_'), Some("——"));
    assert_eq!(chinese_punctuation('$'), Some("￥"));
    assert_eq!(chinese_punctuation('~'), Some("～"));
    assert_eq!(chinese_punctuation('`'), Some("·"));
    assert_eq!(chinese_punctuation('\\'), Some("、"));
    // Quotes alternate in the engine (not in the table); while composing, . / ' are used for paging and separators.
    assert_eq!(chinese_punctuation('"'), None);
    assert_eq!(chinese_punctuation('\''), None);
    assert_eq!(chinese_punctuation('/'), None);
    assert_eq!(chinese_punctuation('-'), None);
    assert_eq!(chinese_punctuation('='), None);
    assert_eq!(chinese_punctuation('a'), None);
}

#[test]
fn period_and_slash_page_while_composing_and_period_commits_when_idle() {
    let config = EngineConfig {
        page_size: 3,
        ..EngineConfig::default()
    };
    let mut e = Engine::new(config, sources()).expect("valid config");
    assert_eq!(e.handle_key(&punct('.')).commit.as_deref(), Some("。"));
    type_text(&mut e, "ni");
    assert_eq!(e.view().page, 0);
    let next = e.handle_key(&punct('/'));
    assert!(next.handled && next.commit.is_none());
    assert_eq!(e.view().page, 1);
    let prev = e.handle_key(&punct('.'));
    assert!(prev.handled && prev.commit.is_none());
    assert_eq!(e.view().page, 0);
    assert!(!e.handle_key(&punct('-')).handled);
    assert!(!e.handle_key(&punct('=')).handled);
}

// ----------------------------------------------------------------------------- script (C-18, C-19)

#[test]
fn traditional_script_re_renders_candidates_without_ending_the_composition() {
    let mut e = engine();
    type_text(&mut e, "nihao");
    let before = e.view();
    assert_eq!(before.candidates[0].text, "你好");
    e.set_script(Script::Traditional);
    let after = e.view();
    assert!(after.composing);
    assert_eq!(after.candidates[0].text, "妳好");
    assert_eq!(after.highlighted, before.highlighted);
    assert_eq!(after.page, before.page);
}

// ----------------------------------------------------------------------------- learning (C-15, INV-06)

#[test]
fn a_selection_with_learning_on_produces_a_simplified_learn_record() {
    let mut e = engine();
    e.set_learning(true);
    type_text(&mut e, "nihao");
    let out = e.handle_key(&key(Key::Space));
    let learn = out.learn.expect("learning is on");
    assert_eq!(learn.text, "你好");
    assert_eq!(learn.syllables.len(), 2);
}

#[test]
fn with_learning_off_nothing_is_learned() {
    let mut e = engine();
    type_text(&mut e, "nihao");
    assert_eq!(e.handle_key(&key(Key::Space)).learn, None);
}

#[test]
fn ctrl_delete_on_a_system_candidate_forgets_nothing() {
    let mut e = engine();
    type_text(&mut e, "ni");
    let ctrl_delete = KeyEvent {
        key: Key::Delete,
        shift: false,
        ctrl: true,
        alt: false,
    };
    let out = e.handle_key(&ctrl_delete);
    assert_eq!(out.forget, None);
}

// ----------------------------------------------------------------------------- would_handle (C-20, INV-02)

#[test]
fn would_handle_agrees_with_handle_key_in_each_state() {
    let probes = [
        letter('n'),
        letter('N'),
        punct(','),
        punct('"'),
        key(Key::Space),
        key(Key::Digit(1)),
        key(Key::Escape),
        key(Key::ShiftTap),
        key(Key::PageDown),
    ];
    let mut e = engine();
    for step in ["", "n", "ni"] {
        for probe in &probes {
            let predicted = e.would_handle(probe);
            let actual = e.handle_key(probe).handled;
            assert_eq!(predicted, actual, "state {step:?}, key {:?}", probe.key);
            e.reset();
            type_text(&mut e, step);
        }
    }
}

// ----------------------------------------------------------------------------- configuration (C-21, E-01)

#[test]
fn an_invalid_config_is_rejected_and_the_engine_is_unchanged() {
    let mut e = engine();
    type_text(&mut e, "ni");
    let bad = EngineConfig {
        page_size: 2,
        ..EngineConfig::default()
    };
    let err = e.set_config(bad).expect_err("page_size 2 is out of range");
    assert_eq!(err.code(), "E-01");
    assert!(
        e.view().composing,
        "a rejected config keeps the composition"
    );
}

#[test]
fn engine_new_fails_only_with_e01() {
    let bad = EngineConfig {
        page_size: 10,
        ..EngineConfig::default()
    };
    let result: Result<Engine, EngineError> = Engine::new(bad, sources());
    assert_eq!(result.err().map(|e| e.code()), Some("E-01"));
}
