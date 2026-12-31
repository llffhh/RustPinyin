//! `rpy-dict` — data files and the user store (design.md A.3).
//!
//! Readers (`CompiledLexicon`, `CompiledConverter`) are used in every host process and must be total:
//! every offset and length is checked before use (C-27, INV-08). The user store (feature `store`)
//! is used by the broker only (D-04).

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::io::Read;
use std::path::Path;

/// Maximum `.rpylex` / `.rpyconv` file size read from disk (SEC-17).
const MAX_DICT_FILE_BYTES: u64 = 64 * 1024 * 1024;
/// Maximum trie frontier size during a single pattern walk (SEC-19).
const MAX_FRONTIER_NODES: usize = 1024;

use rpy_engine::{
    LOOKUP_LIMIT, LexEntry, LexiconSource, ScriptConverter, SimplifiedConverter, SourceKind,
    Syllable, SyllablePattern,
};

mod format;
#[cfg(feature = "store")]
mod store;

use format::{CNV_MAGIC, LEX_MAGIC, Reader, Record, Writer};

/// Error type of the dictionary crate. Closed taxonomy: E-03..E-10, E-12.
#[derive(Debug)]
pub struct DictError {
    kind: DictErrorKind,
    detail: String,
}

// Without the `store` feature the user-store variants are never built (the readers and compilers only use the data
// variants), so they are allowed to be dead in that configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(feature = "store"), allow(dead_code))]
pub(crate) enum DictErrorKind {
    DataIo,
    DataFormat,
    DataCorrupt,
    UserStoreIo,
    #[allow(dead_code)]
    UserStoreCorrupt,
    UserStoreVersionTooNew,
    ImportFormat,
    ImportLine,
    EntryInvalid,
}

impl DictError {
    pub(crate) fn new(kind: DictErrorKind, detail: impl Into<String>) -> DictError {
        DictError {
            kind,
            detail: detail.into(),
        }
    }

    /// The design.md A.11 ID of this error, for example `"E-05"`.
    pub fn code(&self) -> &'static str {
        match self.kind {
            DictErrorKind::DataIo => "E-03",
            DictErrorKind::DataFormat => "E-04",
            DictErrorKind::DataCorrupt => "E-05",
            DictErrorKind::UserStoreIo => "E-06",
            DictErrorKind::UserStoreCorrupt => "E-07",
            DictErrorKind::UserStoreVersionTooNew => "E-08",
            DictErrorKind::ImportFormat => "E-09",
            DictErrorKind::ImportLine => "E-10",
            DictErrorKind::EntryInvalid => "E-12",
        }
    }
}

impl fmt::Display for DictError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code(), self.detail)
    }
}

impl std::error::Error for DictError {}

#[derive(Debug, Clone, PartialEq)]
pub struct LexiconMeta {
    pub kind: DataKind,
    pub id: String,
    pub license: String,
    pub source: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DataKind {
    SystemLexicon,
    UserLayer,
    Converter,
}

impl DataKind {
    fn code(self) -> u8 {
        match self {
            DataKind::SystemLexicon => 0,
            DataKind::UserLayer => 1,
            DataKind::Converter => 2,
        }
    }

    fn from_code(c: u8) -> Option<DataKind> {
        match c {
            0 => Some(DataKind::SystemLexicon),
            1 => Some(DataKind::UserLayer),
            2 => Some(DataKind::Converter),
            _ => None,
        }
    }
}

/// Trie node: children by syllable index (sorted), and the entries that end here.
struct Node {
    children: Box<[(u16, u32)]>,
    values: Box<[u32]>,
}

/// Implements `rpy_engine::LexiconSource`.
pub struct CompiledLexicon {
    bytes: Vec<u8>,
    meta: LexiconMeta,
    /// Offset of each entry record, relative to the whole file.
    records: Vec<u32>,
    nodes: Vec<Node>,
}

fn read_bounded(path: &Path, limit: u64) -> Result<Vec<u8>, DictError> {
    let file = std::fs::File::open(path).map_err(|e| {
        DictError::new(
            DictErrorKind::DataIo,
            format!("cannot open {}: {e}", path.display()),
        )
    })?;
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes).map_err(|e| {
        DictError::new(
            DictErrorKind::DataIo,
            format!("cannot read {}: {e}", path.display()),
        )
    })?;
    if bytes.len() as u64 > limit {
        return Err(DictError::new(
            DictErrorKind::DataFormat,
            format!(
                "{} exceeds maximum allowed size ({limit} bytes)",
                path.display()
            ),
        ));
    }
    Ok(bytes)
}

impl CompiledLexicon {
    pub fn open(path: &Path) -> Result<CompiledLexicon, DictError> {
        // Read into an owned bounded buffer rather than exposing an `unsafe` mmap slice to avoid
        // SIGBUS/aliasing UB (F-25) and unbounded OOM reads (SEC-17).
        let bytes = read_bounded(path, MAX_DICT_FILE_BYTES)?;
        Self::build(bytes)
    }

    pub fn from_bytes(bytes: Vec<u8>) -> Result<CompiledLexicon, DictError> {
        Self::build(bytes)
    }

    fn build(bytes: Vec<u8>) -> Result<CompiledLexicon, DictError> {
        let data = bytes.as_slice();
        let (meta, count, body_start) = format::read_lex_header(data)?;
        if !matches!(meta.kind, DataKind::SystemLexicon | DataKind::UserLayer) {
            return Err(DictError::new(
                DictErrorKind::DataFormat,
                "not a lexicon file",
            ));
        }
        format::verify_checksum(data)?;
        let mut r = Reader::at(data, body_start);
        let mut records = Vec::with_capacity(count.min(1 << 20));
        let mut builder: Vec<BTreeMap<u16, u32>> = vec![BTreeMap::new()];
        let mut values: Vec<Vec<u32>> = vec![Vec::new()];
        for i in 0..count {
            let offset = r.pos();
            let rec = format::read_record(&mut r)?;
            records.push(u32::try_from(offset).map_err(|_| corrupt("file too large"))?);
            let mut node = 0usize;
            for s in &rec.syllables {
                let key = s.index();
                let next = match builder[node].get(&key) {
                    Some(n) => *n as usize,
                    None => {
                        builder.push(BTreeMap::new());
                        values.push(Vec::new());
                        let id = builder.len() - 1;
                        builder[node].insert(key, id as u32);
                        id
                    }
                };
                node = next;
            }
            values[node].push(u32::try_from(i).map_err(|_| corrupt("too many entries"))?);
        }
        if !r.is_done() {
            return Err(corrupt("trailing bytes"));
        }
        let nodes = builder
            .into_iter()
            .zip(values)
            .map(|(children, values)| Node {
                children: children.into_iter().collect::<Vec<_>>().into_boxed_slice(),
                values: values.into_boxed_slice(),
            })
            .collect();
        Ok(CompiledLexicon {
            bytes,
            meta,
            records,
            nodes,
        })
    }

    pub fn meta(&self) -> &LexiconMeta {
        &self.meta
    }

    pub fn len(&self) -> usize {
        self.records.len()
    }

    /// Extra helper (not in the contract); clippy's `len_without_is_empty`.
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// Recomputes the checksum of the body and compares it with the header (C-26).
    pub fn verify_checksum(&self) -> Result<(), DictError> {
        format::verify_checksum(&self.bytes)
    }

    fn record(&self, index: u32) -> Option<Record> {
        let off = *self.records.get(index as usize)? as usize;
        format::read_record(&mut Reader::at(&self.bytes, off)).ok()
    }

    /// Nodes reached by walking the pattern from the root, one syllable element per level.
    fn frontier(&self, pattern: &[SyllablePattern]) -> Vec<u32> {
        let mut frontier = vec![0u32];
        for element in pattern {
            let mut next = Vec::new();
            for &id in &frontier {
                let Some(node) = self.nodes.get(id as usize) else {
                    continue;
                };
                match element {
                    SyllablePattern::AnyOf(list) => {
                        for s in list {
                            if let Ok(i) = node.children.binary_search_by_key(&s.index(), |c| c.0) {
                                next.push(node.children[i].1);
                            }
                        }
                    }
                    SyllablePattern::Initial(ini) => {
                        for (syl, child) in node.children.iter() {
                            if Syllable::from_index(*syl).is_some_and(|s| s.initial() == *ini) {
                                next.push(*child);
                                if next.len() >= MAX_FRONTIER_NODES {
                                    break;
                                }
                            }
                        }
                    }
                }
                if next.len() >= MAX_FRONTIER_NODES {
                    break;
                }
            }
            next.sort_unstable();
            next.dedup();
            if next.len() > MAX_FRONTIER_NODES {
                next.truncate(MAX_FRONTIER_NODES);
            }
            if next.is_empty() {
                return next;
            }
            frontier = next;
        }
        frontier
    }
}

fn corrupt(detail: &str) -> DictError {
    DictError::new(DictErrorKind::DataCorrupt, detail)
}

impl LexiconSource for CompiledLexicon {
    fn kind(&self) -> SourceKind {
        match self.meta.kind {
            DataKind::UserLayer => SourceKind::User,
            _ => SourceKind::System,
        }
    }

    fn lookup(&self, pattern: &[SyllablePattern], out: &mut Vec<LexEntry>) {
        let mut considered = 0usize;
        for id in self.frontier(pattern) {
            let Some(node) = self.nodes.get(id as usize) else {
                continue;
            };
            for &rec_index in node.values.iter() {
                if considered >= LOOKUP_LIMIT {
                    return;
                }
                considered += 1;
                if let Some(rec) = self.record(rec_index) {
                    out.push(LexEntry {
                        text: rec.text,
                        syllables: rec.syllables,
                        weight: rec.weight,
                        last_used: rec.last_used,
                    });
                }
            }
        }
    }

    fn has_prefix(&self, pattern: &[SyllablePattern]) -> bool {
        !self.records.is_empty() && !self.frontier(pattern).is_empty()
    }
}

/// Implements `rpy_engine::ScriptConverter`.
pub struct CompiledConverter {
    phrases: HashMap<String, String>,
    chars: HashMap<char, char>,
    max_phrase_chars: usize,
}

impl CompiledConverter {
    pub fn open(path: &Path) -> Result<CompiledConverter, DictError> {
        let bytes = read_bounded(path, MAX_DICT_FILE_BYTES)?;
        Self::from_bytes(bytes)
    }

    pub fn from_bytes(bytes: Vec<u8>) -> Result<CompiledConverter, DictError> {
        let data = bytes.as_slice();
        let (meta, body_start) = format::read_cnv_header(data)?;
        if meta.kind != DataKind::Converter {
            return Err(DictError::new(
                DictErrorKind::DataFormat,
                "not a converter file",
            ));
        }
        format::verify_checksum(data)?;
        let mut r = Reader::at(data, body_start);
        let phrase_count = r.u32()?;
        let mut phrases = HashMap::new();
        let mut max_phrase_chars = 0usize;
        for _ in 0..phrase_count {
            let key = r.str16()?.to_string();
            let n = r.u8()?;
            let mut first = None;
            for _ in 0..n {
                let v = r.str16()?.to_string();
                if first.is_none() {
                    first = Some(v);
                }
            }
            let value = first.ok_or_else(|| corrupt("phrase without a value"))?;
            max_phrase_chars = max_phrase_chars.max(key.chars().count());
            phrases.insert(key, value);
        }
        let char_count = r.u32()?;
        let mut chars = HashMap::new();
        for _ in 0..char_count {
            let key = char::from_u32(r.u32()?).ok_or_else(|| corrupt("bad character"))?;
            let n = r.u8()?;
            let mut first = None;
            for _ in 0..n {
                let v = char::from_u32(r.u32()?).ok_or_else(|| corrupt("bad character"))?;
                if first.is_none() {
                    first = Some(v);
                }
            }
            let value = first.ok_or_else(|| corrupt("character without a value"))?;
            chars.insert(key, value);
        }
        if !r.is_done() {
            return Err(corrupt("trailing bytes"));
        }
        Ok(CompiledConverter {
            phrases,
            chars,
            max_phrase_chars,
        })
    }
}

impl CompiledConverter {
    /// design.md revision 5; `id` is `"s2t"` or `"t2s"`. Phase 1.5 baseline stub (compile only).
    pub fn meta(&self) -> &LexiconMeta {
        todo!("C-27/C-66 (revision 5): CompiledConverter::meta")
    }
}

impl SimplifiedConverter for CompiledConverter {
    /// Phase 1.5 baseline stub (compile only): returns the input unchanged. The Coder implements C-25 here.
    fn to_simplified(&self, traditional: &str) -> String {
        traditional.to_string()
    }
}

impl ScriptConverter for CompiledConverter {
    /// C-25: longest phrase at each position, then the character table, else the char itself.
    fn to_traditional(&self, simplified: &str) -> String {
        let chars: Vec<char> = simplified.chars().collect();
        let mut out = String::with_capacity(simplified.len());
        let mut i = 0;
        while i < chars.len() {
            let longest = self.max_phrase_chars.min(chars.len() - i);
            let mut advanced = false;
            for len in (1..=longest).rev() {
                let key: String = chars[i..i + len].iter().collect();
                if let Some(v) = self.phrases.get(&key) {
                    out.push_str(v);
                    i += len;
                    advanced = true;
                    break;
                }
            }
            if !advanced {
                let c = chars[i];
                out.push(self.chars.get(&c).copied().unwrap_or(c));
                i += 1;
            }
        }
        out
    }
}

/// Encodes a lexicon (`.rpylex`, C-26). Deterministic for the same inputs.
pub fn compile_lexicon(meta: &LexiconMeta, entries: &[LexEntry]) -> Result<Vec<u8>, DictError> {
    if !matches!(meta.kind, DataKind::SystemLexicon | DataKind::UserLayer) {
        return Err(DictError::new(
            DictErrorKind::DataFormat,
            "metadata is not a lexicon kind",
        ));
    }
    let mut w = Writer::new();
    format::write_meta(&mut w, meta)?;
    w.u32(u32::try_from(entries.len()).map_err(|_| corrupt("too many entries"))?);
    for e in entries {
        format::write_record(&mut w, e)?;
    }
    Ok(format::finish(LEX_MAGIC, w.into_inner()))
}

/// Encodes a converter (`.rpyconv`, C-26). Every value is kept; the first is used (C-25).
pub fn compile_converter(
    meta: &LexiconMeta,
    phrases: &[(String, Vec<String>)],
    chars: &[(char, Vec<char>)],
) -> Result<Vec<u8>, DictError> {
    if meta.kind != DataKind::Converter {
        return Err(DictError::new(
            DictErrorKind::DataFormat,
            "metadata is not a converter kind",
        ));
    }
    let mut w = Writer::new();
    format::write_meta(&mut w, meta)?;
    w.u32(u32::try_from(phrases.len()).map_err(|_| corrupt("too many phrases"))?);
    for (key, values) in phrases {
        if values.is_empty() || values.len() > 255 {
            return Err(DictError::new(
                DictErrorKind::DataFormat,
                "phrase needs 1..=255 values",
            ));
        }
        w.str16(key)?;
        w.u8(values.len() as u8);
        for v in values {
            w.str16(v)?;
        }
    }
    w.u32(u32::try_from(chars.len()).map_err(|_| corrupt("too many characters"))?);
    for (key, values) in chars {
        if values.is_empty() || values.len() > 255 {
            return Err(DictError::new(
                DictErrorKind::DataFormat,
                "character needs 1..=255 values",
            ));
        }
        w.u32(u32::from(*key));
        w.u8(values.len() as u8);
        for v in values {
            w.u32(u32::from(*v));
        }
    }
    Ok(format::finish(CNV_MAGIC, w.into_inner()))
}

#[derive(Debug, Clone, PartialEq)]
pub struct UserEntry {
    pub text: String,
    pub syllables: Vec<Syllable>,
    pub count: u32,
    pub last_used: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OpenReport {
    pub recovered: Option<Recovery>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recovery {
    FromBackup { backup_time: u64 },
    Empty,
}

#[derive(Debug)]
pub struct LineError {
    pub line: usize,
    pub error: DictError,
}

#[derive(Debug)]
pub struct ImportReport {
    pub added: usize,
    pub merged: usize,
    pub skipped: Vec<LineError>,
}

#[cfg(feature = "store")]
pub use store::{UserStore, backup_time_of};

#[cfg(test)]
mod sec_tests {
    use super::*;

    #[test]
    fn sec17_read_bounded_rejects_files_over_limit() {
        let path =
            std::env::temp_dir().join(format!("rpy-dict-bounded-{}.bin", std::process::id()));
        std::fs::write(&path, vec![0u8; 64]).unwrap();
        let err = read_bounded(&path, 32).unwrap_err();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(err.kind, DictErrorKind::DataFormat);
    }
}
