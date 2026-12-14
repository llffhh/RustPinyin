//! Helper process for the identity tests (C-48 / E-18 and C-50 / E-20).
//! The acceptance tests start it with a Low-integrity token.
//!
//! `rpy-acc-helper client <pipe-path>`: connects to a broker pipe and sends Hello.
//!   exit 0 = rejected (pipe access denied, or the broker replied Error{E-18})
//!   exit 1 = accepted (Welcome)
//!   exit 2 = some other reply
//!   exit 3 = disconnected without a reply
//! `rpy-acc-helper server <pipe-path> <seconds>`: serves one connection on a fresh pipe.
//!   exit 0 = the client disconnected without sending anything
//!   exit 3 = the client sent bytes
//!   exit 4 = no client connected in time

#[cfg(windows)]
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let code = match (args.get(1).map(String::as_str), args.get(2).map(String::as_str)) {
        (Some("client"), Some(path)) => client(path),
        (Some("server"), Some(path)) => server(path, args.get(3).and_then(|s| s.parse().ok()).unwrap_or(10)),
        _ => 64,
    };
    std::process::exit(code);
}

#[cfg(not(windows))]
fn main() {
    std::process::exit(64);
}

#[cfg(windows)]
fn client(path: &str) -> i32 {
    use std::io::{Read, Write};
    use std::sync::mpsc;
    use std::time::Duration;

    use rpy_core::ipc::{ClientKind, PROTOCOL_VERSION, Request, Response, decode_frame, encode_frame};

    let mut f = match std::fs::OpenOptions::new().read(true).write(true).open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => return 0,
        Err(_) => return 3,
    };
    let frame = match encode_frame(&Request::Hello {
        protocol: PROTOCOL_VERSION,
        kind: ClientKind::Tip,
    }) {
        Ok(fr) => fr,
        Err(_) => return 2,
    };
    if f.write_all(&frame).is_err() {
        return 3;
    }
    let mut r = match f.try_clone() {
        Ok(r) => r,
        Err(_) => return 3,
    };
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut len = [0u8; 4];
        if r.read_exact(&mut len).is_err() {
            let _ = tx.send(None);
            return;
        }
        let mut body = vec![0u8; (u32::from_le_bytes(len) as usize).min(2 << 20)];
        if r.read_exact(&mut body).is_err() {
            let _ = tx.send(None);
            return;
        }
        let mut fr = len.to_vec();
        fr.extend_from_slice(&body);
        let _ = tx.send(Some(fr));
    });
    match rx.recv_timeout(Duration::from_secs(5)) {
        Ok(Some(fr)) => match decode_frame::<Response>(&fr) {
            Ok(Response::Error { code }) if code == "E-18" => 0,
            Ok(Response::Welcome { .. }) => 1,
            _ => 2,
        },
        _ => 3,
    }
}

#[cfg(windows)]
fn server(path: &str, seconds: u64) -> i32 {
    use std::time::Duration;

    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX, ReadFile};
    use windows::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_MESSAGE, PIPE_TYPE_MESSAGE, PIPE_WAIT,
    };
    use windows::core::HSTRING;

    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(seconds));
        std::process::exit(4);
    });
    unsafe {
        let h: HANDLE = CreateNamedPipeW(
            &HSTRING::from(path),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_WAIT,
            1,
            65536,
            65536,
            0,
            None,
        );
        if h.is_invalid() {
            return 5;
        }
        // A client that connected before this call makes it fail with ERROR_PIPE_CONNECTED; that is fine.
        let _ = ConnectNamedPipe(h, None);
        let mut buf = [0u8; 4096];
        let mut n = 0u32;
        let r = ReadFile(h, Some(&mut buf), Some(&mut n), None);
        let _ = CloseHandle(h);
        let _ = r;
        if n > 0 { 3 } else { 0 }
    }
}
