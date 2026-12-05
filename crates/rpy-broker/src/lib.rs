//! `rpy-broker` — the per-user broker (design.md A.5).
//!
//! STUB written by the Phase 1.5 Reviewer so the locked acceptance suite compiles.
//! Every body is `todo!()`.

#![allow(unused_variables)]

use std::fmt;
use std::path::PathBuf;

/// Error type of the broker. Closed taxonomy: E-06, E-11, E-12, E-18, E-21, E-22 (and dict/IPC codes it forwards).
#[derive(Debug)]
pub struct BrokerError {
    _todo: (),
}

impl BrokerError {
    /// The design.md A.11 ID of this error, for example `"E-21"`.
    pub fn code(&self) -> &'static str {
        todo!()
    }
}

impl fmt::Display for BrokerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

impl std::error::Error for BrokerError {}

#[derive(Debug, Clone, PartialEq)]
pub struct BrokerOptions {
    pub data_dir: PathBuf,
    pub shared_dir: PathBuf,
    pub pipe_name: String,
}

pub struct BrokerHandle {
    _todo: (),
}

impl BrokerHandle {
    pub fn shutdown(self) {
        todo!()
    }
}

pub fn start(opts: BrokerOptions) -> Result<BrokerHandle, BrokerError> {
    todo!()
}
