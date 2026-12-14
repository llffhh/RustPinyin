//! Acceptance property tests for the engine invariants.
//! Covers INV-01, INV-02, INV-03, INV-04, INV-05, INV-06, INV-07, INV-18 and C-23. Portable.

use std::collections::HashSet;
use std::sync::Arc;

use proptest::prelude::*;
use rpy_acceptance::*;
use rpy_engine::{Engine, EngineConfig, FuzzyPair, InputMode, Key, KeyEvent, LexiconSet, Script, ScriptConverter};

#[derive(Debug, Clone)]
enum Op {
    Key(KeyEvent),
    Script(Script),
    Mode(InputMode),
    Select(usize),
    Page(bool),
    Config(u8, bool, Vec<FuzzyPair>),
    Learning(bool),
    Sources(u8),
    Reset,
}

const PAIRS: [FuzzyPair; 11] = [
    FuzzyPair::ZZh,
    FuzzyPair::CCh,
    FuzzyPair::SSh,
    FuzzyPair::LN,
    FuzzyPair::FH,
    FuzzyPair::RL,
    FuzzyPair::AnAng,
    FuzzyPair::EnEng,
    FuzzyPair::InIng,
    FuzzyPair::IanIang,
    FuzzyPair::UanUang,
];

fn key_strategy() -> impl Strategy<Value = KeyEvent> {
    let base = prop_oneof![
        8 => prop::char::range('a', 'z').prop_map(Key::Letter),
        1 => prop::char::range('A', 'Z').prop_map(Key::Letter),
        2 => (0u8..10).prop_map(Key::Digit),
        2 => prop::sample::select(vec![',', '.', '/', '\'', '"', '=', '-', '@', '\\', '^', '?', '(', ')']).prop_map(Key::Punct),
        3 => prop::sample::select(vec![
            Key::Space, Key::Enter, Key::Escape, Key::Backspace, Key::Delete, Key::Tab, Key::Left, Key::Right,
            Key::Up, Key::Down, Key::PageUp, Key::PageDown, Key::Home, Key::End, Key::ShiftTap, Key::Other,
        ]),
    ];
    (
        base,
        prop::bool::weighted(0.05),
        prop::bool::weighted(0.05),
        prop::bool::weighted(0.05),
    )
        .prop_map(|(key, shift, ctrl, alt)| KeyEvent { key, shift, ctrl, alt })
}

fn op_strategy() -> impl Strategy<Value = Op> {
    prop_oneof![
        30 => key_strategy().prop_map(Op::Key),
        1 => prop::sample::select(vec![Script::Simplified, Script::Traditional]).prop_map(Op::Script),
        1 => prop::sample::select(vec![InputMode::Chinese, InputMode::English]).prop_map(Op::Mode),
        2 => (0usize..10).prop_map(Op::Select),
        1 => any::<bool>().prop_map(Op::Page),
        1 => (3u8..=9, any::<bool>(), prop::sample::subsequence(PAIRS.to_vec(), 0..4)).prop_map(|(p, a, f)| Op::Config(p, a, f)),
        1 => any::<bool>().prop_map(Op::Learning),
        1 => (0u8..3).prop_map(Op::Sources),
        1 => Just(Op::Reset),
    ]
}

fn sources(n: u8) -> LexiconSet {
    let conv: Option<Arc<dyn ScriptConverter>> = Some(Arc::new(fixture_converter()));
    match n {
        0 => set(fixture_system_entries(), vec![], conv),
        1 => empty_set(),
        _ => set(
            fixture_system_entries(),
            vec![user_entry("泥", "ni", 7), user_entry("頭髮", "tou fa", 9)],
            conv,
        ),
    }
}

struct Tracker {
    page_size: usize,
    learning: bool,
}

/// Applies one op, checking INV-02/03/04/05/06 along the way. Returns a signature of the outcome.
fn apply(e: &mut Engine, t: &mut Tracker, op: &Op) -> Result<String, TestCaseError> {
    let out = match op {
        Op::Key(k) => {
            let before = view_sig(&e.view());
            let w = e.would_handle(k);
            prop_assert_eq!(view_sig(&e.view()), before, "INV-02: would_handle has no side effects");
            let o = e.handle_key(k);
            prop_assert_eq!(w, o.handled, "INV-02: would_handle agrees with handle_key for {:?}", k);
            if k.key == Key::Escape && o.handled {
                prop_assert!(!e.view().composing, "INV-05: idle after Escape");
            }
            Some(o)
        }
        Op::Script(s) => {
            e.set_script(*s);
            None
        }
        Op::Mode(m) => {
            e.set_mode(*m);
            None
        }
        Op::Select(i) => Some(e.select(*i)),
        Op::Page(f) => Some(e.page(*f)),
        Op::Config(p, a, f) => {
            let r = e.set_config(EngineConfig {
                fuzzy: f.clone(),
                abbreviation: *a,
                page_size: *p,
            });
            prop_assert!(r.is_ok(), "C-21: valid config accepted");
            t.page_size = *p as usize;
            None
        }
        Op::Learning(b) => {
            e.set_learning(*b);
            t.learning = *b;
            None
        }
        Op::Sources(n) => {
            e.set_sources(sources(*n));
            None
        }
        Op::Reset => {
            e.reset();
            prop_assert!(!e.view().composing, "reset ends the composition");
            None
        }
    };
    if let Some(o) = &out {
        if o.commit.is_some() {
            prop_assert!(!e.view().composing, "INV-05: idle after commit");
        }
        if !t.learning {
            prop_assert!(o.learn.is_none(), "INV-06: no learning when disabled");
        }
    }
    let v = e.view();
    prop_assert!(
        v.candidates.len() <= t.page_size,
        "INV-03: candidates.len() <= page_size"
    );
    for (i, c) in v.candidates.iter().enumerate() {
        prop_assert_eq!(c.label.clone(), (i + 1).to_string(), "INV-03: labels are 1..=len");
    }
    if !v.candidates.is_empty() {
        prop_assert!(v.highlighted < v.candidates.len(), "INV-03: highlighted < len");
    }
    if v.composing {
        prop_assert!(!v.candidates.is_empty(), "INV-03: list never empty while composing");
    }
    let raw = v.inline_text.chars().filter(|c| c.is_ascii()).count();
    prop_assert!(raw <= 64, "INV-04/C-08: raw input never exceeds 64 chars (got {})", raw);
    Ok(out.map(|o| outcome_sig(&o)).unwrap_or_default() + &view_sig(&v))
}

fn new_engine() -> (Engine, Tracker) {
    (
        engine(plain(), sources(0)),
        Tracker {
            page_size: 5,
            learning: false,
        },
    )
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 64, max_shrink_iters: 2000, failure_persistence: None, .. ProptestConfig::default() })]

    /// INV-04 / C-23: no sequence of up to 1,000 operations panics; INV-02, INV-03, INV-05, INV-06 hold throughout.
    #[test]
    fn inv04_c23_total_engine(ops in prop::collection::vec(op_strategy(), 0..1000)) {
        let (mut e, mut t) = new_engine();
        for op in &ops {
            apply(&mut e, &mut t, op)?;
        }
        // INV-03: no displayed text appears twice across all pages.
        if e.view().composing {
            let all = all_texts(&mut e);
            let uniq: HashSet<_> = all.iter().collect();
            prop_assert_eq!(uniq.len(), all.len(), "INV-03: duplicate displayed text across pages: {:?}", all);
        }
    }

    /// INV-01: the same config, sources, script, overlay and key sequence give the same outcomes and views.
    #[test]
    fn inv01_determinism(ops in prop::collection::vec(op_strategy(), 0..300)) {
        let (mut a, mut ta) = new_engine();
        let (mut b, mut tb) = new_engine();
        for op in &ops {
            let sa = apply(&mut a, &mut ta, op)?;
            let sb = apply(&mut b, &mut tb, op)?;
            prop_assert_eq!(sa, sb, "INV-01: outcomes differ after {:?}", op);
        }
    }

    /// INV-02: would_handle agrees with handle_key in every state reached by keys alone.
    #[test]
    fn inv02_would_handle_agrees(keys in prop::collection::vec(key_strategy(), 0..200), learning in any::<bool>()) {
        let (mut e, mut t) = new_engine();
        e.set_learning(learning);
        t.learning = learning;
        for k in &keys {
            apply(&mut e, &mut t, &Op::Key(*k))?;
        }
    }

    /// INV-06: with learning off, `learn` is always None.
    #[test]
    fn inv06_no_learning_when_disabled(ops in prop::collection::vec(op_strategy(), 0..300)) {
        let (mut e, mut t) = new_engine();
        for op in ops.iter().filter(|o| !matches!(o, Op::Learning(_))) {
            apply(&mut e, &mut t, op)?;
        }
    }

    /// INV-07 and INV-18: committing X for input I by selection, with learning on, makes X candidate #1
    /// for I in either script; the commit equals the concatenated displayed selections; the learn record
    /// holds the Simplified source text.
    #[test]
    fn inv07_inv18_just_learned_goes_first(
        input in prop::sample::select(vec!["ni", "nihao", "shi", "fazhan", "zhongguo", "beijing", "toufa", "shijie"]),
        picks in prop::collection::vec(0usize..5, 1..6),
        commit_script in prop::sample::select(vec![Script::Simplified, Script::Traditional]),
        retype_script in prop::sample::select(vec![Script::Simplified, Script::Traditional]),
    ) {
        let conv = fixture_converter();
        let (mut e, _) = new_engine();
        e.set_learning(true);
        e.set_script(commit_script);
        type_str(&mut e, input);
        let mut shown = String::new();
        let mut pieces: Vec<String> = Vec::new();
        let mut commit = None;
        let mut learn = None;
        for p in picks.iter().chain(std::iter::repeat_n(&0, 20)) {
            let v = e.view();
            prop_assert!(!v.candidates.is_empty());
            let i = p % v.candidates.len();
            shown.push_str(&v.candidates[i].text);
            pieces.push(v.candidates[i].text.clone());
            let o = e.select(i);
            if o.commit.is_some() {
                commit = o.commit;
                learn = o.learn;
                break;
            }
        }
        let commit = commit.expect("selection eventually commits");
        prop_assert_eq!(&commit, &shown, "INV-18: commit equals the concatenation of the selected displayed texts");
        let learn = learn.expect("C-15: a selection commit of lexicon words learns");
        // C-14: the learn text is the concatenated Simplified texts of the selected candidates.
        // C-19: each selected candidate was displayed as to_traditional(its own Simplified text), so
        // the check is per selected segment, not to_traditional(learn.text) as a whole (a phrase that
        // spans a segment boundary, such as 头|发 -> 頭發, converts differently as one run: 頭髮).
        // The fixture converter maps every key to a value of the same length, so the Simplified text
        // of segment k is the slice of learn.text with the same char span as the displayed piece k.
        let simplified: Vec<char> = learn.text.chars().collect();
        let total: usize = pieces.iter().map(|p| p.chars().count()).sum();
        prop_assert_eq!(simplified.len(), total, "INV-18/C-14: learn text spans exactly the selected segments");
        let mut at = 0;
        for piece in &pieces {
            let n = piece.chars().count();
            let source: String = simplified[at..at + n].iter().collect();
            at += n;
            let displayed = match commit_script {
                Script::Simplified => source.clone(),
                Script::Traditional => conv.to_traditional(&source),
            };
            prop_assert_eq!(
                &displayed,
                piece,
                "INV-18/C-14/C-19: learn text is the Simplified source of each selected segment ({:?})",
                &source
            );
        }
        e.set_script(retype_script);
        type_str(&mut e, input);
        let want = match retype_script {
            Script::Simplified => learn.text.clone(),
            Script::Traditional => conv.to_traditional(&learn.text),
        };
        prop_assert_eq!(&e.view().candidates[0].text, &want, "INV-07: just learned goes first, in either script");
    }
}

#[test]
fn inv07_example() {
    let (mut e, _) = new_engine();
    e.set_learning(true);
    type_str(&mut e, "shi");
    while !page_texts(&e).contains(&"室".to_string()) {
        assert!(e.view().has_next_page, "fixture: 室 is a candidate for shi");
        e.page(true);
    }
    let o = e.select(index_of(&e, "室"));
    assert_eq!(o.commit.as_deref(), Some("室"));
    type_str(&mut e, "shi");
    assert_eq!(e.view().candidates[0].text, "室", "INV-07");
}
