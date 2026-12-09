//! The broker log: `data\logs\broker.log`, rotated at 1 MiB and kept as three older files (C-53, INV-13).
//! Lines carry an event name, error codes and counts only. Typed text, learned text and paths from
//! clients are never written here.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// Rotation threshold, in bytes.
pub const ROTATE_BYTES: u64 = 1024 * 1024;
/// Older files kept: `broker.log.1` to `broker.log.3`.
pub const KEEP: u32 = 3;

pub struct Log {
    dir: PathBuf,
    file: Mutex<()>,
}

impl Log {
    /// A logger writing into `dir` (created on first write).
    pub fn new(dir: &Path) -> Log {
        Log {
            dir: dir.to_path_buf(),
            file: Mutex::new(()),
        }
    }

    pub fn path(&self) -> PathBuf {
        self.dir.join("broker.log")
    }

    /// Appends one line: `<unix seconds> <event> <detail>`. Failures are ignored: logging never stops the broker.
    pub fn event(&self, event: &str, detail: &str) {
        let Ok(_guard) = self.file.lock() else {
            return;
        };
        let _ = self.write_line(event, detail);
    }

    fn write_line(&self, event: &str, detail: &str) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        let path = self.path();
        if std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0) >= ROTATE_BYTES {
            rotate(&self.dir)?;
        }
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let mut f: File = OpenOptions::new().create(true).append(true).open(&path)?;
        writeln!(f, "{secs} {event} {detail}")
    }
}

/// Shifts `broker.log.N` to `broker.log.N+1`, drops the oldest, and moves `broker.log` to `.1`.
fn rotate(dir: &Path) -> std::io::Result<()> {
    let _ = std::fs::remove_file(dir.join(format!("broker.log.{KEEP}")));
    for n in (1..KEEP).rev() {
        let from = dir.join(format!("broker.log.{n}"));
        if from.exists() {
            std::fs::rename(&from, dir.join(format!("broker.log.{}", n + 1)))?;
        }
    }
    std::fs::rename(dir.join("broker.log"), dir.join("broker.log.1"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appends_event_lines() {
        let dir = tempfile::tempdir().unwrap();
        let log = Log::new(&dir.path().join("logs"));
        log.event("start", "pipe ok");
        log.event("learn", "code=E-12");
        let text = std::fs::read_to_string(log.path()).unwrap();
        assert_eq!(text.lines().count(), 2);
        assert!(text.contains(" start pipe ok"));
        assert!(text.contains(" learn code=E-12"));
    }

    #[test]
    fn rotates_at_one_mebibyte_and_keeps_three() {
        let dir = tempfile::tempdir().unwrap();
        let logs = dir.path().join("logs");
        std::fs::create_dir_all(&logs).unwrap();
        let log = Log::new(&logs);
        let big = "x".repeat(ROTATE_BYTES as usize);
        for generation in 0..5 {
            std::fs::write(log.path(), &big).unwrap();
            log.event("fill", &format!("n={generation}"));
        }
        assert!(logs.join("broker.log").is_file());
        for n in 1..=KEEP {
            assert!(
                logs.join(format!("broker.log.{n}")).is_file(),
                "broker.log.{n} exists"
            );
        }
        assert!(
            !logs.join(format!("broker.log.{}", KEEP + 1)).exists(),
            "at most three older files"
        );
    }
}
