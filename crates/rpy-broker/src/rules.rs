//! Portable broker rules: client-kind authorisation (C-48), the Learn rate limit (C-49), path checks
//! (C-49, E-22), wire-record conversion (C-15, E-12), and the atomic `state.toml` write (C-40, C-54).
//! Everything here is pure or touches only the file system, so it is unit-tested on every platform.

use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};

use rpy_core::ipc::{ClientKind, LearnRecordWire, Request};
use rpy_engine::{LearnRecord, Script, Syllable};

/// C-49: the most `Learn` messages one client may send per second.
pub const LEARN_PER_SECOND: u32 = 50;

/// True when a client of this kind may send this request (C-48). `Hello`, `Status`, `GetUserLayer` and `Diag`
/// are open to both kinds.
pub fn kind_allows(kind: ClientKind, req: &Request) -> bool {
    match req {
        Request::Learn { .. } | Request::Forget { .. } | Request::SetScript { .. } => {
            kind == ClientKind::Tip
        }
        Request::Export { .. }
        | Request::Import { .. }
        | Request::Clear
        | Request::RestoreLatestBackup
        | Request::Shutdown => kind == ClientKind::Ctl,
        Request::Hello { .. } | Request::GetUserLayer | Request::Status | Request::Diag { .. } => {
            true
        }
    }
}

/// INV-13 and TB-2/TB-3: the code of a `Diag` that may be logged. Only an A.11 error ID is written: `E-` followed
/// by exactly two digits in E-01..E-30. Any other text (a client's free text, a newline that would forge a log
/// line) is logged as `invalid`. The reply to the client does not change.
pub fn loggable_code(code: &str) -> &str {
    if is_a11_id(code) { code } else { "invalid" }
}

/// True when `code` is an A.11 error ID: `E-` and exactly two digits, in E-01..E-30.
fn is_a11_id(code: &str) -> bool {
    let Some(digits) = code.strip_prefix("E-") else {
        return false;
    };
    if digits.len() != 2 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    matches!(digits.parse::<u32>(), Ok(n) if (1..=30).contains(&n))
}

/// Returns true when a path component is a reserved Windows DOS device name (case-insensitive,
/// ignoring any extension and trailing spaces/dots).
fn is_reserved_dos_device(component: &str) -> bool {
    let trimmed = component.trim_end_matches([' ', '.']);
    let stem = trimmed.split('.').next().unwrap_or(trimmed);
    matches!(
        stem.to_ascii_uppercase().as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "CONIN$"
            | "CONOUT$"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

/// C-49 / E-22: an export or import path must be an absolute local file path. No `\\?\` or `\\.\` prefix,
/// no UNC or mixed-slash network/device path, no `..`, no reserved DOS device name, no `:` after the drive
/// letter (so no alternate data stream), and no relative path.
pub fn valid_local_path(p: &str) -> bool {
    if p.is_empty() || p.bytes().any(|b| b == 0) {
        return false;
    }
    let bytes = p.as_bytes();
    // Require strict Windows drive-letter root `X:\...` or `X:/...` (rejects `\\`, `//`, `\/`, `/\`,
    // `\\?\`, `\\.\`, relative paths, and drive-relative `C:foo.txt`).
    let rest = if bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
    {
        &p[3..]
    } else if cfg!(not(windows)) && p.starts_with('/') && !p.starts_with("//") {
        &p[1..]
    } else {
        return false;
    };
    if rest.is_empty() || rest.contains(':') {
        return false;
    }
    for comp in rest.split(['\\', '/']) {
        if comp == ".." || is_reserved_dos_device(comp) {
            return false;
        }
    }
    true
}

/// Fixed one-second window of `Learn` requests for one client (C-49).
#[derive(Debug)]
pub struct LearnRateLimiter {
    window_start: Option<Instant>,
    count: u32,
}

impl LearnRateLimiter {
    pub fn new() -> LearnRateLimiter {
        LearnRateLimiter {
            window_start: None,
            count: 0,
        }
    }

    /// True when this `Learn` is within the limit. A rejected `Learn` is counted but not stored.
    pub fn allow(&mut self, now: Instant) -> bool {
        match self.window_start {
            Some(start) if now.saturating_duration_since(start) < Duration::from_secs(1) => {}
            _ => {
                self.window_start = Some(now);
                self.count = 0;
            }
        }
        self.count = self.count.saturating_add(1);
        self.count <= LEARN_PER_SECOND
    }
}

impl Default for LearnRateLimiter {
    fn default() -> Self {
        LearnRateLimiter::new()
    }
}

/// Turns a wire record into a `LearnRecord`. An unknown or non-canonical syllable gives `None` (E-12).
/// Text and length rules are checked by the store (C-15).
pub fn record_from_wire(w: &LearnRecordWire) -> Option<LearnRecord> {
    let syllables = w
        .syllables
        .iter()
        .map(|s| Syllable::parse(s))
        .collect::<Option<Vec<Syllable>>>()?;
    Some(LearnRecord {
        text: w.text.clone(),
        syllables,
    })
}

/// `SetScript` values (C-54). Anything else is E-19.
pub fn script_from_wire(s: &str) -> Option<Script> {
    match s {
        "simplified" => Some(Script::Simplified),
        "traditional" => Some(Script::Traditional),
        _ => None,
    }
}

/// The name written to `state.toml` and reported by `Status`.
pub fn script_name(s: Script) -> &'static str {
    match s {
        Script::Simplified => "simplified",
        Script::Traditional => "traditional",
    }
}

/// C-40 / C-54: writes `state.toml` through a temporary file and a rename, so a reader sees the old file or the
/// new one, never a part.
pub fn write_state_atomic(shared_dir: &Path, script: Script) -> std::io::Result<()> {
    std::fs::create_dir_all(shared_dir)?;
    let tmp = shared_dir.join("state.toml.tmp");
    let text = rpy_core::state_to_toml(&rpy_core::UserState { script });
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, shared_dir.join("state.toml"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wire(text: &str, syl: &[&str]) -> LearnRecordWire {
        LearnRecordWire {
            text: text.into(),
            syllables: syl.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn authorisation_by_kind() {
        let learn = Request::Learn {
            record: wire("你", &["ni"]),
        };
        assert!(kind_allows(ClientKind::Tip, &learn));
        assert!(!kind_allows(ClientKind::Ctl, &learn));
        let set = Request::SetScript {
            script: "traditional".into(),
        };
        assert!(kind_allows(ClientKind::Tip, &set));
        assert!(!kind_allows(ClientKind::Ctl, &set));
        for r in [
            Request::Export { path: "x".into() },
            Request::Import { path: "x".into() },
            Request::Clear,
            Request::RestoreLatestBackup,
            Request::Shutdown,
        ] {
            assert!(kind_allows(ClientKind::Ctl, &r), "{r:?}");
            assert!(!kind_allows(ClientKind::Tip, &r), "{r:?}");
        }
        for r in [
            Request::Status,
            Request::GetUserLayer,
            Request::Diag {
                code: "E-05".into(),
                count: 1,
            },
        ] {
            assert!(kind_allows(ClientKind::Tip, &r) && kind_allows(ClientKind::Ctl, &r));
        }
    }

    #[test]
    fn paths_must_be_absolute_local_files() {
        assert!(valid_local_path(r"C:\Users\x\dict.txt"));
        assert!(valid_local_path(r"D:\a\b.txt"));
        for bad in [
            "",
            "relative.txt",
            r"..\up.txt",
            r"\\?\C:\x.txt",
            r"\\.\C:\x.txt",
            r"\\server\share\x.txt",
            r"C:\x.txt:stream",
            r"C:x.txt",
            "//server/share/x.txt",
            r"\/server\share\x.txt",
            r"/\.\PIPE\x",
            r"\/?\C:\x.txt",
            r"C:\tmp\..\x.txt",
            r"C:\tmp\CON",
            r"C:\NUL",
            r"C:\COM1.txt",
            r"C:\lpt9.dat",
        ] {
            assert!(!valid_local_path(bad), "{bad:?} must be rejected");
        }
    }

    #[test]
    fn rate_limiter_allows_fifty_per_second() {
        let mut l = LearnRateLimiter::new();
        let t0 = Instant::now();
        let allowed = (0..60).filter(|_| l.allow(t0)).count();
        assert_eq!(allowed, 50, "C-49: 50 per second");
        let later = t0 + Duration::from_millis(1000);
        assert!(l.allow(later), "a new window starts after one second");
    }

    #[test]
    fn rate_limiter_handles_clock_going_backwards() {
        let mut l = LearnRateLimiter::new();
        let t0 = Instant::now() + Duration::from_secs(10);
        assert!(l.allow(t0));
        // An earlier instant must not panic and counts in the current window.
        assert!(l.allow(t0 - Duration::from_secs(5)));
    }

    #[test]
    fn wire_records_convert_or_fail() {
        let ok = record_from_wire(&wire("你好", &["ni", "hao"])).expect("valid");
        assert_eq!(ok.text, "你好");
        assert_eq!(ok.syllables.len(), 2);
        assert!(record_from_wire(&wire("你", &["xx"])).is_none());
        assert!(record_from_wire(&wire("你", &["NI"])).is_none());
        assert!(record_from_wire(&wire("你", &["ni3"])).is_none());
    }

    #[test]
    fn scripts_round_trip_names() {
        assert_eq!(script_from_wire("simplified"), Some(Script::Simplified));
        assert_eq!(script_from_wire("traditional"), Some(Script::Traditional));
        assert_eq!(script_from_wire("klingon"), None);
        assert_eq!(script_name(Script::Traditional), "traditional");
    }

    #[test]
    fn state_write_is_atomic_and_leaves_no_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        write_state_atomic(dir.path(), Script::Traditional).unwrap();
        let text = std::fs::read_to_string(dir.path().join("state.toml")).unwrap();
        assert_eq!(
            rpy_core::parse_state(&text).unwrap().script,
            Script::Traditional
        );
        write_state_atomic(dir.path(), Script::Simplified).unwrap();
        let text = std::fs::read_to_string(dir.path().join("state.toml")).unwrap();
        assert_eq!(
            rpy_core::parse_state(&text).unwrap().script,
            Script::Simplified
        );
        let mut names: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, ["state.toml"]);
    }

    #[test]
    fn a11_ids_are_logged_as_they_are() {
        assert_eq!(loggable_code("E-01"), "E-01");
        assert_eq!(loggable_code("E-25"), "E-25");
        assert_eq!(loggable_code("E-30"), "E-30");
    }

    #[test]
    fn ids_outside_the_taxonomy_are_logged_as_invalid() {
        for bad in [
            "E-00",
            "E-31",
            "E-99",
            "E-1",
            "E-001",
            "E-",
            "e-25",
            "E25",
            "",
            "E-2a",
            " E-25",
            "E-25\n",
            "E-25 forged",
            "E-+5",
        ] {
            assert_eq!(loggable_code(bad), "invalid", "code {bad:?}");
        }
    }

    #[test]
    fn free_text_with_a_newline_is_never_passed_through() {
        assert_eq!(loggable_code("canary\nE-25"), "invalid");
    }
}
