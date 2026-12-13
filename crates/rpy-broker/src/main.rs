//! `rpy-broker.exe [--data-dir <p>] [--shared-dir <p>] [--pipe-name <n>]` (design.md C-52).
//! A GUI-subsystem executable: it has no console window, tray icon or notification (C-52). Exit 0 when a
//! broker already serves the pipe (E-21, C-51) or after a Shutdown; exit 1 on a start failure; exit 2 on a
//! usage error.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::path::PathBuf;

use rpy_broker::BrokerOptions;

fn default_dirs() -> Option<(PathBuf, PathBuf)> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    let root = PathBuf::from(base).join("RustPinyin");
    Some((root.join("data"), root.join("shared")))
}

/// Parsed flags: data directory, shared directory and pipe name.
type ParsedArgs = (Option<PathBuf>, Option<PathBuf>, Option<String>);

fn parse_args(args: &[String]) -> Result<ParsedArgs, ()> {
    let mut data = None;
    let mut shared = None;
    let mut pipe = None;
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let value = it.next().ok_or(())?;
        match flag.as_str() {
            "--data-dir" if data.is_none() => data = Some(PathBuf::from(value)),
            "--shared-dir" if shared.is_none() => shared = Some(PathBuf::from(value)),
            "--pipe-name" if pipe.is_none() => pipe = Some(value.clone()),
            _ => return Err(()),
        }
    }
    Ok((data, shared, pipe))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Ok((data, shared, pipe)) = parse_args(&args) else {
        eprintln!(
            "usage: rpy-broker [--data-dir <path>] [--shared-dir <path>] [--pipe-name <name>]"
        );
        std::process::exit(2);
    };
    let (default_data, default_shared) = match default_dirs() {
        Some(d) => d,
        None => std::process::exit(1),
    };
    let opts = BrokerOptions {
        data_dir: data.unwrap_or(default_data),
        shared_dir: shared.unwrap_or(default_shared),
        pipe_name: pipe.unwrap_or_else(rpy_core::ipc::default_pipe_name),
    };
    match rpy_broker::start(opts) {
        Ok(handle) => handle.wait(),
        Err(e) => {
            if e.code() == "E-21" {
                std::process::exit(0);
            }
            std::process::exit(1);
        }
    }
}
