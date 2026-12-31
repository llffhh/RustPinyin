//! Data loading for the TIP (C-40, C-66, C-47). The system lexicon and converter are read read-only from the
//! install's `data\` directory. The per-user settings are read from `%LOCALAPPDATA%\RustPinyin\shared\`. The
//! TIP never writes a file (INV-12).

use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Maximum size of `state.toml` read by the TIP (SEC-14).
const MAX_STATE_BYTES: u64 = 4096;

use rpy_core::{Config, load_config, parse_state};
use rpy_dict::{CompiledConverter, CompiledLexicon};
use rpy_engine::{LexiconSource, Script, ScriptConverter, SimplifiedConverter};

/// The file names under `data\` (C-27, C-66).
pub const SYSTEM_LEXICON: &str = "system.rpylex";
pub const CONVERTER: &str = "s2t.rpyconv";

/// Candidate `data\` directories for a DLL in `dll_dir`: the installed layout (`<root>\bin\<version>\` with
/// `<root>\data\`), then the development layout (`target\release\` beside `target\data\`).
pub fn data_dir_candidates(dll_dir: &Path) -> Vec<PathBuf> {
    vec![
        dll_dir.join("..").join("..").join("data"),
        dll_dir.join("data"),
        dll_dir.join("..").join("data"),
    ]
}

/// The first candidate `data\` directory that holds the system lexicon, or the first candidate when none does.
pub fn find_data_dir(dll_dir: &Path) -> Option<PathBuf> {
    let candidates = data_dir_candidates(dll_dir);
    candidates
        .iter()
        .find(|d| d.join(SYSTEM_LEXICON).is_file())
        .or(candidates.first())
        .cloned()
}

/// `%LOCALAPPDATA%\RustPinyin\shared\` (C-40, C-80, SEC-14).
/// On Windows, resolves `FOLDERID_LocalAppData` via `SHGetKnownFolderPath` instead of trusting the
/// `LOCALAPPDATA` environment variable.
pub fn shared_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use windows::Win32::System::Com::CoTaskMemFree;
        use windows::Win32::UI::Shell::{
            FOLDERID_LocalAppData, KF_FLAG_DEFAULT, SHGetKnownFolderPath,
        };
        // SAFETY: `FOLDERID_LocalAppData` is a static GUID; returned PWSTR is freed via `CoTaskMemFree`.
        let ptr =
            unsafe { SHGetKnownFolderPath(&FOLDERID_LocalAppData, KF_FLAG_DEFAULT, None) }.ok()?;
        // SAFETY: `ptr` is a NUL-terminated wide string allocated by the shell.
        let base = unsafe { ptr.to_string() }.ok();
        // SAFETY: `ptr` was allocated by `SHGetKnownFolderPath` and is freed once here.
        unsafe {
            CoTaskMemFree(Some(ptr.0 as *const std::ffi::c_void));
        }
        base.map(|b| PathBuf::from(b).join("RustPinyin").join("shared"))
    }
    #[cfg(not(windows))]
    {
        let base = std::env::var_os("LOCALAPPDATA")?;
        Some(PathBuf::from(base).join("RustPinyin").join("shared"))
    }
}

/// Reads `state.toml` with a hard size bound (SEC-14).
fn read_state_bounded(path: &Path) -> Result<String, ErrorKind> {
    let file = std::fs::File::open(path).map_err(|e| e.kind())?;
    let mut buf = Vec::new();
    file.take(MAX_STATE_BYTES + 1)
        .read_to_end(&mut buf)
        .map_err(|e| e.kind())?;
    if buf.len() as u64 > MAX_STATE_BYTES {
        return Err(ErrorKind::InvalidData);
    }
    String::from_utf8(buf).map_err(|_| ErrorKind::InvalidData)
}

/// The system data the engine starts with, and the failures to report as `Diag` (C-66).
pub struct SystemData {
    pub lexicon: Option<Arc<dyn LexiconSource>>,
    pub converter: Option<Arc<dyn ScriptConverter>>,
    /// The `t2s` converter (design.md revision 5/6, A.6). Compile-only stub added by the Phase 1.5 Reviewer: it is
    /// never loaded yet (C-66, C-102 are the Coder's work).
    pub simplifier: Option<Arc<dyn SimplifiedConverter>>,
    pub failures: Vec<&'static str>,
}

fn read_fully(path: &Path) -> Result<Vec<u8>, &'static str> {
    std::fs::read(path).map_err(|_| "E-03")
}

/// Loads the system lexicon and converter. A missing or unreadable file is E-03; a bad header is E-04; a
/// failed check is E-05 (C-66). Either failure leaves the other part working.
pub fn load_system(data_dir: Option<&Path>) -> SystemData {
    let mut out = SystemData {
        lexicon: None,
        converter: None,
        simplifier: None,
        failures: Vec::new(),
    };
    let Some(dir) = data_dir else {
        out.failures.push("E-03");
        out.failures.push("E-03");
        return out;
    };
    match read_fully(&dir.join(SYSTEM_LEXICON))
        .and_then(|bytes| CompiledLexicon::from_bytes(bytes).map_err(|e| e.code()))
    {
        Ok(lex) => out.lexicon = Some(Arc::new(lex)),
        Err(code) => out.failures.push(code),
    }
    match read_fully(&dir.join(CONVERTER))
        .and_then(|bytes| CompiledConverter::from_bytes(bytes).map_err(|e| e.code()))
    {
        Ok(conv) => out.converter = Some(Arc::new(conv)),
        Err(code) => out.failures.push(code),
    }
    out
}

/// Decodes a user layer read from the shared section (C-47). Any structural problem is reported as its
/// dictionary error code.
pub fn user_layer(bytes: Vec<u8>) -> Result<Arc<dyn LexiconSource>, &'static str> {
    CompiledLexicon::from_bytes(bytes)
        .map(|lex| Arc::new(lex) as Arc<dyn LexiconSource>)
        .map_err(|e| e.code())
}

/// The user settings the TIP starts with (C-40, C-37).
pub struct UserSettings {
    pub config: Config,
    pub script: Script,
    pub failures: Vec<&'static str>,
}

/// Reads `config.toml` and `state.toml` from the shared directory. A missing file gives the defaults. A
/// broken config keeps the defaults and reports its code (E-13 or E-14). A broken state gives Simplified and
/// E-15.
pub fn load_user_settings(shared: Option<&Path>) -> UserSettings {
    let mut failures = Vec::new();
    let config = match shared {
        Some(dir) => match load_config(&dir.join("config.toml")) {
            Ok(c) => c,
            Err(e) => {
                failures.push(e.code());
                Config::parse("").unwrap_or_else(|_| unreachable_default())
            }
        },
        None => Config::parse("").unwrap_or_else(|_| unreachable_default()),
    };
    let script = match shared.map(|dir| read_state_bounded(&dir.join("state.toml"))) {
        Some(Ok(text)) => match parse_state(&text) {
            Ok(s) => s.script,
            Err(e) => {
                failures.push(e.code());
                Script::Simplified
            }
        },
        Some(Err(ErrorKind::NotFound)) => Script::Simplified,
        Some(Err(_)) => {
            failures.push("E-15");
            Script::Simplified
        }
        None => Script::Simplified,
    };
    UserSettings {
        config,
        script,
        failures,
    }
}

/// `Config::parse("")` cannot fail (every key has a default), so this is never reached in practice.
fn unreachable_default() -> Config {
    Config {
        fuzzy: Vec::new(),
        abbreviation: false,
        traditional_hotkey: true,
        page_size: 5,
        learning: true,
        theme: rpy_core::ThemeSetting::System,
        font_size_pt: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_layout_is_tried_before_the_development_layout() {
        let dll_dir = Path::new("C:/Program Files/RustPinyin/bin/0.1.0");
        let c = data_dir_candidates(dll_dir);
        assert_eq!(c[0], dll_dir.join("..").join("..").join("data"));
        assert_eq!(c.len(), 3);
    }

    #[test]
    fn missing_data_dir_reports_e03_twice() {
        let d = load_system(None);
        assert!(d.lexicon.is_none());
        assert!(d.converter.is_none());
        assert_eq!(d.failures, vec!["E-03", "E-03"]);
    }

    #[test]
    fn missing_files_report_e03_and_leave_nothing_loaded() {
        let dir = std::env::temp_dir().join("rpy-tip-no-such-data-dir-for-unit-test");
        let d = load_system(Some(&dir));
        assert!(d.lexicon.is_none());
        assert_eq!(d.failures, vec!["E-03", "E-03"]);
    }

    #[test]
    fn garbage_lexicon_reports_a_format_code() {
        let dir = std::env::temp_dir().join(format!("rpy-tip-garbage-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(SYSTEM_LEXICON),
            b"not a lexicon at all, just bytes",
        )
        .unwrap();
        std::fs::write(dir.join(CONVERTER), b"junk").unwrap();
        let d = load_system(Some(&dir));
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(d.lexicon.is_none());
        assert!(d.converter.is_none());
        assert_eq!(d.failures.len(), 2);
        assert!(
            d.failures.iter().all(|c| *c == "E-04" || *c == "E-05"),
            "{:?}",
            d.failures
        );
    }

    #[test]
    fn missing_settings_give_defaults_without_failures() {
        let dir = std::env::temp_dir().join(format!("rpy-tip-no-settings-{}", std::process::id()));
        let s = load_user_settings(Some(&dir));
        assert!(s.failures.is_empty());
        assert_eq!(s.script, Script::Simplified);
        assert_eq!(s.config.page_size, 5);
        let none = load_user_settings(None);
        assert!(none.failures.is_empty());
    }

    #[test]
    fn broken_state_reports_e15_and_uses_simplified() {
        let dir = std::env::temp_dir().join(format!("rpy-tip-bad-state-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("state.toml"), "schema = 9\n").unwrap();
        let s = load_user_settings(Some(&dir));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(s.failures, vec!["E-15"]);
        assert_eq!(s.script, Script::Simplified);
    }

    #[test]
    fn user_layer_rejects_non_lexicon_bytes() {
        assert!(user_layer(b"junk".to_vec()).is_err());
    }

    #[test]
    fn sec14_oversized_state_toml_is_rejected_with_e15() {
        let dir = std::env::temp_dir().join(format!("rpy-tip-big-state-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let big = format!(
            "schema = 1\nscript = \"simplified\"\n# {}",
            "x".repeat(5000)
        );
        std::fs::write(dir.join("state.toml"), big).unwrap();
        let s = load_user_settings(Some(&dir));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(s.failures, vec!["E-15"]);
        assert_eq!(s.script, Script::Simplified);
    }
}
