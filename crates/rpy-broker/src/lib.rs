//! `rpy-broker` — the per-user broker (design.md A.5, C-39, C-47 to C-54).
//!
//! The broker owns the user store (C-29), publishes the user layer in a read-only named section (C-47),
//! persists the script choice (C-40, C-54) and serves the named pipe (C-46 to C-51). It runs as a
//! GUI-subsystem process with no window (C-52). `start` runs the server on background threads inside this
//! process, so the acceptance suite can start one in-process.

mod log;
mod rules;

#[cfg(windows)]
mod section;
#[cfg(windows)]
mod server;
#[cfg(windows)]
mod service;

use std::fmt;
use std::path::PathBuf;

/// Error type of the broker. Closed taxonomy: E-06, E-11, E-12, E-18, E-21, E-22 (and dict/IPC codes it forwards).
#[derive(Debug)]
pub struct BrokerError {
    code: &'static str,
    detail: String,
}

impl BrokerError {
    pub(crate) fn new(code: &'static str, detail: impl Into<String>) -> BrokerError {
        BrokerError {
            code,
            detail: detail.into(),
        }
    }

    /// The design.md A.11 ID of this error, for example `"E-21"`.
    pub fn code(&self) -> &'static str {
        self.code
    }
}

impl fmt::Display for BrokerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.detail)
    }
}

impl std::error::Error for BrokerError {}

#[derive(Debug, Clone, PartialEq)]
pub struct BrokerOptions {
    pub data_dir: PathBuf,
    pub shared_dir: PathBuf,
    pub pipe_name: String,
}

/// A running broker. `shutdown` stops it and waits for its threads (C-52).
pub struct BrokerHandle {
    #[cfg(windows)]
    running: server::Running,
}

impl BrokerHandle {
    /// Stops the broker: no new connections are accepted and published sections are released.
    pub fn shutdown(self) {
        #[cfg(windows)]
        self.running.shutdown();
    }

    /// Blocks until a Ctl client sends `Shutdown`, then stops the broker. Used by the executable.
    pub fn wait(self) {
        #[cfg(windows)]
        {
            self.running.wait();
            self.running.shutdown();
        }
    }
}

/// Starts a broker: creates the first pipe instance (C-51, E-21), prepares the directories and the default
/// config (C-39, C-52), opens the store, and begins serving.
pub fn start(opts: BrokerOptions) -> Result<BrokerHandle, BrokerError> {
    #[cfg(windows)]
    {
        server::start(opts).map(|running| BrokerHandle { running })
    }
    #[cfg(not(windows))]
    {
        let _ = opts;
        Err(BrokerError::new("E-06", "rpy-broker runs on Windows only"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_display_names_the_code() {
        let e = BrokerError::new("E-21", "already served");
        assert_eq!(e.code(), "E-21");
        assert_eq!(e.to_string(), "E-21: already served");
    }
}
