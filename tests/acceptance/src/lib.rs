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
    MemoryConverter, MemoryLexicon, ScriptConverter, SimplifiedConverter, SourceKind, Syllable,
};

pub mod counting;
pub mod real;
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
    set2(system, user, converter, None)
}

/// A `LexiconSet` with both converters (design.md revision 5: `simplifier` is Traditional to Simplified, `t2s`).
pub fn set2(
    system: Vec<LexEntry>,
    user: Vec<LexEntry>,
    converter: Option<Arc<dyn ScriptConverter>>,
    simplifier: Option<Arc<dyn SimplifiedConverter>>,
) -> LexiconSet {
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
        simplifier,
    }
}

pub fn empty_set() -> LexiconSet {
    LexiconSet {
        system: None,
        user: None,
        converter: None,
        simplifier: None,
    }
}

/// Reads `fixtures/lexicon_traditional.tsv` (Traditional source text, design.md revision 5).
pub fn fixture_traditional_entries() -> Vec<LexEntry> {
    read_tsv_lexicon(&fixture("lexicon_traditional.tsv"))
}

/// Fixture Traditional-to-Simplified converter (first values of the OpenCC `TS*` excerpts) as a `MemoryConverter`.
pub fn t2s_fixture_converter() -> MemoryConverter {
    let phrases = read_opencc(&fixture("opencc_TSPhrases.txt"))
        .into_iter()
        .map(|(k, v)| (k, v[0].clone()))
        .collect();
    let chars = read_opencc(&fixture("opencc_TSCharacters.txt"))
        .into_iter()
        .map(|(k, v)| (k.chars().next().unwrap(), v[0].chars().next().unwrap()))
        .collect();
    MemoryConverter::new(phrases, chars)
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

/// Resets the engine, types `input` and returns the displayed text of candidate #1 (empty if there is none).
pub fn first_candidate(e: &mut Engine, input: &str) -> String {
    e.reset();
    type_str(e, input);
    e.view().candidates.first().map(|c| c.text.clone()).unwrap_or_default()
}

/// Resets the engine, types `input` and returns every displayed candidate text across all pages.
pub fn all_texts_for(e: &mut Engine, input: &str) -> Vec<String> {
    e.reset();
    type_str(e, input);
    all_texts(e)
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

/// Lowercase hex SHA-256 of `data` (FIPS 180-4), for the C-99 checksum check without a new dependency.
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98,
        0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786,
        0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8,
        0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
        0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819,
        0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a,
        0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for block in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([block[4 * i], block[4 * i + 1], block[4 * i + 2], block[4 * i + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *x = x.wrapping_add(y);
        }
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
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
