//! IPC protocol between the TIP / `rpy-ctl` and the broker (design.md A.5, C-46–C-50).
//!
//! STUB written by the Phase 1.5 Reviewer so the locked acceptance suite compiles.
//! The message types are complete; function bodies are `todo!()`.

#![allow(unused_variables)]

use std::fmt;

use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u32 = 1;

/// Error type of the IPC layer. Closed taxonomy: E-16, E-17, E-19, E-20.
#[derive(Debug)]
pub struct IpcError {
    _todo: (),
}

impl IpcError {
    /// The design.md A.11 ID of this error, for example `"E-19"`.
    pub fn code(&self) -> &'static str {
        todo!()
    }
}

impl fmt::Display for IpcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

impl std::error::Error for IpcError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClientKind {
    Tip,
    Ctl,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Request {
    Hello { protocol: u32, kind: ClientKind },
    Learn { record: LearnRecordWire },
    Forget { record: LearnRecordWire },
    SetScript { script: String },
    GetUserLayer,
    Export { path: String },
    Import { path: String },
    Clear,
    RestoreLatestBackup,
    Status,
    Shutdown,
    Diag { code: String, count: u32 },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Response {
    Welcome {
        protocol: u32,
        generation: u64,
    },
    UserLayer {
        generation: u64,
        mapping: String,
        size: u64,
    },
    UserLayerChanged {
        generation: u64,
    },
    Exported {
        entries: usize,
    },
    Imported {
        added: usize,
        merged: usize,
        skipped: usize,
        first_errors: Vec<(usize, String)>,
    },
    Cleared,
    Restored {
        backup_time: u64,
    },
    Status {
        entries: usize,
        generation: u64,
        learning: bool,
        script: String,
        last_error: Option<String>,
        last_backup: Option<u64>,
        recovered: Option<String>,
        config_error: Option<String>,
    },
    Ok,
    Error {
        code: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearnRecordWire {
    pub text: String,
    pub syllables: Vec<String>,
}

pub fn encode_frame(msg: &impl Serialize) -> Result<Vec<u8>, IpcError> {
    todo!()
}

pub fn decode_frame<T: serde::de::DeserializeOwned>(buf: &[u8]) -> Result<T, IpcError> {
    todo!()
}

/// Includes the user SID and the session id.
pub fn default_pipe_name() -> String {
    todo!()
}

pub struct Client {
    _todo: (),
}

impl Client {
    pub fn connect(
        pipe_name: &str,
        kind: ClientKind,
        timeout_ms: u32,
    ) -> Result<(Client, u64), IpcError> {
        todo!()
    }
    pub fn request(&mut self, req: &Request, timeout_ms: u32) -> Result<Response, IpcError> {
        todo!()
    }
    pub fn poll_notification(&mut self) -> Option<Response> {
        todo!()
    }
}
