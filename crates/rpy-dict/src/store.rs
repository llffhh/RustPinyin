//! The learned user dictionary (design.md C-29 to C-36). SQLite in WAL mode; the broker is the only writer (INV-12).
//!
//! The store file is `userdict.sqlite3` under the store directory. Backups go to `backup/`, corrupt
//! files to `corrupt/` and replaced files to `replaced/` (B.4). Nothing is deleted except the
//! three-newest pruning of backups.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rpy_engine::{LearnRecord, LexEntry, Syllable};
use rusqlite::{Connection, OptionalExtension, params};

use crate::format::{Writer, finish, write_record};
use crate::{
    DataKind, DictError, DictErrorKind, ImportReport, LexiconMeta, LineError, OpenReport, Recovery,
    UserEntry,
};

const DB_NAME: &str = "userdict.sqlite3";
const SCHEMA_VERSION: i64 = 1;
/// C-30: above this many entries the store evicts.
const MAX_ENTRIES: i64 = 200_000;
/// C-33: backups kept.
const BACKUPS_KEPT: usize = 3;
/// C-35: import files over this size are rejected (E-09).
const IMPORT_LIMIT: u64 = 50 * 1024 * 1024;
/// C-34: the first line of an export and a required import header.
const HEADER: &str = "# rustpinyin-userdict v1";
/// C-15: learned text is 1..=32 chars.
const TEXT_MAX_CHARS: usize = 32;
/// C-35: 1..=32 syllables per line.
const SYLLABLES_MAX: usize = 32;

fn io_error(e: impl std::fmt::Display) -> DictError {
    DictError::new(DictErrorKind::UserStoreIo, e.to_string())
}

fn sql_error(e: rusqlite::Error) -> DictError {
    DictError::new(DictErrorKind::UserStoreIo, e.to_string())
}

fn invalid(detail: impl Into<String>) -> DictError {
    DictError::new(DictErrorKind::EntryInvalid, detail)
}

/// C-15 checks for a learn or forget record (E-12).
fn validate(rec: &LearnRecord) -> Result<(), DictError> {
    let chars = rec.text.chars().count();
    if chars == 0 || chars > TEXT_MAX_CHARS {
        return Err(invalid("text must be 1..=32 chars"));
    }
    if rec.syllables.is_empty() || rec.syllables.len() > SYLLABLES_MAX {
        return Err(invalid("syllable count must be 1..=32"));
    }
    if rec.text.chars().any(|c| c.is_control()) {
        return Err(invalid("text has control characters"));
    }
    Ok(())
}

fn syllable_key(syllables: &[Syllable]) -> String {
    syllables
        .iter()
        .map(|s| s.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

fn now_stamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// `userdict-<20 digit time>.sqlite3` under `dir`, with the time parsed back out.
fn backup_name(time: u64) -> String {
    format!("userdict-{time:020}.sqlite3")
}

fn parse_backup_time(name: &str) -> Option<u64> {
    let digits = name.strip_prefix("userdict-")?.strip_suffix(".sqlite3")?;
    digits.parse::<u64>().ok()
}

/// Backups in `dir/backup`, newest first.
fn list_backups(dir: &Path) -> Vec<(u64, PathBuf)> {
    let mut out: Vec<(u64, PathBuf)> = match std::fs::read_dir(dir.join("backup")) {
        Ok(rd) => rd
            .flatten()
            .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                parse_backup_time(&name).map(|t| (t, e.path()))
            })
            .collect(),
        Err(_) => Vec::new(),
    };
    out.sort_by_key(|a| std::cmp::Reverse(a.0));
    out
}

/// Moves the store file and its WAL and shared-memory files into `dest_dir`, under a stamped name.
fn move_store_files(dir: &Path, dest_dir: &Path, stamp: u64) -> Result<(), DictError> {
    for suffix in ["", "-wal", "-shm"] {
        let src = dir.join(format!("{DB_NAME}{suffix}"));
        if !src.exists() {
            continue;
        }
        std::fs::create_dir_all(dest_dir).map_err(io_error)?;
        let mut dest = dest_dir.join(format!("userdict-{stamp:020}.sqlite3{suffix}"));
        let mut n = 1;
        while dest.exists() {
            dest = dest_dir.join(format!("userdict-{stamp:020}-{n}.sqlite3{suffix}"));
            n += 1;
        }
        std::fs::rename(&src, &dest).map_err(io_error)?;
    }
    Ok(())
}

/// Why opening the store file failed.
enum OpenFailure {
    /// E-08: the schema is newer than this build. The file was not touched.
    TooNew,
    /// E-07: the file cannot be read or fails the integrity check.
    Corrupt,
    /// E-06: an I/O error other than corruption.
    Io(DictError),
}

/// Maps a rusqlite error during open/check to `Corrupt` only for actual corruption codes, keeping busy,
/// lock, and permission errors as `Io` so a valid database is never moved to `corrupt/` (F-26).
fn classify_open_error(e: rusqlite::Error) -> OpenFailure {
    use rusqlite::ErrorCode;
    match &e {
        rusqlite::Error::SqliteFailure(err, _)
            if matches!(
                err.code,
                ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt
            ) =>
        {
            OpenFailure::Corrupt
        }
        _ => OpenFailure::Io(sql_error(e)),
    }
}

/// Validates a backup file read-only without modifying it (F-17).
fn validate_backup(path: &Path) -> Result<(), OpenFailure> {
    let conn = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(classify_open_error)?;
    let version: i64 = conn
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .map_err(classify_open_error)?;
    if version > SCHEMA_VERSION {
        return Err(OpenFailure::TooNew);
    }
    let check: String = conn
        .query_row("PRAGMA quick_check", [], |r| r.get(0))
        .map_err(classify_open_error)?;
    if check != "ok" {
        return Err(OpenFailure::Corrupt);
    }
    Ok(())
}

/// Opens an existing store file or creates a fresh one. Never modifies a file that is too new.
fn open_file(db: &Path) -> Result<Connection, OpenFailure> {
    let conn = Connection::open(db).map_err(classify_open_error)?;
    let version: i64 = conn
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .map_err(classify_open_error)?;
    if version > SCHEMA_VERSION {
        return Err(OpenFailure::TooNew);
    }
    let check: String = conn
        .query_row("PRAGMA quick_check", [], |r| r.get(0))
        .map_err(classify_open_error)?;
    if check != "ok" {
        return Err(OpenFailure::Corrupt);
    }
    if version == 0 {
        init_schema(&conn).map_err(OpenFailure::Io)?;
    }
    let _: String = conn
        .query_row("PRAGMA journal_mode=WAL", [], |r| r.get(0))
        .map_err(|e| OpenFailure::Io(sql_error(e)))?;
    Ok(conn)
}

fn init_schema(conn: &Connection) -> Result<(), DictError> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS entries (
             text TEXT NOT NULL,
             syllables TEXT NOT NULL,
             count INTEGER NOT NULL,
             last_used INTEGER NOT NULL,
             created INTEGER NOT NULL,
             PRIMARY KEY (text, syllables)
         );",
    )
    .map_err(sql_error)?;
    conn.pragma_update(None, "user_version", SCHEMA_VERSION)
        .map_err(sql_error)?;
    Ok(())
}

/// A parsed import line (C-35).
struct ImportRow {
    text: String,
    syllables: Vec<Syllable>,
    count: u32,
    last_used: u64,
}

fn parse_import_line(line: &str) -> Result<ImportRow, String> {
    let cols: Vec<&str> = line.split('\t').collect();
    if cols.len() != 4 {
        return Err("expected four tab-separated columns".into());
    }
    let text = cols[0];
    if text.is_empty() {
        return Err("empty text".into());
    }
    if text.chars().count() > TEXT_MAX_CHARS {
        return Err("text longer than 32 chars".into());
    }
    if text.chars().any(|c| c.is_control()) {
        return Err("control character in text".into());
    }
    let mut syllables = Vec::new();
    for token in cols[1].split_whitespace() {
        syllables
            .push(Syllable::parse(token).ok_or_else(|| format!("invalid syllable {token:?}"))?);
    }
    if syllables.is_empty() || syllables.len() > SYLLABLES_MAX {
        return Err("syllable count must be 1..=32".into());
    }
    let count: u32 = cols[2]
        .parse()
        .map_err(|_| "count does not parse".to_string())?;
    let last_used: u64 = cols[3]
        .parse()
        .map_err(|_| "time does not parse".to_string())?;
    Ok(ImportRow {
        text: text.to_string(),
        syllables,
        count,
        last_used,
    })
}

/// The learned user dictionary. Owned by the broker only (C-29).
pub struct UserStore {
    dir: PathBuf,
    conn: Connection,
}

impl UserStore {
    /// Opens the store under `dir`, creating it when missing. A corrupt store is moved to `corrupt/`
    /// and replaced from the newest backup, or by an empty store (C-32).
    pub fn open(dir: &Path) -> Result<(UserStore, OpenReport), DictError> {
        std::fs::create_dir_all(dir).map_err(io_error)?;
        let db = dir.join(DB_NAME);
        match open_file(&db) {
            Ok(conn) => Ok((
                UserStore {
                    dir: dir.to_path_buf(),
                    conn,
                },
                OpenReport { recovered: None },
            )),
            Err(OpenFailure::TooNew) => Err(DictError::new(
                DictErrorKind::UserStoreVersionTooNew,
                "the store schema is newer than this build",
            )),
            Err(OpenFailure::Io(e)) => Err(e),
            Err(OpenFailure::Corrupt) => {
                let stamp = now_stamp();
                move_store_files(dir, &dir.join("corrupt"), stamp)?;
                // Try backups newest-to-oldest, falling through any corrupt backup (F-26).
                for (time, path) in list_backups(dir) {
                    if validate_backup(&path).is_err() {
                        continue;
                    }
                    if std::fs::copy(&path, &db).is_err() {
                        continue;
                    }
                    if let Ok(conn) = open_file(&db) {
                        return Ok((
                            UserStore {
                                dir: dir.to_path_buf(),
                                conn,
                            },
                            OpenReport {
                                recovered: Some(Recovery::FromBackup { backup_time: time }),
                            },
                        ));
                    }
                    let _ = std::fs::remove_file(&db);
                }
                let conn = Connection::open(&db).map_err(sql_error)?;
                init_schema(&conn)?;
                let _: String = conn
                    .query_row("PRAGMA journal_mode=WAL", [], |r| r.get(0))
                    .map_err(sql_error)?;
                Ok((
                    UserStore {
                        dir: dir.to_path_buf(),
                        conn,
                    },
                    OpenReport {
                        recovered: Some(Recovery::Empty),
                    },
                ))
            }
        }
    }

    /// C-30: insert or increment, evicting above 200,000 entries.
    pub fn learn(&mut self, rec: &LearnRecord, now: u64) -> Result<(), DictError> {
        validate(rec)?;
        let key = syllable_key(&rec.syllables);
        let now_i = i64::try_from(now).map_err(|_| io_error("time out of range"))?;
        let tx = self.conn.transaction().map_err(sql_error)?;
        let existing: Option<(i64, i64)> = tx
            .query_row(
                "SELECT count, last_used FROM entries WHERE text = ?1 AND syllables = ?2",
                params![rec.text, key],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(sql_error)?;
        match existing {
            Some((count, last)) => {
                let count = count
                    .clamp(0, i64::from(u32::MAX))
                    .saturating_add(1)
                    .min(i64::from(u32::MAX));
                tx.execute(
                    "UPDATE entries SET count = ?3, last_used = ?4 WHERE text = ?1 AND syllables = ?2",
                    params![rec.text, key, count, last.max(now_i)],
                )
                .map_err(sql_error)?;
            }
            None => {
                tx.execute(
                    "INSERT INTO entries (text, syllables, count, last_used, created) VALUES (?1, ?2, 1, ?3, ?3)",
                    params![rec.text, key, now_i],
                )
                .map_err(sql_error)?;
            }
        }
        let total: i64 = tx
            .query_row("SELECT COUNT(*) FROM entries", [], |r| r.get(0))
            .map_err(sql_error)?;
        if total > MAX_ENTRIES {
            tx.execute(
                "DELETE FROM entries WHERE rowid IN (
                     SELECT rowid FROM entries ORDER BY count ASC, last_used ASC LIMIT ?1)",
                params![total - MAX_ENTRIES],
            )
            .map_err(sql_error)?;
        }
        tx.commit().map_err(sql_error)
    }

    /// C-31: removes the entry, and reports whether it existed.
    pub fn forget(&mut self, rec: &LearnRecord) -> Result<bool, DictError> {
        validate(rec)?;
        let n = self
            .conn
            .execute(
                "DELETE FROM entries WHERE text = ?1 AND syllables = ?2",
                params![rec.text, syllable_key(&rec.syllables)],
            )
            .map_err(sql_error)?;
        Ok(n > 0)
    }

    pub fn entries(&self) -> Result<Vec<UserEntry>, DictError> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT text, syllables, count, last_used FROM entries ORDER BY text, syllables",
            )
            .map_err(sql_error)?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                ))
            })
            .map_err(sql_error)?;
        let mut out = Vec::new();
        for row in rows {
            let (text, key, count, last) = row.map_err(sql_error)?;
            let syllables = key
                .split_whitespace()
                .filter_map(Syllable::parse)
                .collect::<Vec<_>>();
            out.push(UserEntry {
                text,
                syllables,
                count: if count < 0 {
                    0
                } else {
                    u32::try_from(count).unwrap_or(u32::MAX)
                },
                last_used: u64::try_from(last).unwrap_or(0),
            });
        }
        Ok(out)
    }

    /// C-34: writes the export. Returns the number of entries written.
    pub fn export(&self, out: &mut dyn std::io::Write) -> Result<usize, DictError> {
        let entries = self.entries()?;
        writeln!(out, "{HEADER}").map_err(io_error)?;
        for e in &entries {
            writeln!(
                out,
                "{}\t{}\t{}\t{}",
                e.text,
                syllable_key(&e.syllables),
                e.count,
                e.last_used
            )
            .map_err(io_error)?;
        }
        Ok(entries.len())
    }

    /// C-35: reads the export format, merging in one transaction. Bad lines are skipped and reported.
    pub fn import(&mut self, input: &mut dyn std::io::BufRead) -> Result<ImportReport, DictError> {
        let mut bytes = Vec::new();
        (&mut *input)
            .take(IMPORT_LIMIT + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| {
                DictError::new(DictErrorKind::ImportFormat, format!("cannot read: {e}"))
            })?;
        if bytes.len() as u64 > IMPORT_LIMIT {
            return Err(DictError::new(
                DictErrorKind::ImportFormat,
                "import file is larger than 50 MiB",
            ));
        }
        let text = std::str::from_utf8(&bytes)
            .map_err(|_| DictError::new(DictErrorKind::ImportFormat, "import file is not UTF-8"))?;
        let mut lines: Vec<&str> = text
            .split('\n')
            .map(|l| l.strip_suffix('\r').unwrap_or(l))
            .collect();
        if lines.last() == Some(&"") {
            lines.pop();
        }
        if lines.first().copied() != Some(HEADER) {
            return Err(DictError::new(
                DictErrorKind::ImportFormat,
                "missing header line",
            ));
        }

        let mut rows = Vec::new();
        let mut skipped = Vec::new();
        for (i, line) in lines.iter().enumerate().skip(1) {
            let number = i + 1;
            match parse_import_line(line) {
                Ok(row) => rows.push(row),
                Err(detail) => skipped.push(LineError {
                    line: number,
                    error: DictError::new(DictErrorKind::ImportLine, detail),
                }),
            }
        }

        let mut added = 0usize;
        let mut merged = 0usize;
        let tx = self.conn.transaction().map_err(sql_error)?;
        for row in &rows {
            let key = syllable_key(&row.syllables);
            let existing: Option<(i64, i64)> = tx
                .query_row(
                    "SELECT count, last_used FROM entries WHERE text = ?1 AND syllables = ?2",
                    params![row.text, key],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(sql_error)?;
            let last_i = i64::try_from(row.last_used).unwrap_or(i64::MAX);
            match existing {
                Some((count, last)) => {
                    let count = count
                        .clamp(0, i64::from(u32::MAX))
                        .saturating_add(i64::from(row.count))
                        .min(i64::from(u32::MAX));
                    tx.execute(
                        "UPDATE entries SET count = ?3, last_used = ?4 WHERE text = ?1 AND syllables = ?2",
                        params![row.text, key, count, last.max(last_i)],
                    )
                    .map_err(sql_error)?;
                    merged += 1;
                }
                None => {
                    tx.execute(
                        "INSERT INTO entries (text, syllables, count, last_used, created) VALUES (?1, ?2, ?3, ?4, ?4)",
                        params![row.text, key, i64::from(row.count), last_i],
                    )
                    .map_err(sql_error)?;
                    added += 1;
                }
            }
        }
        // SEC-18: enforce the same MAX_ENTRIES cap as `learn()` so bulk imports cannot bloat userdict.sqlite3.
        let total: i64 = tx
            .query_row("SELECT COUNT(*) FROM entries", [], |r| r.get(0))
            .map_err(sql_error)?;
        if total > MAX_ENTRIES {
            tx.execute(
                "DELETE FROM entries WHERE rowid IN (
                     SELECT rowid FROM entries ORDER BY count ASC, last_used ASC LIMIT ?1)",
                params![total - MAX_ENTRIES],
            )
            .map_err(sql_error)?;
        }
        tx.commit().map_err(sql_error)?;
        Ok(ImportReport {
            added,
            merged,
            skipped,
        })
    }

    /// C-36: removes every entry. Backups are kept.
    pub fn clear(&mut self) -> Result<(), DictError> {
        self.conn
            .execute("DELETE FROM entries", [])
            .map_err(sql_error)?;
        Ok(())
    }

    /// C-33: a consistent copy under `backup/`, keeping the three newest.
    pub fn backup_now(&self, now: u64) -> Result<(), DictError> {
        let dir = self.dir.join("backup");
        std::fs::create_dir_all(&dir).map_err(io_error)?;
        let target = dir.join(backup_name(now));
        let tmp = dir.join(format!("userdict-{now:020}.{}.tmp", std::process::id()));
        if tmp.exists() {
            let _ = std::fs::remove_file(&tmp);
        }
        let tmp_text = tmp.to_string_lossy().into_owned();
        if let Err(e) = self.conn.execute("VACUUM INTO ?1", [tmp_text.as_str()]) {
            let _ = std::fs::remove_file(&tmp);
            return Err(sql_error(e));
        }
        if let Err(e) = std::fs::rename(&tmp, &target) {
            let _ = std::fs::remove_file(&tmp);
            return Err(io_error(e));
        }
        for (_, old) in list_backups(&self.dir).into_iter().skip(BACKUPS_KEPT) {
            std::fs::remove_file(old).map_err(io_error)?;
        }
        Ok(())
    }

    /// C-33: validates the newest backup before touching the live connection, moves the current store to
    /// `replaced/`, restores the backup, and returns its time (F-17).
    pub fn restore_latest_backup(&mut self, now: u64) -> Result<u64, DictError> {
        let Some((time, backup)) = list_backups(&self.dir).into_iter().next() else {
            return Err(DictError::new(
                DictErrorKind::UserStoreIo,
                "no backup to restore",
            ));
        };
        // Validate the backup BEFORE closing `self.conn` or moving the live store (F-17).
        validate_backup(&backup).map_err(|_| {
            DictError::new(DictErrorKind::UserStoreIo, "restored backup is unreadable")
        })?;
        let db = self.dir.join(DB_NAME);
        let staged = self
            .dir
            .join(format!("{DB_NAME}.restore-{}.tmp", std::process::id()));
        std::fs::copy(&backup, &staged).map_err(io_error)?;
        let placeholder = Connection::open_in_memory().map_err(|e| {
            let _ = std::fs::remove_file(&staged);
            sql_error(e)
        })?;
        let old = std::mem::replace(&mut self.conn, placeholder);
        drop(old);
        if let Err(e) = move_store_files(&self.dir, &self.dir.join("replaced"), now) {
            let _ = std::fs::remove_file(&staged);
            if let Ok(reopened) = open_file(&db) {
                self.conn = reopened;
            }
            return Err(e);
        }
        if let Err(e) = std::fs::rename(&staged, &db) {
            let _ = std::fs::remove_file(&staged);
            return Err(io_error(e));
        }
        self.conn = match open_file(&db) {
            Ok(conn) => conn,
            Err(OpenFailure::Io(e)) => return Err(e),
            Err(_) => {
                return Err(DictError::new(
                    DictErrorKind::UserStoreIo,
                    "restored backup is unreadable",
                ));
            }
        };
        Ok(time)
    }

    /// C-47: the user layer as a `.rpylex` (kind `UserLayer`), with `last_used` for ranking.
    pub fn compile_layer(&self) -> Result<Vec<u8>, DictError> {
        let entries: Vec<LexEntry> = self
            .entries()?
            .into_iter()
            .map(|e| LexEntry {
                text: e.text,
                syllables: e.syllables,
                weight: e.count,
                last_used: Some(e.last_used),
            })
            .collect();
        let meta = LexiconMeta {
            kind: DataKind::UserLayer,
            id: "user".into(),
            license: "MIT OR Apache-2.0".into(),
            source: "userdict".into(),
        };
        let mut w = Writer::new();
        crate::format::write_meta(&mut w, &meta)?;
        w.u32(u32::try_from(entries.len()).map_err(|_| io_error("too many entries"))?);
        for e in &entries {
            write_record(&mut w, e)?;
        }
        Ok(finish(crate::format::LEX_MAGIC, w.into_inner()))
    }

    /// Used by the broker tests: the number of rows, through the same SQL as `entries`.
    pub fn len(&self) -> Result<usize, DictError> {
        let n: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM entries", [], |r| r.get(0))
            .map_err(sql_error)?;
        Ok(usize::try_from(n).unwrap_or(0))
    }

    /// True when the store holds no entries.
    pub fn is_empty(&self) -> Result<bool, DictError> {
        Ok(self.len()? == 0)
    }
}

/// Used by the store's own tests and by the broker: the backup time encoded in a file name.
pub fn backup_time_of(name: &str) -> Option<u64> {
    parse_backup_time(name)
}
