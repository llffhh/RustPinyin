//! `rpy-dict` — data files and the user store (design.md A.3).
//!
//! Readers (`CompiledLexicon`, `CompiledConverter`) are used in every host process and must be total:
//! every offset and length is checked before use (C-27, INV-08). They keep a compact form in memory and
//! drop the file bytes after loading (C-101, D-13). The user store (feature `store`) is used by the broker only (D-04).

use std::fmt;
use std::io::Read;
use std::path::Path;

/// Maximum `.rpylex` / `.rpyconv` file size read from disk (SEC-17).
pub(crate) const MAX_DICT_FILE_BYTES: u64 = 64 * 1024 * 1024;

use rpy_engine::{LexEntry, LexiconSource, SourceKind, Syllable, SyllablePattern};

mod converter;
mod format;
mod lexicon;
#[cfg(feature = "store")]
mod store;

pub use converter::CompiledConverter;
use format::{CNV_MAGIC, LEX_MAGIC, Writer};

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

/// Implements `rpy_engine::LexiconSource`. The entries are kept sorted and compact (C-101, INV-23).
pub struct CompiledLexicon {
    meta: LexiconMeta,
    store: lexicon::Store,
}

pub(crate) fn read_bounded(path: &Path, limit: u64) -> Result<Vec<u8>, DictError> {
    let file = std::fs::File::open(path).map_err(|e| {
        DictError::new(
            DictErrorKind::DataIo,
            format!("cannot open {}: {e}", path.display()),
        )
    })?;
    // One allocation of the file's size: no doubling while reading (C-101).
    let size = file.metadata().map(|m| m.len()).unwrap_or(0);
    let capacity = usize::try_from(size.min(limit) + 1).unwrap_or(0);
    let mut bytes = Vec::with_capacity(capacity);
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
        let bytes = read_bounded(path, MAX_DICT_FILE_BYTES)?;
        Self::from_bytes(bytes)
    }

    /// Checks the header, the body checksum (C-27) and every record, then keeps only the compact form.
    pub fn from_bytes(bytes: Vec<u8>) -> Result<CompiledLexicon, DictError> {
        let data = bytes.as_slice();
        let (meta, count, body_start) = format::read_lex_header(data)?;
        if !matches!(meta.kind, DataKind::SystemLexicon | DataKind::UserLayer) {
            return Err(DictError::new(
                DictErrorKind::DataFormat,
                "not a lexicon file",
            ));
        }
        format::verify_checksum(data)?;
        let store = lexicon::Store::build(data, count, body_start)?;
        Ok(CompiledLexicon { meta, store })
    }

    pub fn meta(&self) -> &LexiconMeta {
        &self.meta
    }

    pub fn len(&self) -> usize {
        self.store.len()
    }

    /// Extra helper (not in the contract); clippy's `len_without_is_empty`.
    pub fn is_empty(&self) -> bool {
        self.store.len() == 0
    }

    /// The body checksum was checked by `open` and `from_bytes` before they returned (C-27), so a loaded lexicon
    /// has nothing left to report.
    pub fn verify_checksum(&self) -> Result<(), DictError> {
        Ok(())
    }
}

impl LexiconSource for CompiledLexicon {
    fn kind(&self) -> SourceKind {
        match self.meta.kind {
            DataKind::UserLayer => SourceKind::User,
            _ => SourceKind::System,
        }
    }

    /// Entries whose syllables match the pattern element by element, as many as given, up to the lookup limit
    /// (C-23). The order is the sorted order of the store, the same on every call.
    fn lookup(&self, pattern: &[SyllablePattern], out: &mut Vec<LexEntry>) {
        let store = &self.store;
        let n = pattern.len();
        let mut pushed = 0usize;
        store.search(pattern, &mut |lo, hi| {
            let end = store.exact_end(lo, hi, n);
            for i in lo..end {
                if pushed >= rpy_engine::LOOKUP_LIMIT {
                    return true;
                }
                if let Some(entry) = store.entry(i) {
                    out.push(entry);
                    pushed += 1;
                }
            }
            pushed >= rpy_engine::LOOKUP_LIMIT
        });
    }

    fn has_prefix(&self, pattern: &[SyllablePattern]) -> bool {
        self.store.search(pattern, &mut |lo, hi| lo < hi)
    }
}

fn corrupt(detail: &str) -> DictError {
    DictError::new(DictErrorKind::DataCorrupt, detail)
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
