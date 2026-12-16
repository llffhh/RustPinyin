//! `rpy-ctl` — the console tool (design.md C-80 to C-83).
//!
//! Exit codes: 0 success, 1 failure (prints the E-xx code and a one-line message), 2 usage error. A
//! destructive command without `--yes` does nothing and exits 2. `RPY_PIPE_NAME` (non-empty) picks the pipe;
//! the server identity check still applies (C-50).

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use rpy_core::ipc::{Client, ClientKind, IpcError, Request, Response};
#[cfg(windows)]
use rpy_tip::{CLSID_TEXT_SERVICE, GUID_PROFILE};

/// A parsed command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Status,
    Export { file: String },
    Import { file: String },
    Clear,
    RestoreBackup,
    ConfigPath,
    CheckConfig,
    Enable,
    DeleteMyData,
    Shutdown,
}

/// A usage error: the message is printed, and the process exits 2.
#[derive(Debug, PartialEq, Eq)]
pub struct UsageError(pub String);

/// Parses the arguments after the program name (C-80 to C-83). `--yes` is accepted only by the destructive
/// commands and is returned as a flag, so the caller decides whether to refuse.
pub fn parse(args: &[String]) -> Result<(Command, bool), UsageError> {
    let Some(name) = args.first() else {
        return Err(UsageError("no command given".into()));
    };
    let rest = &args[1..];
    let yes = rest.iter().any(|a| a == "--yes");
    let positional: Vec<&String> = rest.iter().filter(|a| a.as_str() != "--yes").collect();
    let no_extra = |allowed_yes: bool| -> Result<(), UsageError> {
        for a in rest {
            if a == "--yes" && allowed_yes {
                continue;
            }
            if a == "--yes" {
                return Err(UsageError(format!("{name} takes no --yes")));
            }
            return Err(UsageError(format!("unexpected argument {a:?}")));
        }
        Ok(())
    };
    let one_file = || -> Result<String, UsageError> {
        match positional.as_slice() {
            [file] => Ok((*file).clone()),
            _ => Err(UsageError(format!(
                "{name} needs exactly one file argument"
            ))),
        }
    };
    let reject_yes = || -> Result<(), UsageError> {
        if yes {
            Err(UsageError(format!("{name} takes no --yes")))
        } else {
            Ok(())
        }
    };
    let command = match name.as_str() {
        "status" => {
            no_extra(false)?;
            Command::Status
        }
        "export" => {
            reject_yes()?;
            Command::Export { file: one_file()? }
        }
        "import" => {
            reject_yes()?;
            Command::Import { file: one_file()? }
        }
        "clear" => {
            no_extra(true)?;
            Command::Clear
        }
        "restore-backup" => {
            no_extra(true)?;
            Command::RestoreBackup
        }
        "config-path" => {
            no_extra(false)?;
            Command::ConfigPath
        }
        "check-config" => {
            no_extra(false)?;
            Command::CheckConfig
        }
        "enable" => {
            no_extra(false)?;
            Command::Enable
        }
        "delete-my-data" => {
            no_extra(true)?;
            Command::DeleteMyData
        }
        "shutdown" => {
            no_extra(false)?;
            Command::Shutdown
        }
        other => return Err(UsageError(format!("unknown command {other:?}"))),
    };
    Ok((command, yes))
}

/// Destructive commands need `--yes` (C-80, C-83).
pub fn needs_yes(c: &Command) -> bool {
    matches!(
        c,
        Command::Clear | Command::RestoreBackup | Command::DeleteMyData
    )
}

/// The one-line message for an E-xx code printed on failure.
pub fn code_message(code: &str) -> &'static str {
    match code {
        "E-06" => "the user store failed",
        "E-09" => "the import file was rejected",
        "E-10" => "an import line was skipped",
        "E-11" => "the export file could not be written",
        "E-12" => "the record is invalid",
        "E-16" => "the broker is not available",
        "E-17" => "the broker speaks another protocol version",
        "E-18" => "the broker refused the request",
        "E-19" => "the broker rejected a field",
        "E-20" => "the broker pipe failed the identity check",
        "E-22" => "the path must be an absolute local file path",
        "E-29" => "the input profile could not be enabled; add the IME in Windows Settings",
        _ => "the command failed",
    }
}

fn pipe_name() -> String {
    match std::env::var("RPY_PIPE_NAME") {
        Ok(v) if !v.is_empty() => v,
        _ => rpy_core::ipc::default_pipe_name(),
    }
}

/// The per-user config file path (C-80): `%LOCALAPPDATA%\RustPinyin\shared\config.toml`.
fn config_path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(
        PathBuf::from(base)
            .join("RustPinyin")
            .join("shared")
            .join("config.toml"),
    )
}

fn user_root() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(base).join("RustPinyin"))
}

/// Expected `rpy-broker.exe` path when using the default production pipe (SEC-02).
fn expected_broker_exe() -> Option<PathBuf> {
    if std::env::var("RPY_PIPE_NAME")
        .map(|v| !v.is_empty())
        .unwrap_or(false)
    {
        return None;
    }
    std::env::current_exe()
        .ok()
        .map(|exe| exe.with_file_name("rpy-broker.exe"))
}

/// Connects as a Ctl client. When the broker is not running, starts it once from this program's folder and
/// waits up to five seconds for it (C-80). Refuses to auto-launch at High IL (SEC-10).
fn connect(pipe: &str) -> Result<Client, IpcError> {
    let expected = expected_broker_exe();
    match Client::connect_expected(pipe, ClientKind::Ctl, 1_000, expected.as_deref()) {
        Ok((c, _)) => Ok(c),
        Err(e) if e.code() == "E-16" => {
            start_broker(pipe)?;
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                match Client::connect_expected(pipe, ClientKind::Ctl, 500, expected.as_deref()) {
                    Ok((c, _)) => return Ok(c),
                    Err(err) if Instant::now() >= deadline => return Err(err),
                    Err(_) => std::thread::sleep(Duration::from_millis(200)),
                }
            }
        }
        Err(e) => Err(e),
    }
}

fn start_broker(pipe: &str) -> Result<(), IpcError> {
    // SEC-10: do not auto-launch rpy-broker.exe at High IL (elevated), which would lock out Medium-IL apps.
    #[cfg(windows)]
    if let Ok(own) = rpy_core::win::own_identity()
        && own.integrity_rid > rpy_core::win::INTEGRITY_MEDIUM
    {
        eprintln!(
            "Refusing to auto-launch rpy-broker.exe from an elevated shell; start rpy-broker.exe non-elevated first."
        );
        return Err(IpcError::new(
            rpy_core::ipc::IpcErrorKind::BrokerUnavailable,
            "elevated auto-launch refused",
        ));
    }
    let Ok(exe) = std::env::current_exe() else {
        return Ok(());
    };
    let broker = exe.with_file_name("rpy-broker.exe");
    let mut cmd = std::process::Command::new(broker);
    if std::env::var("RPY_PIPE_NAME")
        .map(|v| !v.is_empty())
        .unwrap_or(false)
    {
        cmd.args(["--pipe-name", pipe]);
    }
    let _ = cmd.spawn();
    Ok(())
}

fn request(pipe: &str, req: &Request) -> Result<Response, IpcError> {
    let mut client = connect(pipe)?;
    client.request(req, 10_000)
}

/// Prints a failure line and returns exit code 1.
fn fail(code: &str) -> ExitCode {
    eprintln!("{code}: {}", code_message(code));
    ExitCode::from(1)
}

fn error_code(e: &IpcError) -> &'static str {
    e.code()
}

fn run(command: Command) -> ExitCode {
    let pipe = pipe_name();
    match command {
        Command::Status => match request(&pipe, &Request::Status) {
            Ok(Response::Status {
                entries,
                generation,
                learning,
                script,
                last_error,
                last_backup,
                recovered,
                config_error,
            }) => {
                println!("entries: {entries}");
                println!("generation: {generation}");
                println!("learning: {learning}");
                println!("script: {script}");
                println!("last error: {}", last_error.as_deref().unwrap_or("none"));
                println!(
                    "last backup: {}",
                    last_backup
                        .map(|t| t.to_string())
                        .unwrap_or_else(|| "none".into())
                );
                println!("recovered: {}", recovered.as_deref().unwrap_or("no"));
                println!(
                    "config error: {}",
                    config_error.as_deref().unwrap_or("none")
                );
                ExitCode::SUCCESS
            }
            Ok(Response::Error { code }) => fail(&code),
            Ok(_) => fail("E-16"),
            Err(e) => fail(error_code(&e)),
        },
        Command::Export { file } => match request(&pipe, &Request::Export { path: file.clone() }) {
            Ok(Response::Exported { entries }) => {
                println!("exported {entries} entries to {file}");
                ExitCode::SUCCESS
            }
            Ok(Response::Error { code }) => fail(&code),
            Ok(_) => fail("E-16"),
            Err(e) => fail(error_code(&e)),
        },
        Command::Import { file } => match request(&pipe, &Request::Import { path: file }) {
            Ok(Response::Imported {
                added,
                merged,
                skipped,
                first_errors,
            }) => {
                println!("added {added}, merged {merged}, skipped {skipped}");
                for (line, code) in first_errors.iter().take(10) {
                    println!("skipped line {line}: {code}");
                }
                ExitCode::SUCCESS
            }
            Ok(Response::Error { code }) => fail(&code),
            Ok(_) => fail("E-16"),
            Err(e) => fail(error_code(&e)),
        },
        Command::Clear => match request(&pipe, &Request::Clear) {
            Ok(Response::Cleared) => {
                println!("cleared the learned user dictionary");
                ExitCode::SUCCESS
            }
            Ok(Response::Error { code }) => fail(&code),
            Ok(_) => fail("E-16"),
            Err(e) => fail(error_code(&e)),
        },
        Command::RestoreBackup => match request(&pipe, &Request::RestoreLatestBackup) {
            Ok(Response::Restored { backup_time }) => {
                println!("restored the backup taken at {backup_time}");
                ExitCode::SUCCESS
            }
            Ok(Response::Error { code }) => fail(&code),
            Ok(_) => fail("E-16"),
            Err(e) => fail(error_code(&e)),
        },
        Command::ConfigPath => match config_path() {
            Some(p) => {
                println!("{}", p.display());
                ExitCode::SUCCESS
            }
            None => fail("E-06"),
        },
        Command::CheckConfig => match config_path() {
            Some(p) => match rpy_core::load_config(&p) {
                Ok(_) => {
                    println!("OK");
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("{}", e);
                    ExitCode::from(1)
                }
            },
            None => fail("E-06"),
        },
        Command::Enable => match enable_profile() {
            true => {
                println!("RustPinyin is enabled for the current user");
                ExitCode::SUCCESS
            }
            false => fail("E-29"),
        },
        Command::DeleteMyData => delete_my_data(&pipe),
        Command::Shutdown => shutdown_broker(&pipe),
    }
}

/// Sends `Request::Shutdown` to the running broker (if any) and waits up to 5 s for it to exit (C-87, F-18).
fn shutdown_broker(pipe: &str) -> ExitCode {
    if let Ok(mut client) = Client::connect(pipe, ClientKind::Ctl, 1_000).map(|(c, _)| c) {
        let _ = client.request(&Request::Shutdown, 2_000);
        drop(client);
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if Client::connect(pipe, ClientKind::Ctl, 200).is_err() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    ExitCode::SUCCESS
}

/// C-82: `InstallLayoutOrTip("0804:{CLSID}{PROFILE}", 0)` for the current user. The function lives in
/// `input.dll` and is not in the `windows` bindings, so it is loaded by name.
#[cfg(windows)]
fn enable_profile() -> bool {
    use std::os::windows::ffi::OsStrExt;

    use windows::Win32::Foundation::{FreeLibrary, HMODULE};
    use windows::Win32::System::LibraryLoader::{
        GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
    };
    use windows::core::{HSTRING, PCSTR};

    type InstallLayoutOrTip = unsafe extern "system" fn(*const u16, u32) -> i32;

    let arg = format!(
        "0804:{}{}",
        braced(&CLSID_TEXT_SERVICE),
        braced(&GUID_PROFILE)
    );
    let wide: Vec<u16> = std::ffi::OsStr::new(&arg)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: loads a system DLL by name, calls one exported function with a NUL-terminated wide string, and
    // frees the module handle.
    unsafe {
        // CWE-427: the DLL is loaded from System32 only, never from the search order's application directories.
        let module: HMODULE = match LoadLibraryExW(
            &HSTRING::from("input.dll"),
            None,
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        ) {
            Ok(m) => m,
            Err(_) => return false,
        };
        let proc = GetProcAddress(module, PCSTR(c"InstallLayoutOrTip".as_ptr() as *const u8));
        let ok = match proc {
            Some(f) => {
                let f: InstallLayoutOrTip = std::mem::transmute(f);
                f(wide.as_ptr(), 0) != 0
            }
            None => false,
        };
        let _ = FreeLibrary(module);
        ok
    }
}

#[cfg(not(windows))]
fn enable_profile() -> bool {
    false
}

/// `{XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX}` for a GUID, as the TSF profile string uses it.
#[cfg(windows)]
fn braced(g: &windows::core::GUID) -> String {
    let v = g.to_u128();
    format!(
        "{{{:08X}-{:04X}-{:04X}-{:04X}-{:012X}}}",
        (v >> 96) as u32,
        (v >> 80) as u16,
        (v >> 64) as u16,
        (v >> 48) as u16,
        v & 0xFFFF_FFFF_FFFF
    )
}

/// C-83: asks the broker to shut down, waits up to five seconds for it to exit and release file handles,
/// then removes the per-user folder. Prints what it removed.
fn delete_my_data(pipe: &str) -> ExitCode {
    if let Ok(mut client) = Client::connect(pipe, ClientKind::Ctl, 1_000).map(|(c, _)| c) {
        let _ = client.request(&Request::Shutdown, 2_000);
        drop(client);
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if Client::connect(pipe, ClientKind::Ctl, 200).is_err() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    let Some(root) = user_root() else {
        return fail("E-06");
    };
    let meta = match std::fs::symlink_metadata(&root) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            println!("nothing to remove at {}", root.display());
            return ExitCode::SUCCESS;
        }
        Err(_) => return fail("E-06"),
    };
    let remove_once = || {
        if meta.file_type().is_symlink() {
            std::fs::remove_dir(&root).or_else(|_| std::fs::remove_file(&root))
        } else {
            std::fs::remove_dir_all(&root)
        }
    };
    // Retry briefly for ERROR_SHARING_VIOLATION (32) / PermissionDenied while the broker closes SQLite/log handles.
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match remove_once() {
            Ok(()) => {
                println!("removed {}", root.display());
                return ExitCode::SUCCESS;
            }
            Err(e)
                if Instant::now() < deadline
                    && (e.raw_os_error() == Some(32)
                        || e.kind() == std::io::ErrorKind::PermissionDenied) =>
            {
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(_) => return fail("E-06"),
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match parse(&args) {
        Ok((command, yes)) => {
            if needs_yes(&command) && !yes {
                eprintln!("this command deletes or replaces data; add --yes to run it");
                return ExitCode::from(2);
            }
            run(command)
        }
        Err(UsageError(msg)) => {
            eprintln!("usage error: {msg}");
            eprintln!(
                "usage: rpy-ctl status | export <file> | import <file> | clear --yes | restore-backup --yes | config-path | check-config | enable | delete-my-data --yes"
            );
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parses_every_command() {
        assert_eq!(parse(&args(&["status"])).unwrap(), (Command::Status, false));
        assert_eq!(
            parse(&args(&["export", "a.txt"])).unwrap(),
            (
                Command::Export {
                    file: "a.txt".into()
                },
                false
            )
        );
        assert_eq!(
            parse(&args(&["import", "a.txt"])).unwrap(),
            (
                Command::Import {
                    file: "a.txt".into()
                },
                false
            )
        );
        assert_eq!(
            parse(&args(&["clear", "--yes"])).unwrap(),
            (Command::Clear, true)
        );
        assert_eq!(
            parse(&args(&["restore-backup", "--yes"])).unwrap(),
            (Command::RestoreBackup, true)
        );
        assert_eq!(
            parse(&args(&["config-path"])).unwrap(),
            (Command::ConfigPath, false)
        );
        assert_eq!(
            parse(&args(&["check-config"])).unwrap(),
            (Command::CheckConfig, false)
        );
        assert_eq!(parse(&args(&["enable"])).unwrap(), (Command::Enable, false));
        assert_eq!(
            parse(&args(&["delete-my-data", "--yes"])).unwrap(),
            (Command::DeleteMyData, true)
        );
    }

    #[test]
    fn usage_errors() {
        for bad in [
            &[][..],
            &["nope"],
            &["export"],
            &["import"],
            &["export", "a", "b"],
            &["status", "extra", "args", "--bogus"],
            &["status", "--yes"],
        ] {
            assert!(parse(&args(bad)).is_err(), "{bad:?} is a usage error");
        }
    }

    #[test]
    fn destructive_commands_need_yes() {
        let (clear, yes) = parse(&args(&["clear"])).unwrap();
        assert!(needs_yes(&clear) && !yes, "clear without --yes is refused");
        let (restore, yes) = parse(&args(&["restore-backup"])).unwrap();
        assert!(needs_yes(&restore) && !yes);
        let (delete, yes) = parse(&args(&["delete-my-data"])).unwrap();
        assert!(needs_yes(&delete) && !yes);
        assert!(!needs_yes(&Command::Status));
    }

    #[test]
    fn every_printed_code_has_a_message() {
        for code in ["E-06", "E-09", "E-11", "E-16", "E-22", "E-29"] {
            assert!(!code_message(code).is_empty());
        }
        assert_eq!(code_message("E-99"), "the command failed");
    }
}
