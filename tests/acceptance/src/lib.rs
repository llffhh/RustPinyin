//! Shared helpers for the locked acceptance suite (design.md B.7).
//!
//! Written by the Phase 1.5 Reviewer. Read-only for the Coder.
//!
//! Conventions used by every test file:
//! - Each test function name starts with the ID it covers (`c09_…`, `e04_…`, `inv03_…`).
//! - Error IDs are read through [`ErrorId`], the single place that depends on how
//!   error values expose their design.md A.11 ID.
//! - Portable tests run on Windows and Linux; Windows-only tests are `#[cfg(windows)]`.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rpy_engine::{
    CandidateView, CompositionView, Engine, EngineConfig, FuzzyPair, Key, KeyEvent, KeyOutcome, LexEntry, LexiconSet,
    MemoryConverter, MemoryLexicon, ScriptConverter, SourceKind, Syllable,
};

pub mod sddl;
#[cfg(windows)]
pub mod win;

// ---------------------------------------------------------------------------
// Error IDs
// ---------------------------------------------------------------------------

/// Reads the design.md A.11 ID (`"E-xx"`) of an error value.
pub trait ErrorId {
    fn id(&self) -> String;
}

impl ErrorId for rpy_engine::EngineError {
    fn id(&self) -> String {
        self.code().to_string()
    }
}
impl ErrorId for rpy_dict::DictError {
    fn id(&self) -> String {
        self.code().to_string()
    }
}
impl ErrorId for rpy_core::CoreError {
    fn id(&self) -> String {
        self.code().to_string()
    }
}
impl ErrorId for rpy_core::ipc::IpcError {
    fn id(&self) -> String {
        self.code().to_string()
    }
}
#[cfg(windows)]
impl ErrorId for rpy_broker::BrokerError {
    fn id(&self) -> String {
        self.code().to_string()
    }
}

/// Unwraps `Ok` without requiring `T: Debug` or `E: Debug`.
#[track_caller]
pub fn must<T, E: ErrorId>(r: Result<T, E>, what: &str) -> T {
    match r {
        Ok(v) => v,
        Err(e) => panic!("{what}: expected Ok, got Err({})", e.id()),
    }
}

/// Asserts `Err` with the given A.11 ID and returns the error.
#[track_caller]
pub fn expect_err<T, E: ErrorId>(r: Result<T, E>, id: &str, what: &str) -> E {
    match r {
        Ok(_) => panic!("{what}: expected Err({id}), got Ok"),
        Err(e) => {
            assert_eq!(e.id(), id, "{what}: wrong error ID");
            e
        }
    }
}

/// Asserts `Err` whose ID is one of `ids`.
#[track_caller]
pub fn expect_err_in<T, E: ErrorId>(r: Result<T, E>, ids: &[&str], what: &str) -> E {
    match r {
        Ok(_) => panic!("{what}: expected Err({ids:?}), got Ok"),
        Err(e) => {
            assert!(
                ids.contains(&e.id().as_str()),
                "{what}: got {}, expected one of {ids:?}",
                e.id()
            );
            e
        }
    }
}

// ---------------------------------------------------------------------------
// Paths
// ---------------------------------------------------------------------------

pub fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures")
}

pub fn fixture(name: &str) -> PathBuf {
    fixtures_dir().join(name)
}

pub fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

/// `RPY_BIN_DIR`, default `<workspace>/target/release` (design.md B.7).
pub fn bin_dir() -> PathBuf {
    match std::env::var_os("RPY_BIN_DIR") {
        Some(p) => PathBuf::from(p),
        None => workspace_root().join("target").join("release"),
    }
}

/// Path of a workspace binary in [`bin_dir`]. Panics with a clear message if it is missing.
#[track_caller]
pub fn bin_path(name: &str) -> PathBuf {
    let file = if cfg!(windows) && !name.ends_with(".dll") {
        format!("{name}.exe")
    } else {
        name.to_string()
    };
    let p = bin_dir().join(file);
    assert!(
        p.exists(),
        "{} not found: build the workspace first (cargo build --release --workspace) or set RPY_BIN_DIR",
        p.display()
    );
    p
}

// ---------------------------------------------------------------------------
// Syllables, entries, lexicons
// ---------------------------------------------------------------------------

#[track_caller]
pub fn syl(s: &str) -> Syllable {
    Syllable::parse(s).unwrap_or_else(|| panic!("fixture syllable {s:?} must parse"))
}

pub fn syls(s: &str) -> Vec<Syllable> {
    s.split_whitespace().map(syl).collect()
}

#[track_caller]
pub fn entry(text: &str, pinyin: &str, weight: u32) -> LexEntry {
    must(LexEntry::parse(text, pinyin, weight), "LexEntry::parse fixture")
}

pub fn user_entry(text: &str, pinyin: &str, last_used: u64) -> LexEntry {
    let mut e = entry(text, pinyin, 1);
    e.last_used = Some(last_used);
    e
}

pub fn entries(rows: &[(&str, &str, u32)]) -> Vec<LexEntry> {
    rows.iter().map(|(t, p, w)| entry(t, p, *w)).collect()
}

/// Reads `fixtures/lexicon_system.tsv`.
pub fn fixture_system_entries() -> Vec<LexEntry> {
    read_tsv_lexicon(&fixture("lexicon_system.tsv"))
}

pub fn read_tsv_lexicon(path: &Path) -> Vec<LexEntry> {
    let text = std::fs::read_to_string(path).expect("read lexicon fixture");
    text.lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|l| {
            let cols: Vec<&str> = l.split('\t').collect();
            entry(cols[0], cols[1], cols[2].parse().expect("weight"))
        })
        .collect()
}

pub fn read_opencc(path: &Path) -> Vec<(String, Vec<String>)> {
    let text = std::fs::read_to_string(path).expect("read opencc fixture");
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let (k, v) = l.split_once('\t').expect("tab");
            (k.to_string(), v.split(' ').map(|s| s.to_string()).collect())
        })
        .collect()
}

/// Fixture converter (first values of the OpenCC excerpts) as a `MemoryConverter`.
pub fn fixture_converter() -> MemoryConverter {
    let phrases = read_opencc(&fixture("opencc_STPhrases.txt"))
        .into_iter()
        .map(|(k, v)| (k, v[0].clone()))
        .collect();
    let chars = read_opencc(&fixture("opencc_STCharacters.txt"))
        .into_iter()
        .map(|(k, v)| (k.chars().next().unwrap(), v[0].chars().next().unwrap()))
        .collect();
    MemoryConverter::new(phrases, chars)
}

pub fn set(system: Vec<LexEntry>, user: Vec<LexEntry>, converter: Option<Arc<dyn ScriptConverter>>) -> LexiconSet {
    LexiconSet {
        system: if system.is_empty() {
            None
        } else {
            Some(Arc::new(MemoryLexicon::new(SourceKind::System, system)))
        },
        user: if user.is_empty() {
            None
        } else {
            Some(Arc::new(MemoryLexicon::new(SourceKind::User, user)))
        },
        converter,
    }
}

pub fn empty_set() -> LexiconSet {
    LexiconSet {
        system: None,
        user: None,
        converter: None,
    }
}

pub fn config(page_size: u8, abbreviation: bool, fuzzy: Vec<FuzzyPair>) -> EngineConfig {
    EngineConfig {
        fuzzy,
        abbreviation,
        page_size,
    }
}

/// Page size 5, abbreviation off, no fuzzy pairs: the plain configuration most tests use.
pub fn plain() -> EngineConfig {
    config(5, false, vec![])
}

#[track_caller]
pub fn engine(cfg: EngineConfig, sources: LexiconSet) -> Engine {
    must(Engine::new(cfg, sources), "Engine::new")
}

/// Engine on the fixture system lexicon and fixture converter, plain config.
pub fn fixture_engine() -> Engine {
    engine(
        plain(),
        set(fixture_system_entries(), vec![], Some(Arc::new(fixture_converter()))),
    )
}

// ---------------------------------------------------------------------------
// Keys
// ---------------------------------------------------------------------------

pub fn ev(key: Key) -> KeyEvent {
    KeyEvent {
        key,
        shift: false,
        ctrl: false,
        alt: false,
    }
}

pub fn ctrl(key: Key) -> KeyEvent {
    KeyEvent {
        key,
        shift: false,
        ctrl: true,
        alt: false,
    }
}

pub fn alt(key: Key) -> KeyEvent {
    KeyEvent {
        key,
        shift: false,
        ctrl: false,
        alt: true,
    }
}

/// Maps one typed char to a key event: a-z and A-Z are letters, digits are digits,
/// space is Space, everything else is punctuation.
pub fn char_key(c: char) -> KeyEvent {
    let key = match c {
        'a'..='z' | 'A'..='Z' => Key::Letter(c),
        '0'..='9' => Key::Digit(c as u8 - b'0'),
        ' ' => Key::Space,
        _ => Key::Punct(c),
    };
    KeyEvent {
        key,
        shift: c.is_ascii_uppercase(),
        ctrl: false,
        alt: false,
    }
}

/// Types `s` key by key and returns every outcome.
pub fn type_str(e: &mut Engine, s: &str) -> Vec<KeyOutcome> {
    s.chars().map(|c| e.handle_key(&char_key(c))).collect()
}

pub fn press(e: &mut Engine, key: Key) -> KeyOutcome {
    e.handle_key(&ev(key))
}

// ---------------------------------------------------------------------------
// Views
// ---------------------------------------------------------------------------

pub fn texts(v: &CompositionView) -> Vec<String> {
    v.candidates.iter().map(|c| c.text.clone()).collect()
}

pub fn page_texts(e: &Engine) -> Vec<String> {
    texts(&e.view())
}

/// Index on the current page of the candidate whose displayed text is `text`.
#[track_caller]
pub fn index_of(e: &Engine, text: &str) -> usize {
    let v = e.view();
    v.candidates
        .iter()
        .position(|c| c.text == text)
        .unwrap_or_else(|| panic!("candidate {text:?} not on the current page: {:?}", texts(&v)))
}

/// Collects every candidate across all pages (pages forward to the end, then back to page 0).
pub fn all_candidates(e: &mut Engine) -> Vec<CandidateView> {
    let mut out = Vec::new();
    let mut guard = 0;
    loop {
        let v = e.view();
        out.extend(v.candidates.iter().cloned());
        if !v.has_next_page || guard > 10_000 {
            break;
        }
        e.page(true);
        guard += 1;
    }
    for _ in 0..=guard {
        if !e.view().has_prev_page {
            break;
        }
        e.page(false);
    }
    out
}

pub fn all_texts(e: &mut Engine) -> Vec<String> {
    all_candidates(e).into_iter().map(|c| c.text).collect()
}

pub fn source_name(s: SourceKind) -> &'static str {
    match s {
        SourceKind::System => "System",
        SourceKind::User => "User",
        SourceKind::Sentence => "Sentence",
        SourceKind::Literal => "Literal",
    }
}

/// A full, comparable signature of a view (used by the determinism and no-side-effect properties).
pub fn view_sig(v: &CompositionView) -> String {
    let mut s = format!(
        "composing={} inline={:?} hl={} page={} prev={} next={} [",
        v.composing, v.inline_text, v.highlighted, v.page, v.has_prev_page, v.has_next_page
    );
    for c in &v.candidates {
        s.push_str(&format!(
            "({:?},{:?},{},{})",
            c.text,
            c.label,
            source_name(c.source),
            c.covers_all
        ));
    }
    s.push(']');
    s
}

pub fn outcome_sig(o: &KeyOutcome) -> String {
    let rec = |r: &Option<rpy_engine::LearnRecord>| {
        r.as_ref().map(|r| {
            format!(
                "{:?}/{}",
                r.text,
                r.syllables.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(" ")
            )
        })
    };
    format!(
        "handled={} commit={:?} learn={:?} forget={:?} changed={}",
        o.handled,
        o.commit,
        rec(&o.learn),
        rec(&o.forget),
        o.changed
    )
}

/// Raw (non-converted) part of `inline_text`: the ASCII suffix after the selected prefix.
pub fn raw_suffix_len(v: &CompositionView) -> usize {
    v.inline_text.chars().rev().take_while(|c| c.is_ascii()).count()
}

// ---------------------------------------------------------------------------
// Misc
// ---------------------------------------------------------------------------

/// A unique, printable suffix for temp names and pipe names.
pub fn unique_suffix() -> String {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    format!("{}-{}-{}", std::process::id(), nanos, N.fetch_add(1, Ordering::SeqCst))
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

/// Every regular file (recursively) under `dir`.
pub fn files_under(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                out.extend(files_under(&p));
            } else {
                out.push(p);
            }
        }
    }
    out
}

/// Number of directory entries directly inside `dir` (0 if it does not exist).
pub fn count_entries(dir: &Path) -> usize {
    std::fs::read_dir(dir).map(|rd| rd.count()).unwrap_or(0)
}
