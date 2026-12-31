//! The engine state machine (design.md C-07 to C-22). Pure logic, no Windows dependency (INV-17).

use std::cmp::Ordering;
use std::collections::HashSet;

use crate::graph::syllable_graph;
use crate::{
    CandidateView, CompositionView, EngineConfig, EngineError, InputMode, Key, KeyEvent,
    KeyOutcome, LearnRecord, LexEntry, LexiconSet, LexiconSource, MemoryLexicon, Script,
    ScriptConverter, SimplifiedConverter, SourceKind, Syllable, SyllableEdge, SyllablePattern,
    chinese_punctuation,
};

/// C-08: raw input is capped at 64 chars.
const MAX_RAW: usize = 64;
/// Longest lexicon word considered by the search. Longer words are not offered.
const MAX_WORD_SYL: usize = 16;
/// C-15: learned text is 1..=32 chars.
const LEARN_MAX_CHARS: usize = 32;
/// Sentence scoring: cost per word (strictly greater than ln(u32::MAX + 1) ≈ 22.18 so every word
/// score is negative and fewer words always win, C-10).
const WORD_PENALTY: f64 = 25.0;
/// Sentence scoring: cost per literal char. Literal text is the last resort.
const LITERAL_PENALTY: f64 = 30.0;
/// Sentence scoring: weight given to user-layer and session entries.
const USER_WEIGHT: f64 = u32::MAX as f64;
/// Maximum walk steps per starting position to prevent exponential blowup on ambiguous input (C-24, F-15).
const MAX_WALK_VISITS: usize = 2048;
/// Maximum total walk steps across all starting positions per keystroke (SEC-19).
const MAX_TOTAL_WALK_VISITS: usize = 8192;
/// Maximum matches collected per starting position (F-15).
const MAX_MATCHES_PER_POS: usize = 4096;
/// Maximum matches kept from a single `(pattern, source)` lookup so high-cardinality prefix syllables
/// (e.g. `yu` or `ji` with >512 entries) cannot starve longer syllables (`yue`, `jia`, ...).
const MAX_MATCHES_PER_LOOKUP: usize = 256;
/// Maximum number of session overlay entries kept in memory (F-34).
const MAX_OVERLAY: usize = 256;
/// Tag of each lexicon source in the search, for the origin of a match.
const TAG_SYSTEM: usize = 0;
const TAG_USER: usize = 1;
const TAG_OVERLAY: usize = 2;

/// Where a lexicon word came from. Drives ranking (C-11).
#[derive(Debug, Clone, Copy, PartialEq)]
enum Origin {
    System(u32),
    User(u64),
    Overlay(u64),
}

impl Origin {
    fn source(self) -> SourceKind {
        match self {
            Origin::System(_) => SourceKind::System,
            Origin::User(_) | Origin::Overlay(_) => SourceKind::User,
        }
    }

    /// C-11 rule 2: session-learned first, then user layer, then system.
    fn group(self) -> u8 {
        match self {
            Origin::Overlay(_) => 0,
            Origin::User(_) => 1,
            Origin::System(_) => 2,
        }
    }

    /// Newest first for the session and user layers, highest weight first for the system layer.
    fn recency(self) -> u64 {
        match self {
            Origin::System(w) => u64::from(w),
            Origin::User(t) | Origin::Overlay(t) => t,
        }
    }
}

/// One part of a candidate: a lexicon word with its source text and syllables, or a literal run of the input (C-94).
#[derive(Debug, Clone)]
struct Piece {
    text: String,
    syllables: Vec<Syllable>,
    literal: bool,
}

/// The selected part of the input (C-14): what it is, as source text and as pieces to render.
#[derive(Debug, Clone)]
struct Segment {
    raw_len: usize,
    /// Source text (C-14, C-15): the concatenated source texts of the pieces.
    text: String,
    syllables: Vec<Syllable>,
    source: SourceKind,
    literal: bool,
    pieces: Vec<Piece>,
}

/// One candidate, in the order the list shows it.
#[derive(Debug, Clone)]
struct Cand {
    /// Source text (A.1): what is learned and forgotten.
    text: String,
    syllables: Vec<Syllable>,
    pieces: Vec<Piece>,
    display: String,
    origin: Origin,
    source: SourceKind,
    covers: usize,
    covers_all: bool,
    literal: bool,
    nonexact: u32,
    is_word: bool,
}

/// A lexicon word matched by a path of edges starting at some position.
#[derive(Debug, Clone)]
struct Match {
    end: usize,
    text: String,
    syllables: Vec<Syllable>,
    origin: Origin,
    nonexact: u32,
}

#[derive(Debug, Clone, Copy)]
enum Step {
    End,
    Skip,
    Literal,
    Word(usize),
}

/// One best-path entry of the sentence dynamic programme, for the suffix starting at a position.
#[derive(Debug, Clone)]
struct Best {
    score: f64,
    nonexact: u32,
    text: String,
    words: usize,
    word_origin: Option<Origin>,
    literal: bool,
    step: Step,
    next: usize,
}

/// What a key does, decided without changing any state (C-20).
#[derive(Debug, Clone)]
enum Act {
    Noop,
    Append(char),
    Backspace,
    Select(usize),
    Highlight(i32),
    Page(bool),
    Cancel,
    CommitInline,
    ToggleMode,
    Forget,
    /// A mapped punctuation mark. `quote` is set for `"` and `'`, whose text alternates.
    Punct {
        text: String,
        quote: Option<char>,
        with_candidate: bool,
    },
}

/// The engine. One per TIP instance (design.md B.5).
pub struct Engine {
    config: EngineConfig,
    sources: LexiconSet,
    learning: bool,
    mode: InputMode,
    script: Script,
    raw: String,
    consumed: usize,
    segments: Vec<Segment>,
    cands: Vec<Cand>,
    page: usize,
    highlighted: usize,
    overlay: Vec<(LearnRecord, u64)>,
    overlay_seq: u64,
    overlay_lex: MemoryLexicon,
    double_quote_open: bool,
    single_quote_open: bool,
}

fn validate(config: &EngineConfig) -> Result<(), EngineError> {
    if (3..=9).contains(&config.page_size) {
        Ok(())
    } else {
        Err(EngineError::config(format!(
            "page_size {} is out of range 3..=9",
            config.page_size
        )))
    }
}

fn word_score(origin: Origin) -> f64 {
    let w = match origin {
        Origin::System(w) => f64::from(w),
        Origin::User(_) | Origin::Overlay(_) => USER_WEIGHT,
    };
    (w + 1.0).ln() - WORD_PENALTY
}

/// True when a candidate with this score, non-exact count and text beats the incumbent (C-10). The text is
/// only built when the score and non-exact count tie, so losing candidates cost no allocation.
fn beats(
    score: f64,
    nonexact: u32,
    text: impl FnOnce() -> String,
    incumbent: Option<&Best>,
) -> bool {
    let Some(inc) = incumbent else {
        return true;
    };
    if (score - inc.score).abs() > 1e-9 {
        return score > inc.score;
    }
    if nonexact != inc.nonexact {
        return nonexact < inc.nonexact;
    }
    text() < inc.text
}

fn compare_words(a: &Cand, b: &Cand) -> Ordering {
    b.covers
        .cmp(&a.covers)
        .then(a.origin.group().cmp(&b.origin.group()))
        .then(b.origin.recency().cmp(&a.origin.recency()))
        .then((a.nonexact > 0).cmp(&(b.nonexact > 0)))
        .then(a.text.cmp(&b.text))
}

/// True when `text` and `syllables` are held by `source`.
fn source_holds(source: &dyn LexiconSource, text: &str, syllables: &[Syllable]) -> bool {
    let pattern: Vec<SyllablePattern> = syllables
        .iter()
        .map(|s| SyllablePattern::AnyOf(vec![*s]))
        .collect();
    let mut found = Vec::new();
    source.lookup(&pattern, &mut found);
    found.iter().any(|e| e.text == text)
}

/// Advances past consecutive apostrophe separators (`'`) in `bytes` (C-04, F-13).
fn skip_apostrophes(bytes: &[u8], mut pos: usize) -> usize {
    while pos < bytes.len() && bytes[pos] == b'\'' {
        pos += 1;
    }
    pos
}

/// Everything the path search reads, borrowed for one search.
struct SearchCtx<'a> {
    bytes: &'a [u8],
    edges: &'a [SyllableEdge],
    /// For each edge, the exact syllable its span spells (None for initials and partial edges).
    exact: &'a [Option<Syllable>],
    from: &'a [Vec<usize>],
    lexicons: &'a [(usize, &'a dyn LexiconSource)],
    len: usize,
}

/// The number of non-exact edges on a path, for the matched syllables (C-10 rule 2, C-11 rule 3).
/// Abbreviation and partial edges always count. A fuzzy edge counts only when the matched syllable
/// is not its exact spelling, so an exact match ranks above a fuzzy match on the same span.
fn nonexact_count(ctx: &SearchCtx<'_>, path: &[usize], syllables: &[Syllable]) -> u32 {
    let mut count = 0;
    for (k, &ei) in path.iter().enumerate() {
        let e = &ctx.edges[ei];
        // A partial or initial-only edge is always a non-exact match; a fuzzy edge is non-exact when its
        // spelling differs from the exact one.
        if e.partial
            || matches!(e.pattern, SyllablePattern::Initial(_))
            || (e.fuzzy && ctx.exact[ei] != syllables.get(k).copied())
        {
            count += 1;
        }
    }
    count
}

fn walk(
    ctx: &SearchCtx<'_>,
    pos: usize,
    pattern: &mut Vec<SyllablePattern>,
    path: &mut Vec<usize>,
    out: &mut Vec<Match>,
    visits: &mut usize,
    total_visits: &mut usize,
) {
    if *visits >= MAX_WALK_VISITS
        || *total_visits >= MAX_TOTAL_WALK_VISITS
        || out.len() >= MAX_MATCHES_PER_POS
    {
        return;
    }
    for &ei in &ctx.from[pos] {
        if *visits >= MAX_WALK_VISITS
            || *total_visits >= MAX_TOTAL_WALK_VISITS
            || out.len() >= MAX_MATCHES_PER_POS
        {
            return;
        }
        *visits += 1;
        *total_visits += 1;
        let e = &ctx.edges[ei];
        pattern.push(e.pattern.clone());
        path.push(ei);
        let mut prefix = false;
        for (tag, source) in ctx.lexicons {
            if !source.has_prefix(pattern) {
                continue;
            }
            prefix = true;
            let mut found = Vec::new();
            source.lookup(pattern, &mut found);
            if found.len() > MAX_MATCHES_PER_LOOKUP {
                found.sort_by(|a, b| {
                    let ra = match *tag {
                        TAG_SYSTEM => u64::from(a.weight),
                        _ => a.last_used.unwrap_or(0),
                    };
                    let rb = match *tag {
                        TAG_SYSTEM => u64::from(b.weight),
                        _ => b.last_used.unwrap_or(0),
                    };
                    rb.cmp(&ra).then_with(|| a.text.cmp(&b.text))
                });
                found.truncate(MAX_MATCHES_PER_LOOKUP);
            }
            for entry in found {
                if out.len() >= MAX_MATCHES_PER_POS {
                    break;
                }
                let origin = match *tag {
                    TAG_SYSTEM => Origin::System(entry.weight),
                    TAG_USER => Origin::User(entry.last_used.unwrap_or(0)),
                    _ => Origin::Overlay(entry.last_used.unwrap_or(0)),
                };
                let nonexact = nonexact_count(ctx, path, &entry.syllables);
                out.push(Match {
                    end: e.end,
                    text: entry.text,
                    syllables: entry.syllables,
                    origin,
                    nonexact,
                });
            }
        }
        let next_pos = skip_apostrophes(ctx.bytes, e.end);
        if prefix && next_pos < ctx.len && pattern.len() < MAX_WORD_SYL {
            walk(ctx, next_pos, pattern, path, out, visits, total_visits);
        }
        path.pop();
        pattern.pop();
    }
}

impl Engine {
    pub fn new(config: EngineConfig, sources: LexiconSet) -> Result<Engine, EngineError> {
        validate(&config)?;
        Ok(Engine {
            config,
            sources,
            learning: false,
            mode: InputMode::Chinese,
            script: Script::Simplified,
            raw: String::new(),
            consumed: 0,
            segments: Vec::new(),
            cands: Vec::new(),
            page: 0,
            highlighted: 0,
            overlay: Vec::new(),
            overlay_seq: 0,
            overlay_lex: MemoryLexicon::new(SourceKind::User, Vec::new()),
            double_quote_open: true,
            single_quote_open: true,
        })
    }

    pub fn set_config(&mut self, config: EngineConfig) -> Result<(), EngineError> {
        validate(&config)?;
        self.config = config;
        self.clear();
        Ok(())
    }

    pub fn set_sources(&mut self, sources: LexiconSet) {
        self.sources = sources;
        // C-22: drop overlay entries the new user layer already holds.
        if let Some(user) = self.sources.user.clone() {
            self.overlay
                .retain(|(r, _)| !source_holds(user.as_ref(), &r.text, &r.syllables));
        }
        self.overlay_rebuild();
    }

    pub fn set_learning(&mut self, enabled: bool) {
        self.learning = enabled;
    }

    pub fn mode(&self) -> InputMode {
        self.mode
    }

    pub fn set_mode(&mut self, mode: InputMode) {
        self.mode = mode;
        self.clear();
    }

    pub fn script(&self) -> Script {
        self.script
    }

    pub fn set_script(&mut self, script: Script) {
        self.script = script;
        self.rebuild(true);
    }

    pub fn would_handle(&self, key: &KeyEvent) -> bool {
        self.decide(key).is_some()
    }

    pub fn handle_key(&mut self, key: &KeyEvent) -> KeyOutcome {
        match self.decide(key) {
            None => KeyOutcome::unhandled(),
            Some(act) => self.apply(act),
        }
    }

    pub fn select(&mut self, index_on_page: usize) -> KeyOutcome {
        if index_on_page < self.page_len() {
            self.take_candidate(index_on_page, None)
        } else {
            KeyOutcome::unhandled()
        }
    }

    pub fn page(&mut self, forward: bool) -> KeyOutcome {
        if self.is_composing() {
            self.apply(Act::Page(forward))
        } else {
            KeyOutcome::unhandled()
        }
    }

    pub fn reset(&mut self) {
        self.clear();
    }

    pub fn view(&self) -> CompositionView {
        let ps = self.page_size();
        let start = (self.page * ps).min(self.cands.len());
        let end = (start + ps).min(self.cands.len());
        let candidates = self.cands[start..end]
            .iter()
            .enumerate()
            .map(|(i, c)| CandidateView {
                text: c.display.clone(),
                label: (i + 1).to_string(),
                source: c.source,
                covers_all: c.covers_all,
            })
            .collect();
        CompositionView {
            composing: self.is_composing(),
            inline_text: self.inline_text(),
            candidates,
            highlighted: self.highlighted,
            page: self.page,
            has_prev_page: self.page > 0,
            has_next_page: end < self.cands.len(),
        }
    }

    // ------------------------------------------------------------------------- state helpers

    fn page_size(&self) -> usize {
        usize::from(self.config.page_size)
    }

    fn is_composing(&self) -> bool {
        !self.raw.is_empty() || !self.segments.is_empty()
    }

    fn page_len(&self) -> usize {
        let start = self.page * self.page_size();
        self.cands.len().saturating_sub(start).min(self.page_size())
    }

    fn clear(&mut self) {
        self.raw.clear();
        self.consumed = 0;
        self.segments.clear();
        self.cands.clear();
        self.page = 0;
        self.highlighted = 0;
    }

    /// Displayed text of pieces for the current script (C-18, C-19, C-94). Consecutive lexicon words convert as one
    /// run. Literal pieces are never converted. A missing converter leaves the source text as it is.
    fn render(&self, pieces: &[Piece]) -> String {
        let mut out = String::new();
        match self.script {
            Script::Simplified => {
                let Some(conv) = self.sources.simplifier.as_deref() else {
                    return pieces.iter().map(|p| p.text.as_str()).collect();
                };
                let mut run = String::new();
                for p in pieces {
                    if p.literal {
                        flush_simplified(conv, &mut run, &mut out);
                        out.push_str(&p.text);
                    } else {
                        // C-94 step 1: 著 by reading, then step 2 on the whole run.
                        run.push_str(&zhe_by_reading(&p.text, &p.syllables));
                    }
                }
                flush_simplified(conv, &mut run, &mut out);
            }
            Script::Traditional => {
                let Some(conv) = self.sources.converter.as_deref() else {
                    return pieces.iter().map(|p| p.text.as_str()).collect();
                };
                let mut run = String::new();
                for p in pieces {
                    // C-19: only words with a Simplified-only char (C-95) take part in a run.
                    if !p.literal && conv.is_simplified(&p.text) {
                        run.push_str(&p.text);
                    } else {
                        flush_traditional(conv, &mut run, &mut out);
                        out.push_str(&p.text);
                    }
                }
                flush_traditional(conv, &mut run, &mut out);
            }
        }
        out
    }

    fn inline_text(&self) -> String {
        let mut out = String::new();
        for seg in &self.segments {
            out.push_str(&self.render(&seg.pieces));
        }
        out.push_str(&self.raw[self.consumed..]);
        out
    }

    fn overlay_rebuild(&mut self) {
        let entries = self
            .overlay
            .iter()
            .map(|(r, seq)| LexEntry {
                text: r.text.clone(),
                syllables: r.syllables.clone(),
                weight: 1,
                last_used: Some(*seq),
            })
            .collect();
        self.overlay_lex = MemoryLexicon::new(SourceKind::User, entries);
    }

    fn overlay_add(&mut self, rec: LearnRecord) {
        self.overlay
            .retain(|(r, _)| !(r.text == rec.text && r.syllables == rec.syllables));
        self.overlay_seq += 1;
        self.overlay.push((rec, self.overlay_seq));
        if self.overlay.len() > MAX_OVERLAY {
            let excess = self.overlay.len() - MAX_OVERLAY;
            self.overlay.drain(..excess);
        }
        self.overlay_rebuild();
    }

    /// Recomputes the candidate list and keeps the page and highlight where they fit.
    fn rebuild(&mut self, keep_position: bool) {
        let list = self.build_list();
        self.cands = list;
        if !keep_position {
            self.page = 0;
            self.highlighted = 0;
        }
        let len = self.cands.len();
        let ps = self.page_size();
        if len == 0 {
            self.page = 0;
            self.highlighted = 0;
            return;
        }
        let last_page = (len - 1) / ps;
        if self.page > last_page {
            self.page = last_page;
        }
        let plen = self.page_len();
        if self.highlighted >= plen {
            self.highlighted = plen.saturating_sub(1);
        }
    }

    fn lexicons(&self) -> Vec<(usize, &dyn LexiconSource)> {
        let mut v: Vec<(usize, &dyn LexiconSource)> = Vec::new();
        if let Some(s) = self.sources.system.as_deref() {
            v.push((TAG_SYSTEM, s));
        }
        if let Some(u) = self.sources.user.as_deref() {
            v.push((TAG_USER, u));
        }
        if !self.overlay.is_empty() {
            v.push((TAG_OVERLAY, &self.overlay_lex as &dyn LexiconSource));
        }
        v
    }

    /// The candidate list for the raw input that has not been selected yet (C-09 to C-11, C-19).
    fn build_list(&self) -> Vec<Cand> {
        let rem = &self.raw[self.consumed..];
        if rem.is_empty() {
            if self.segments.is_empty() {
                return Vec::new();
            }
            // Nothing is left to select: the one candidate is the concatenated selection (C-14).
            let mut display = String::new();
            let mut text = String::new();
            let mut syllables = Vec::new();
            let mut pieces = Vec::new();
            for seg in &self.segments {
                display.push_str(&self.render(&seg.pieces));
                text.push_str(&seg.text);
                syllables.extend(seg.syllables.iter().copied());
                pieces.extend(seg.pieces.iter().cloned());
            }
            let source = if self.segments.len() >= 2 {
                SourceKind::Sentence
            } else {
                self.segments
                    .first()
                    .map_or(SourceKind::User, |seg| seg.source)
            };
            return vec![Cand {
                text,
                syllables,
                pieces,
                display,
                origin: Origin::System(0),
                source,
                covers: 0,
                covers_all: true,
                literal: self.segments.iter().any(|seg| seg.literal),
                nonexact: 0,
                is_word: false,
            }];
        }

        let n = rem.len();
        let edges = syllable_graph(rem, &self.config.fuzzy, self.config.abbreviation);
        let mut from: Vec<Vec<usize>> = vec![Vec::new(); n + 1];
        for (i, e) in edges.iter().enumerate() {
            from[e.start].push(i);
        }
        // Visit longer-covering edges first (e.g. `yue` before `yu`, `jia` before `ji`) so whole-syllable
        // matches are always explored before shorter prefixes.
        for list in &mut from {
            list.sort_by(|&a, &b| edges[b].end.cmp(&edges[a].end));
        }
        let lexicons = self.lexicons();
        let exact: Vec<Option<Syllable>> = edges
            .iter()
            .map(|e| match e.pattern {
                SyllablePattern::AnyOf(_) if !e.partial => Syllable::parse(&rem[e.start..e.end]),
                _ => None,
            })
            .collect();
        let ctx = SearchCtx {
            bytes: rem.as_bytes(),
            edges: &edges,
            exact: &exact,
            from: &from,
            lexicons: &lexicons,
            len: n,
        };
        let mut matches: Vec<Vec<Match>> = Vec::with_capacity(n);
        let mut total_visits = 0usize;
        for p in 0..n {
            let mut out = Vec::new();
            let mut pattern = Vec::new();
            let mut path = Vec::new();
            let mut visits = 0usize;
            walk(
                &ctx,
                p,
                &mut pattern,
                &mut path,
                &mut out,
                &mut visits,
                &mut total_visits,
            );
            matches.push(out);
        }

        let sentence = self.sentence(rem, &matches);

        // C-09: every word matched from the first non-apostrophe position.
        let start0 = skip_apostrophes(rem.as_bytes(), 0);
        let first = if start0 < n {
            std::mem::take(&mut matches[start0])
        } else {
            Vec::new()
        };
        let rem_bytes = rem.as_bytes();
        let mut words: Vec<Cand> = first
            .into_iter()
            .map(|m| {
                let covers = skip_apostrophes(rem_bytes, m.end);
                let pieces = vec![Piece {
                    text: m.text.clone(),
                    syllables: m.syllables.clone(),
                    literal: false,
                }];
                Cand {
                    display: String::new(),
                    text: m.text,
                    syllables: m.syllables,
                    pieces,
                    origin: m.origin,
                    source: m.origin.source(),
                    covers,
                    covers_all: covers == n,
                    literal: false,
                    nonexact: m.nonexact,
                    is_word: true,
                }
            })
            .collect();
        words.sort_by(compare_words);
        // Duplicates of one entry (same source text and syllables) are dropped before rendering, which keeps the
        // conversion cost bounded (F-15). Entries that differ in syllables stay apart (C-09 note).
        {
            let mut seen: HashSet<(String, Vec<Syllable>)> = HashSet::new();
            words.retain(|c| seen.insert((c.text.clone(), c.syllables.clone())));
        }
        for w in &mut words {
            w.display = self.render(&w.pieces);
        }

        // C-11 exception: the most recently learned entry that covers the whole input comes first.
        let exception = words
            .iter()
            .filter(|c| c.covers_all && matches!(c.origin, Origin::Overlay(_)))
            .max_by_key(|c| c.origin.recency())
            .or_else(|| {
                words
                    .iter()
                    .filter(|c| c.covers_all && matches!(c.origin, Origin::User(_)))
                    .max_by_key(|c| c.origin.recency())
            })
            .cloned();

        let mut out: Vec<Cand> = Vec::with_capacity(words.len() + 2);
        if let Some(ex) = exception {
            out.push(ex);
        }
        out.push(sentence);
        out.extend(words);
        // C-09: duplicates are removed by displayed text, keeping the higher-ranked candidate.
        let keep: Vec<bool> = {
            let mut seen: HashSet<&str> = HashSet::new();
            out.iter()
                .map(|c| seen.insert(c.display.as_str()))
                .collect()
        };
        let mut index = 0usize;
        out.retain(|_| {
            let kept = keep[index];
            index += 1;
            kept
        });
        out
    }

    /// C-10: the best path covering the whole remaining input.
    fn sentence(&self, rem: &str, matches: &[Vec<Match>]) -> Cand {
        let n = rem.len();
        let bytes = rem.as_bytes();
        let mut best: Vec<Option<Best>> = vec![None; n + 1];
        best[n] = Some(Best {
            score: 0.0,
            nonexact: 0,
            text: String::new(),
            words: 0,
            word_origin: None,
            literal: false,
            step: Step::End,
            next: n,
        });
        for p in (0..n).rev() {
            let mut chosen: Option<Best> = None;
            if bytes[p] == b'\'' {
                // C-04 / F-13: syllable separator is consumed with zero penalty, emits nothing, and does not
                // mark the candidate as literal.
                if let Some(tail) = best[p + 1].as_ref() {
                    chosen = Some(Best {
                        score: tail.score,
                        nonexact: tail.nonexact,
                        text: tail.text.clone(),
                        words: tail.words,
                        word_origin: tail.word_origin,
                        literal: tail.literal,
                        step: Step::Skip,
                        next: p + 1,
                    });
                }
            } else if let Some(tail) = best[p + 1].as_ref() {
                let score = tail.score - LITERAL_PENALTY;
                let nonexact = tail.nonexact;
                if beats(
                    score,
                    nonexact,
                    || format!("{}{}", bytes[p] as char, tail.text),
                    chosen.as_ref(),
                ) {
                    chosen = Some(Best {
                        score,
                        nonexact,
                        text: format!("{}{}", bytes[p] as char, tail.text),
                        words: tail.words,
                        word_origin: tail.word_origin,
                        literal: true,
                        step: Step::Literal,
                        next: p + 1,
                    });
                }
            }
            for (idx, m) in matches[p].iter().enumerate() {
                let Some(tail) = best[m.end].as_ref() else {
                    continue;
                };
                let score = tail.score + word_score(m.origin);
                let nonexact = tail.nonexact + m.nonexact;
                if beats(
                    score,
                    nonexact,
                    || format!("{}{}", m.text, tail.text),
                    chosen.as_ref(),
                ) {
                    chosen = Some(Best {
                        score,
                        nonexact,
                        text: format!("{}{}", m.text, tail.text),
                        words: tail.words + 1,
                        word_origin: if tail.words == 0 {
                            Some(m.origin)
                        } else {
                            tail.word_origin
                        },
                        literal: tail.literal,
                        step: Step::Word(idx),
                        next: m.end,
                    });
                }
            }
            best[p] = chosen;
        }

        // Walk the chosen path from the start.
        let mut pieces: Vec<Piece> = Vec::new();
        let mut p = 0;
        while p < n {
            let Some(b) = best[p].as_ref() else {
                break;
            };
            match b.step {
                Step::Skip => {}
                Step::Literal => pieces.push(Piece {
                    text: (bytes[p] as char).to_string(),
                    syllables: Vec::new(),
                    literal: true,
                }),
                Step::Word(idx) => {
                    let m = &matches[p][idx];
                    pieces.push(Piece {
                        text: m.text.clone(),
                        syllables: m.syllables.clone(),
                        literal: false,
                    });
                }
                Step::End => break,
            }
            p = b.next;
        }
        // C-19 and C-94: consecutive lexicon words convert as one run; literal segments pass through unchanged.
        let display = self.render(&pieces);
        let text: String = pieces.iter().map(|p| p.text.as_str()).collect();
        let syllables: Vec<Syllable> = pieces
            .iter()
            .flat_map(|p| p.syllables.iter().copied())
            .collect();
        let top = best[0].clone().unwrap_or(Best {
            score: 0.0,
            nonexact: 0,
            text: String::new(),
            words: 0,
            word_origin: None,
            literal: true,
            step: Step::End,
            next: 0,
        });
        let source = match top.words {
            0 => SourceKind::Literal,
            1 => top.word_origin.map_or(SourceKind::System, Origin::source),
            _ => SourceKind::Sentence,
        };
        Cand {
            text,
            syllables,
            pieces,
            display,
            origin: top.word_origin.unwrap_or(Origin::System(0)),
            source,
            covers: n,
            covers_all: true,
            literal: top.literal,
            nonexact: top.nonexact,
            is_word: false,
        }
    }

    // ------------------------------------------------------------------------- keys

    fn append(&self, c: char) -> Act {
        if self.raw.chars().count() >= MAX_RAW {
            Act::Noop
        } else {
            Act::Append(c)
        }
    }

    /// Decides what a key does in the current state. `None` means the key is not handled.
    fn decide(&self, k: &KeyEvent) -> Option<Act> {
        if k.key == Key::ShiftTap {
            return Some(Act::ToggleMode);
        }
        if self.mode == InputMode::English {
            return None;
        }
        let composing = self.is_composing();
        let plain = !k.ctrl && !k.alt;
        match k.key {
            Key::Letter(c) => {
                if !plain {
                    None
                } else if composing {
                    c.is_ascii_alphabetic().then(|| self.append(c))
                } else {
                    c.is_ascii_lowercase().then(|| self.append(c))
                }
            }
            Key::Digit(d) => {
                if !composing || !plain {
                    None
                } else if d >= 1 && usize::from(d) <= self.page_len() {
                    Some(Act::Select(usize::from(d) - 1))
                } else {
                    Some(Act::Noop)
                }
            }
            Key::Punct(c) => {
                if !plain {
                    return None;
                }
                if !composing {
                    return match c {
                        '"' | '\'' => Some(Act::Punct {
                            text: String::new(),
                            quote: Some(c),
                            with_candidate: false,
                        }),
                        _ => chinese_punctuation(c).map(|s| Act::Punct {
                            text: s.to_string(),
                            quote: None,
                            with_candidate: false,
                        }),
                    };
                }
                match c {
                    '\'' => Some(self.append('\'')),
                    '.' => Some(Act::Page(false)),
                    '/' => Some(Act::Page(true)),
                    '"' => Some(Act::Punct {
                        text: String::new(),
                        quote: Some('"'),
                        with_candidate: true,
                    }),
                    _ => chinese_punctuation(c).map(|s| Act::Punct {
                        text: s.to_string(),
                        quote: None,
                        with_candidate: true,
                    }),
                }
            }
            Key::Space => (composing && plain).then_some(Act::Select(self.highlighted)),
            Key::Enter => (composing && plain).then_some(Act::CommitInline),
            Key::Escape => (composing && plain).then_some(Act::Cancel),
            Key::Backspace => (composing && plain).then_some(Act::Backspace),
            Key::Delete => {
                if !composing {
                    None
                } else if k.ctrl && !k.alt {
                    Some(Act::Forget)
                } else if plain {
                    Some(Act::Noop)
                } else {
                    None
                }
            }
            Key::Tab | Key::Home | Key::End => (composing && plain).then_some(Act::Noop),
            Key::Left => (composing && plain).then_some(Act::Highlight(-1)),
            Key::Right => (composing && plain).then_some(Act::Highlight(1)),
            Key::Up | Key::PageUp => (composing && plain).then_some(Act::Page(false)),
            Key::Down | Key::PageDown => (composing && plain).then_some(Act::Page(true)),
            Key::ShiftTap | Key::Other => None,
        }
    }

    fn apply(&mut self, act: Act) -> KeyOutcome {
        match act {
            Act::Noop => KeyOutcome::handled_noop(),
            Act::Append(c) => {
                self.raw.push(c);
                self.rebuild(false);
                changed()
            }
            Act::Backspace => {
                if self.raw.len() > self.consumed {
                    self.raw.pop();
                } else if let Some(seg) = self.segments.pop() {
                    self.consumed -= seg.raw_len;
                }
                self.rebuild(false);
                changed()
            }
            Act::Select(i) => self.take_candidate(i, None),
            Act::Highlight(dir) => {
                self.move_highlight(dir);
                changed()
            }
            Act::Page(forward) => {
                self.turn_page(forward);
                changed()
            }
            Act::Cancel => {
                self.clear();
                changed()
            }
            Act::CommitInline => {
                let text = self.inline_text();
                self.clear();
                KeyOutcome {
                    commit: Some(text),
                    ..changed()
                }
            }
            Act::ToggleMode => {
                let commit = if self.is_composing() {
                    let text = self.inline_text();
                    self.clear();
                    Some(text)
                } else {
                    None
                };
                self.mode = match self.mode {
                    InputMode::Chinese => InputMode::English,
                    InputMode::English => InputMode::Chinese,
                };
                KeyOutcome {
                    commit,
                    ..changed()
                }
            }
            Act::Forget => self.forget_highlighted(),
            Act::Punct {
                text,
                quote,
                with_candidate,
            } => {
                let mark = match quote {
                    Some(q) => self.next_quote(q),
                    None => text,
                };
                if with_candidate && self.is_composing() {
                    self.take_candidate(self.highlighted, Some(&mark))
                } else {
                    self.clear();
                    KeyOutcome {
                        commit: Some(mark),
                        ..changed()
                    }
                }
            }
        }
    }

    /// C-16 quotes: the mark alternates, starting with the opening mark.
    fn next_quote(&mut self, q: char) -> String {
        let (open, close, state) = if q == '"' {
            ("“", "”", &mut self.double_quote_open)
        } else {
            ("‘", "’", &mut self.single_quote_open)
        };
        let mark = if *state { open } else { close };
        *state = !*state;
        mark.to_string()
    }

    fn move_highlight(&mut self, dir: i32) {
        let len = self.cands.len();
        if len == 0 {
            return;
        }
        let ps = self.page_size();
        if dir > 0 {
            if self.highlighted + 1 < self.page_len() {
                self.highlighted += 1;
            } else if (self.page + 1) * ps < len {
                self.page += 1;
                self.highlighted = 0;
            }
        } else if self.highlighted > 0 {
            self.highlighted -= 1;
        } else if self.page > 0 {
            self.page -= 1;
            self.highlighted = ps - 1;
        }
    }

    fn turn_page(&mut self, forward: bool) {
        let ps = self.page_size();
        if forward {
            if (self.page + 1) * ps < self.cands.len() {
                self.page += 1;
                self.highlighted = 0;
            }
        } else if self.page > 0 {
            self.page -= 1;
            self.highlighted = 0;
        }
    }

    /// Selects candidate `index` on the current page. A full cover commits, a part is kept as a
    /// selected prefix (C-14). `mark` is the punctuation added to a commit (C-16).
    fn take_candidate(&mut self, index: usize, mark: Option<&str>) -> KeyOutcome {
        let idx = self.page * self.page_size() + index;
        let Some(cand) = self.cands.get(idx).cloned() else {
            return KeyOutcome::unhandled();
        };
        let rem_len = self.raw.len() - self.consumed;
        if rem_len == 0 || cand.covers == rem_len {
            return self.commit_full(cand, mark.unwrap_or(""));
        }
        if let Some(mark) = mark {
            // A part of the input with punctuation: commit what is shown, with no learning.
            let mut text = String::new();
            for seg in &self.segments {
                text.push_str(&self.render(&seg.pieces));
            }
            text.push_str(&cand.display);
            text.push_str(&self.raw[self.consumed + cand.covers..]);
            text.push_str(mark);
            self.clear();
            return KeyOutcome {
                commit: Some(text),
                ..changed()
            };
        }
        self.segments.push(Segment {
            raw_len: cand.covers,
            text: cand.text,
            syllables: cand.syllables,
            source: cand.source,
            literal: cand.literal,
            pieces: cand.pieces,
        });
        self.consumed += cand.covers;
        self.rebuild(false);
        changed()
    }

    fn commit_full(&mut self, cand: Cand, mark: &str) -> KeyOutcome {
        let rem_is_empty = self.raw.len() == self.consumed;
        let mut display = String::new();
        let mut text = String::new();
        let mut syllables: Vec<Syllable> = Vec::new();
        let mut literal = cand.literal;
        if !rem_is_empty {
            for seg in &self.segments {
                display.push_str(&self.render(&seg.pieces));
                text.push_str(&seg.text);
                syllables.extend(seg.syllables.iter().copied());
                literal |= seg.literal;
            }
        }
        display.push_str(&cand.display);
        text.push_str(&cand.text);
        syllables.extend(cand.syllables.iter().copied());
        // INV-18: the committed text is the displayed text; the learned text is the source text.
        let out = format!("{display}{mark}");
        let len = text.chars().count();
        // C-15: learning on, 1..=32 chars of source text, no literal part, syllables present.
        let learn = if self.learning
            && !literal
            && (1..=LEARN_MAX_CHARS).contains(&len)
            && !syllables.is_empty()
        {
            Some(LearnRecord { text, syllables })
        } else {
            None
        };
        self.clear();
        if let Some(rec) = &learn {
            self.overlay_add(rec.clone());
        }
        KeyOutcome {
            handled: true,
            commit: Some(out),
            learn,
            forget: None,
            changed: true,
        }
    }

    fn forget_highlighted(&mut self) -> KeyOutcome {
        let idx = self.page * self.page_size() + self.highlighted;
        let Some(cand) = self.cands.get(idx).cloned() else {
            return KeyOutcome::handled_noop();
        };
        if !cand.is_word || matches!(cand.origin, Origin::System(_)) {
            return KeyOutcome::handled_noop();
        }
        let rec = LearnRecord {
            text: cand.text,
            syllables: cand.syllables,
        };
        self.overlay
            .retain(|(r, _)| !(r.text == rec.text && r.syllables == rec.syllables));
        self.overlay_rebuild();
        self.rebuild(true);
        KeyOutcome {
            forget: Some(rec),
            ..changed()
        }
    }
}

/// C-94 step 1: in a word with one syllable per char, each 著 whose syllable is not `zhu` becomes 着. Words whose
/// counts differ are left alone.
fn zhe_by_reading(text: &str, syllables: &[Syllable]) -> String {
    if text.chars().count() != syllables.len() {
        return text.to_string();
    }
    text.chars()
        .zip(syllables)
        .map(|(c, s)| {
            if c == '著' && s.as_str() != "zhu" {
                '着'
            } else {
                c
            }
        })
        .collect()
}

/// Converts a Simplified-mode run (C-94 step 2) and clears it.
fn flush_simplified(conv: &dyn SimplifiedConverter, run: &mut String, out: &mut String) {
    if !run.is_empty() {
        out.push_str(&conv.to_simplified(run));
        run.clear();
    }
}

/// Converts a Traditional-mode run (C-19) and clears it.
fn flush_traditional(conv: &dyn ScriptConverter, run: &mut String, out: &mut String) {
    if !run.is_empty() {
        out.push_str(&conv.to_traditional(run));
        run.clear();
    }
}

/// The outcome of a key that changed the state and produced no commit.
fn changed() -> KeyOutcome {
    KeyOutcome {
        handled: true,
        commit: None,
        learn: None,
        forget: None,
        changed: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Initial, MemoryConverter, ScriptConverter, SyllablePattern};
    use std::sync::Arc;

    fn edge(
        start: usize,
        end: usize,
        pattern: SyllablePattern,
        fuzzy: bool,
        partial: bool,
    ) -> SyllableEdge {
        SyllableEdge {
            start,
            end,
            pattern,
            fuzzy,
            partial,
        }
    }

    fn syl(s: &str) -> Syllable {
        Syllable::parse(s).unwrap()
    }

    #[test]
    fn nonexact_count_counts_initial_and_partial_edges_always() {
        let edges = [
            edge(0, 2, SyllablePattern::AnyOf(vec![syl("ni")]), false, false),
            edge(0, 1, SyllablePattern::Initial(Initial::N), false, false),
            edge(0, 3, SyllablePattern::AnyOf(vec![syl("bian")]), false, true),
        ];
        let exact = [Some(syl("ni")), None, None];
        let ctx = SearchCtx {
            bytes: b"",
            edges: &edges,
            exact: &exact,
            from: &[],
            lexicons: &[],
            len: 0,
        };
        assert_eq!(nonexact_count(&ctx, &[0], &[syl("ni")]), 0);
        assert_eq!(nonexact_count(&ctx, &[1], &[]), 1);
        assert_eq!(nonexact_count(&ctx, &[2], &[syl("bian")]), 1);
    }

    #[test]
    fn nonexact_count_counts_a_fuzzy_edge_only_when_the_match_differs_from_its_exact_spelling() {
        let edges = [edge(
            0,
            2,
            SyllablePattern::AnyOf(vec![syl("zi"), syl("zhi")]),
            true,
            false,
        )];
        let exact = [Some(syl("zi"))];
        let ctx = SearchCtx {
            bytes: b"",
            edges: &edges,
            exact: &exact,
            from: &[],
            lexicons: &[],
            len: 0,
        };
        assert_eq!(nonexact_count(&ctx, &[0], &[syl("zi")]), 0);
        assert_eq!(nonexact_count(&ctx, &[0], &[syl("zhi")]), 1);
    }

    #[test]
    fn nonexact_count_sums_over_a_whole_path() {
        let edges = [
            edge(0, 2, SyllablePattern::AnyOf(vec![syl("ni")]), false, false),
            edge(
                2,
                4,
                SyllablePattern::AnyOf(vec![syl("zi"), syl("zhi")]),
                true,
                false,
            ),
            edge(4, 5, SyllablePattern::Initial(Initial::H), false, false),
        ];
        let exact = [Some(syl("ni")), Some(syl("zi")), None];
        let ctx = SearchCtx {
            bytes: b"",
            edges: &edges,
            exact: &exact,
            from: &[],
            lexicons: &[],
            len: 0,
        };
        let path = [0, 1, 2];
        let syllables = [syl("ni"), syl("zhi")];
        assert_eq!(nonexact_count(&ctx, &path, &syllables), 2);
    }

    fn engine_with_converter(script: Script, with_converter: bool) -> Engine {
        let converter: Option<Arc<dyn ScriptConverter>> = if with_converter {
            Some(Arc::new(MemoryConverter::new(
                vec![("头发".to_string(), "頭髮".to_string())],
                vec![],
            )))
        } else {
            None
        };
        let simplifier: Option<Arc<dyn SimplifiedConverter>> = if with_converter {
            Some(Arc::new(MemoryConverter::new(
                vec![("頭髮".to_string(), "头发".to_string())],
                vec![],
            )))
        } else {
            None
        };
        let sources = LexiconSet {
            converter,
            simplifier,
            ..LexiconSet::default()
        };
        let mut engine = Engine::new(EngineConfig::default(), sources).unwrap();
        engine.set_script(script);
        engine
    }

    fn word(text: &str, syllables: &[&str]) -> Piece {
        Piece {
            text: text.to_string(),
            syllables: syllables.iter().map(|s| syl(s)).collect(),
            literal: false,
        }
    }

    #[test]
    fn render_follows_the_script_and_the_converter_that_is_present() {
        let simplified = engine_with_converter(Script::Simplified, true);
        assert_eq!(simplified.render(&[word("頭髮", &["tou", "fa"])]), "头发");

        let traditional = engine_with_converter(Script::Traditional, true);
        assert_eq!(traditional.render(&[word("头发", &["tou", "fa"])]), "頭髮");
        assert_eq!(
            traditional.render(&[word("頭髮", &["tou", "fa"])]),
            "頭髮",
            "C-19: a word with no Simplified-only char is shown as stored"
        );

        let no_converter = engine_with_converter(Script::Traditional, false);
        assert_eq!(no_converter.render(&[word("头发", &["tou", "fa"])]), "头发");
        let no_simplifier = engine_with_converter(Script::Simplified, false);
        assert_eq!(
            no_simplifier.render(&[word("頭髮", &["tou", "fa"])]),
            "頭髮",
            "C-18"
        );
    }

    #[test]
    fn zhe_by_reading_only_changes_a_zhe_that_is_not_read_zhu() {
        assert_eq!(zhe_by_reading("看著", &[syl("kan"), syl("zhe")]), "看着");
        assert_eq!(zhe_by_reading("著作", &[syl("zhu"), syl("zuo")]), "著作");
        assert_eq!(
            zhe_by_reading("著急", &[syl("zhao")]),
            "著急",
            "counts differ: left alone"
        );
    }

    #[test]
    fn apostrophe_matches_multi_syllable_word_without_leaking_separator() {
        let lex = MemoryLexicon::new(
            SourceKind::System,
            vec![
                LexEntry {
                    text: "西安".into(),
                    syllables: vec![syl("xi"), syl("an")],
                    weight: 100,
                    last_used: None,
                },
                LexEntry {
                    text: "先".into(),
                    syllables: vec![syl("xian")],
                    weight: 500,
                    last_used: None,
                },
            ],
        );
        let sources = LexiconSet {
            system: Some(Arc::new(lex)),
            ..LexiconSet::default()
        };
        let mut engine = Engine::new(EngineConfig::default(), sources).unwrap();
        engine.set_learning(true);
        for ch in ['x', 'i', '\'', 'a', 'n'] {
            let key = if ch == '\'' {
                Key::Punct('\'')
            } else {
                Key::Letter(ch)
            };
            engine.handle_key(&KeyEvent {
                key,
                shift: false,
                ctrl: false,
                alt: false,
            });
        }
        let view = engine.view();
        assert_eq!(view.candidates[0].text, "西安");
        let out = engine.handle_key(&KeyEvent {
            key: Key::Space,
            shift: false,
            ctrl: false,
            alt: false,
        });
        assert_eq!(out.commit.as_deref(), Some("西安"));
        assert!(
            out.learn.is_some(),
            "apostrophe separator must not suppress learning"
        );
    }

    #[test]
    fn fewer_words_win_even_with_high_production_weights() {
        let lex = MemoryLexicon::new(
            SourceKind::System,
            vec![
                LexEntry {
                    text: "你".into(),
                    syllables: vec![syl("ni")],
                    weight: 100_000,
                    last_used: None,
                },
                LexEntry {
                    text: "好".into(),
                    syllables: vec![syl("hao")],
                    weight: 100_000,
                    last_used: None,
                },
                LexEntry {
                    text: "你好".into(),
                    syllables: vec![syl("ni"), syl("hao")],
                    weight: 10_000,
                    last_used: None,
                },
            ],
        );
        let sources = LexiconSet {
            system: Some(Arc::new(lex)),
            ..LexiconSet::default()
        };
        let mut engine = Engine::new(EngineConfig::default(), sources).unwrap();
        for ch in ['n', 'i', 'h', 'a', 'o'] {
            engine.handle_key(&KeyEvent {
                key: Key::Letter(ch),
                shift: false,
                ctrl: false,
                alt: false,
            });
        }
        let view = engine.view();
        assert_eq!(view.candidates[0].text, "你好");
        assert_eq!(view.candidates[0].source, SourceKind::System);
    }

    #[test]
    fn ambiguous_64_char_input_stays_bounded() {
        let lex = MemoryLexicon::new(
            SourceKind::System,
            vec![
                LexEntry {
                    text: "安".into(),
                    syllables: vec![syl("an")],
                    weight: 100,
                    last_used: None,
                },
                LexEntry {
                    text: "阿".into(),
                    syllables: vec![syl("a")],
                    weight: 100,
                    last_used: None,
                },
                LexEntry {
                    text: "那".into(),
                    syllables: vec![syl("na")],
                    weight: 100,
                    last_used: None,
                },
            ],
        );
        let sources = LexiconSet {
            system: Some(Arc::new(lex)),
            ..LexiconSet::default()
        };
        let mut engine = Engine::new(EngineConfig::default(), sources).unwrap();
        let start = std::time::Instant::now();
        for ch in "an".repeat(32).chars() {
            engine.handle_key(&KeyEvent {
                key: Key::Letter(ch),
                shift: false,
                ctrl: false,
                alt: false,
            });
        }
        assert!(
            start.elapsed() < std::time::Duration::from_secs(2),
            "64-char ambiguous input took too long: {:?}",
            start.elapsed()
        );
        assert!(!engine.view().candidates.is_empty());
    }

    #[test]
    fn long_syllable_is_not_starved_by_large_prefix_syllable() {
        let mut entries = Vec::new();
        for i in 0..700u32 {
            entries.push(LexEntry {
                text: format!("鱼{i}"),
                syllables: vec![syl("yu")],
                weight: 1000 - i,
                last_used: None,
            });
            entries.push(LexEntry {
                text: format!("机{i}"),
                syllables: vec![syl("ji")],
                weight: 1000 - i,
                last_used: None,
            });
        }
        entries.push(LexEntry {
            text: "月".into(),
            syllables: vec![syl("yue")],
            weight: 66349,
            last_used: None,
        });
        entries.push(LexEntry {
            text: "家".into(),
            syllables: vec![syl("jia")],
            weight: 50000,
            last_used: None,
        });
        let sources = LexiconSet {
            system: Some(Arc::new(MemoryLexicon::new(SourceKind::System, entries))),
            ..LexiconSet::default()
        };
        let mut engine = Engine::new(EngineConfig::default(), sources).unwrap();
        for (input, expected) in [("yue", "月"), ("jia", "家")] {
            for ch in input.chars() {
                engine.handle_key(&KeyEvent {
                    key: Key::Letter(ch),
                    shift: false,
                    ctrl: false,
                    alt: false,
                });
            }
            assert_eq!(
                engine.view().candidates[0].text,
                expected,
                "{input} should not be starved by >512 prefix-syllable entries"
            );
            engine.handle_key(&KeyEvent {
                key: Key::Escape,
                shift: false,
                ctrl: false,
                alt: false,
            });
        }
    }

    #[test]
    fn mixed_runs_convert_their_words_and_never_the_literal_text() {
        // A literal piece breaks a run and stays as typed (C-19, C-18), in both scripts.
        let literal = Piece {
            text: "头".to_string(),
            syllables: Vec::new(),
            literal: true,
        };
        let traditional = engine_with_converter(Script::Traditional, true);
        assert_eq!(
            traditional.render(&[
                word("头发", &["tou", "fa"]),
                literal.clone(),
                word("头发", &["tou", "fa"]),
            ]),
            "頭髮头頭髮"
        );
        let simplified = engine_with_converter(Script::Simplified, true);
        assert_eq!(
            simplified.render(&[
                word("頭髮", &["tou", "fa"]),
                literal,
                word("頭髮", &["tou", "fa"]),
            ]),
            "头发头头发"
        );
    }

    fn press(e: &mut Engine, key: Key, ctrl: bool) -> KeyOutcome {
        e.handle_key(&KeyEvent {
            key,
            shift: false,
            ctrl,
            alt: false,
        })
    }

    fn type_all(e: &mut Engine, input: &str) {
        for ch in input.chars() {
            let key = if ch == '\'' {
                Key::Punct('\'')
            } else {
                Key::Letter(ch)
            };
            press(e, key, false);
        }
    }

    fn xi_an(text: &str) -> LexEntry {
        LexEntry {
            text: text.into(),
            syllables: vec![syl("xi"), syl("an")],
            weight: 100,
            last_used: None,
        }
    }

    fn learning_engine(system: Vec<LexEntry>) -> Engine {
        let lex = MemoryLexicon::new(SourceKind::System, system);
        let sources = LexiconSet {
            system: Some(Arc::new(lex)),
            ..LexiconSet::default()
        };
        let mut engine = Engine::new(EngineConfig::default(), sources).unwrap();
        engine.set_learning(true);
        engine
    }

    #[test]
    fn duplicate_entries_of_one_word_give_one_candidate() {
        // The same text with the same syllables is listed once (C-09, F-15).
        let mut e = learning_engine(vec![xi_an("西安"), xi_an("西安")]);
        type_all(&mut e, "xi'an");
        let view = e.view();
        let count = view.candidates.iter().filter(|c| c.text == "西安").count();
        assert_eq!(count, 1, "the duplicate is removed: {:?}", view.candidates);
    }

    #[test]
    fn a_committed_word_is_learned_and_comes_first_next_time() {
        let mut e = learning_engine(vec![xi_an("西安")]);
        type_all(&mut e, "xi'an");
        let out = press(&mut e, Key::Space, false);
        assert_eq!(out.commit.as_deref(), Some("西安"));
        let rec = out
            .learn
            .expect("C-15: a selection commit of a lexicon word learns");
        assert_eq!(rec.text, "西安");
        assert_eq!(rec.syllables, vec![syl("xi"), syl("an")]);
        type_all(&mut e, "xi'an");
        let view = e.view();
        assert_eq!(view.candidates[0].text, "西安");
        assert_eq!(
            view.candidates[0].source,
            SourceKind::User,
            "the learned entry is the session overlay, shown as user data"
        );
    }

    #[test]
    fn forgetting_a_learned_word_leaves_the_system_entry_as_the_survivor() {
        let mut e = learning_engine(vec![xi_an("西安")]);
        type_all(&mut e, "xi'an");
        press(&mut e, Key::Space, false);
        type_all(&mut e, "xi'an");
        assert_eq!(e.view().candidates[0].source, SourceKind::User);
        let out = press(&mut e, Key::Delete, true);
        let forgotten = out
            .forget
            .expect("Ctrl+Delete forgets the highlighted learned word");
        assert_eq!(forgotten.text, "西安");
        let view = e.view();
        assert_eq!(view.candidates[0].text, "西安");
        assert_eq!(
            view.candidates[0].source,
            SourceKind::System,
            "the system entry is the survivor"
        );
        assert!(
            view.candidates.iter().all(|c| c.source != SourceKind::User),
            "no learned copy remains: {:?}",
            view.candidates
        );
    }
}
