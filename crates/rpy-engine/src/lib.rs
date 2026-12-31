//! `rpy-engine` — pure Rust input engine (design.md A.2).
//!
//! The public surface follows the Phase 1.5 stubs exactly (design.md A.1). Private items
//! live in `syllable`, `graph` and `engine`.

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

mod engine;
mod graph;
mod syllable;

pub use engine::Engine;
pub use graph::syllable_graph;
pub use syllable::{Syllable, initial_of, initial_spelling};

/// Error type of the engine. Closed taxonomy: E-01 ConfigInvalid, E-02 InvalidPinyin.
#[derive(Debug)]
pub struct EngineError {
    kind: EngineErrorKind,
    detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EngineErrorKind {
    ConfigInvalid,
    InvalidPinyin,
}

impl EngineError {
    pub(crate) fn config(detail: impl Into<String>) -> EngineError {
        EngineError {
            kind: EngineErrorKind::ConfigInvalid,
            detail: detail.into(),
        }
    }

    pub(crate) fn pinyin(detail: impl Into<String>) -> EngineError {
        EngineError {
            kind: EngineErrorKind::InvalidPinyin,
            detail: detail.into(),
        }
    }

    /// The design.md A.11 ID of this error, for example `"E-01"`.
    pub fn code(&self) -> &'static str {
        match self.kind {
            EngineErrorKind::ConfigInvalid => "E-01",
            EngineErrorKind::InvalidPinyin => "E-02",
        }
    }
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code(), self.detail)
    }
}

impl std::error::Error for EngineError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Initial {
    B,
    P,
    M,
    F,
    D,
    T,
    N,
    L,
    G,
    K,
    H,
    J,
    Q,
    X,
    Zh,
    Ch,
    Sh,
    R,
    Z,
    C,
    S,
    Y,
    W,
    Zero,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FuzzyPair {
    ZZh,
    CCh,
    SSh,
    LN,
    FH,
    RL,
    AnAng,
    EnEng,
    InIng,
    IanIang,
    UanUang,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EngineConfig {
    pub fuzzy: Vec<FuzzyPair>,
    pub abbreviation: bool,
    pub page_size: u8,
}

impl Default for EngineConfig {
    fn default() -> Self {
        EngineConfig {
            fuzzy: Vec::new(),
            abbreviation: false,
            page_size: 5,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LexEntry {
    pub text: String,
    pub syllables: Vec<Syllable>,
    pub weight: u32,
    pub last_used: Option<u64>,
}

impl LexEntry {
    pub fn parse(text: &str, pinyin: &str, weight: u32) -> Result<LexEntry, EngineError> {
        if text.is_empty() {
            return Err(EngineError::pinyin("empty entry text"));
        }
        let mut syllables = Vec::new();
        for token in pinyin.split_whitespace() {
            match Syllable::parse(token) {
                Some(s) => syllables.push(s),
                None => return Err(EngineError::pinyin(format!("unknown syllable {token:?}"))),
            }
        }
        if syllables.is_empty() {
            return Err(EngineError::pinyin("empty pinyin"));
        }
        Ok(LexEntry {
            text: text.to_string(),
            syllables,
            weight,
            last_used: None,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum SyllablePattern {
    AnyOf(Vec<Syllable>),
    Initial(Initial),
}

impl SyllablePattern {
    /// True when `s` matches this pattern element.
    pub fn matches(&self, s: Syllable) -> bool {
        match self {
            SyllablePattern::AnyOf(v) => v.contains(&s),
            SyllablePattern::Initial(i) => s.initial() == *i,
        }
    }
}

/// Upper bound on entries considered by one lookup (C-23).
pub const LOOKUP_LIMIT: usize = 10_000;

pub trait LexiconSource: Send + Sync {
    fn kind(&self) -> SourceKind;
    fn lookup(&self, pattern: &[SyllablePattern], out: &mut Vec<LexEntry>);
    /// True when some entry has at least pattern.len() syllables and its first pattern.len()
    /// syllables match pattern element by element (an entry of exactly pattern.len() counts).
    fn has_prefix(&self, pattern: &[SyllablePattern]) -> bool;
}

pub trait ScriptConverter: Send + Sync {
    fn to_traditional(&self, simplified: &str) -> String;
    /// C-95: true when the text holds a Simplified-only character. The provided body is used by MemoryConverter.
    fn is_simplified(&self, text: &str) -> bool {
        self.to_traditional(text) != text
    }
}

/// Traditional to Simplified (`t2s`), design.md revision 5.
pub trait SimplifiedConverter: Send + Sync {
    fn to_simplified(&self, traditional: &str) -> String;
}

/// A lexicon held in memory. Used by the tests and for the session overlay.
pub struct MemoryLexicon {
    kind: SourceKind,
    entries: Vec<LexEntry>,
}

impl MemoryLexicon {
    pub fn new(kind: SourceKind, entries: Vec<LexEntry>) -> MemoryLexicon {
        MemoryLexicon { kind, entries }
    }
}

impl LexiconSource for MemoryLexicon {
    fn kind(&self) -> SourceKind {
        self.kind
    }

    fn lookup(&self, pattern: &[SyllablePattern], out: &mut Vec<LexEntry>) {
        for e in self.entries.iter().take(LOOKUP_LIMIT) {
            if e.syllables.len() == pattern.len()
                && e.syllables.iter().zip(pattern).all(|(s, p)| p.matches(*s))
            {
                out.push(e.clone());
            }
        }
    }

    fn has_prefix(&self, pattern: &[SyllablePattern]) -> bool {
        self.entries.iter().take(LOOKUP_LIMIT).any(|e| {
            e.syllables.len() >= pattern.len()
                && e.syllables.iter().zip(pattern).all(|(s, p)| p.matches(*s))
        })
    }
}

/// Test implementation of `ScriptConverter` using the C-25 algorithm.
pub struct MemoryConverter {
    phrases: HashMap<String, String>,
    chars: HashMap<char, char>,
    max_phrase_chars: usize,
}

impl MemoryConverter {
    pub fn new(phrases: Vec<(String, String)>, chars: Vec<(char, char)>) -> MemoryConverter {
        let max_phrase_chars = phrases
            .iter()
            .map(|(k, _)| k.chars().count())
            .max()
            .unwrap_or(0);
        MemoryConverter {
            phrases: phrases.into_iter().collect(),
            chars: chars.into_iter().collect(),
            max_phrase_chars,
        }
    }
}

impl MemoryConverter {
    /// C-25: at each position the longest phrase key that matches, then the character table, else the character.
    fn convert(&self, text: &str) -> String {
        let chars: Vec<char> = text.chars().collect();
        let mut out = String::with_capacity(text.len());
        let mut i = 0;
        while i < chars.len() {
            let mut matched = false;
            let longest = self.max_phrase_chars.min(chars.len() - i);
            for len in (1..=longest).rev() {
                let key: String = chars[i..i + len].iter().collect();
                if let Some(v) = self.phrases.get(&key) {
                    out.push_str(v);
                    i += len;
                    matched = true;
                    break;
                }
            }
            if !matched {
                let c = chars[i];
                out.push(self.chars.get(&c).copied().unwrap_or(c));
                i += 1;
            }
        }
        out
    }
}

impl ScriptConverter for MemoryConverter {
    fn to_traditional(&self, simplified: &str) -> String {
        self.convert(simplified)
    }
}

impl SimplifiedConverter for MemoryConverter {
    fn to_simplified(&self, traditional: &str) -> String {
        self.convert(traditional)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SourceKind {
    System,
    User,
    Sentence,
    Literal,
}

#[derive(Clone, Default)]
pub struct LexiconSet {
    pub system: Option<Arc<dyn LexiconSource>>,
    pub user: Option<Arc<dyn LexiconSource>>,
    pub converter: Option<Arc<dyn ScriptConverter>>,
    /// Traditional to Simplified (`t2s`), design.md revision 5.
    pub simplifier: Option<Arc<dyn SimplifiedConverter>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    Letter(char),
    Digit(u8),
    Punct(char),
    Space,
    Enter,
    Escape,
    Backspace,
    Delete,
    Tab,
    Left,
    Right,
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
    ShiftTap,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeyEvent {
    pub key: Key,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InputMode {
    Chinese,
    English,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Script {
    Simplified,
    Traditional,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LearnRecord {
    pub text: String,
    pub syllables: Vec<Syllable>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct KeyOutcome {
    pub handled: bool,
    pub commit: Option<String>,
    pub learn: Option<LearnRecord>,
    pub forget: Option<LearnRecord>,
    pub changed: bool,
}

impl KeyOutcome {
    pub(crate) fn unhandled() -> KeyOutcome {
        KeyOutcome {
            handled: false,
            commit: None,
            learn: None,
            forget: None,
            changed: false,
        }
    }

    pub(crate) fn handled_noop() -> KeyOutcome {
        KeyOutcome {
            handled: true,
            ..KeyOutcome::unhandled()
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CandidateView {
    pub text: String,
    pub label: String,
    pub source: SourceKind,
    pub covers_all: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CompositionView {
    pub composing: bool,
    pub inline_text: String,
    pub candidates: Vec<CandidateView>,
    pub highlighted: usize,
    pub page: usize,
    pub has_prev_page: bool,
    pub has_next_page: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SyllableEdge {
    pub start: usize,
    pub end: usize,
    pub pattern: SyllablePattern,
    pub fuzzy: bool,
    pub partial: bool,
}

/// The C-16 table without quote alternation.
pub fn chinese_punctuation(c: char) -> Option<&'static str> {
    Some(match c {
        ',' => "，",
        '.' => "。",
        '?' => "？",
        '!' => "！",
        ';' => "；",
        ':' => "：",
        '(' => "（",
        ')' => "）",
        '<' => "《",
        '>' => "》",
        '[' => "【",
        ']' => "】",
        '\\' => "、",
        '^' => "……",
        '_' => "——",
        '$' => "￥",
        '~' => "～",
        '`' => "·",
        _ => return None,
    })
}
