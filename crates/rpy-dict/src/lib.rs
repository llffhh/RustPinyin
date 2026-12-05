//! `rpy-dict` — data files and the user store (design.md A.3).
//!
//! STUB written by the Phase 1.5 Reviewer so the locked acceptance suite compiles.
//! Every body is `todo!()`. The Coder implements the bodies and may add private
//! items and extra public helpers, but must not change or remove the public
//! signatures below (design.md A.1).

#![allow(unused_variables)]

use std::fmt;
use std::path::Path;

#[cfg(feature = "store")]
use rpy_engine::LearnRecord;
use rpy_engine::{LexEntry, LexiconSource, ScriptConverter, SourceKind, Syllable, SyllablePattern};

/// Error type of the dictionary crate. Closed taxonomy: E-03..E-10, E-12.
#[derive(Debug)]
pub struct DictError {
    _todo: (),
}

impl DictError {
    /// The design.md A.11 ID of this error, for example `"E-05"`.
    pub fn code(&self) -> &'static str {
        todo!()
    }
}

impl fmt::Display for DictError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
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

/// Implements `rpy_engine::LexiconSource`.
pub struct CompiledLexicon {
    _todo: (),
}

impl CompiledLexicon {
    pub fn open(path: &Path) -> Result<CompiledLexicon, DictError> {
        todo!()
    }
    pub fn from_bytes(bytes: Vec<u8>) -> Result<CompiledLexicon, DictError> {
        todo!()
    }
    pub fn meta(&self) -> &LexiconMeta {
        todo!()
    }
    pub fn len(&self) -> usize {
        todo!()
    }
    /// Extra helper (not in the contract); clippy's `len_without_is_empty`.
    pub fn is_empty(&self) -> bool {
        todo!()
    }
    pub fn verify_checksum(&self) -> Result<(), DictError> {
        todo!()
    }
}

impl LexiconSource for CompiledLexicon {
    fn kind(&self) -> SourceKind {
        todo!()
    }
    fn lookup(&self, pattern: &[SyllablePattern], out: &mut Vec<LexEntry>) {
        todo!()
    }
    fn has_prefix(&self, pattern: &[SyllablePattern]) -> bool {
        todo!()
    }
}

/// Implements `rpy_engine::ScriptConverter`.
pub struct CompiledConverter {
    _todo: (),
}

impl CompiledConverter {
    pub fn open(path: &Path) -> Result<CompiledConverter, DictError> {
        todo!()
    }
    pub fn from_bytes(bytes: Vec<u8>) -> Result<CompiledConverter, DictError> {
        todo!()
    }
}

impl ScriptConverter for CompiledConverter {
    fn to_traditional(&self, simplified: &str) -> String {
        todo!()
    }
}

pub fn compile_lexicon(meta: &LexiconMeta, entries: &[LexEntry]) -> Result<Vec<u8>, DictError> {
    todo!()
}

pub fn compile_converter(
    meta: &LexiconMeta,
    phrases: &[(String, Vec<String>)],
    chars: &[(char, Vec<char>)],
) -> Result<Vec<u8>, DictError> {
    todo!()
}

#[cfg(feature = "store")]
pub struct UserStore {
    _todo: (),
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
impl UserStore {
    pub fn open(dir: &Path) -> Result<(UserStore, OpenReport), DictError> {
        todo!()
    }
    pub fn learn(&mut self, rec: &LearnRecord, now: u64) -> Result<(), DictError> {
        todo!()
    }
    pub fn forget(&mut self, rec: &LearnRecord) -> Result<bool, DictError> {
        todo!()
    }
    pub fn entries(&self) -> Result<Vec<UserEntry>, DictError> {
        todo!()
    }
    pub fn export(&self, out: &mut dyn std::io::Write) -> Result<usize, DictError> {
        todo!()
    }
    pub fn import(&mut self, input: &mut dyn std::io::BufRead) -> Result<ImportReport, DictError> {
        todo!()
    }
    pub fn clear(&mut self) -> Result<(), DictError> {
        todo!()
    }
    pub fn backup_now(&self, now: u64) -> Result<(), DictError> {
        todo!()
    }
    pub fn restore_latest_backup(&mut self, now: u64) -> Result<u64, DictError> {
        todo!()
    }
    pub fn compile_layer(&self) -> Result<Vec<u8>, DictError> {
        todo!()
    }
}
