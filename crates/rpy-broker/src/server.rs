//! The named-pipe server (C-46 to C-53): one first-instance pipe per broker (C-51), an accept loop, one thread
//! per connection, the identity check (C-48), the Hello handshake (C-48), and the config watcher (C-38, C-39).

use std::ffi::c_void;
use std::fs::File;
use std::io::{Read, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, FlushFileBuffers, PIPE_ACCESS_DUPLEX,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT, PeekNamedPipe,
};
use windows::core::HSTRING;

use rpy_core::ipc::{
    ClientKind, MAX_BODY_BYTES, PROTOCOL_VERSION, Request, Response, decode_frame, encode_frame,
};

use crate::rules::LearnRateLimiter;
use crate::service::{ClientCtx, Service};
use crate::{BrokerError, BrokerOptions};

/// `HRESULT_FROM_WIN32(ERROR_PIPE_CONNECTED)`: a client connected before `ConnectNamedPipe` ran.
const PIPE_CONNECTED: i32 = 0x8007_0217u32 as i32;

/// How long a new connection may take to send its Hello.
const HELLO_WAIT: Duration = Duration::from_secs(30);

/// A running broker. Dropping it does not stop it; call `shutdown`.
pub struct Running {
    pipe_name: String,
    stop: Arc<AtomicBool>,
    service: Arc<Service>,
    accept: Option<JoinHandle<()>>,
    watcher: Option<JoinHandle<()>>,
}

impl Running {
    pub fn wait(&self) {
        while !self.stop.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    pub fn shutdown(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Unblock the accept loop: it is waiting in ConnectNamedPipe, and a connection ends that wait.
        let _ = File::open(format!(r"\\.\pipe\{}", self.pipe_name));
        if let Some(h) = self.accept.take() {
            let _ = h.join();
        }
        if let Some(h) = self.watcher.take() {
            let _ = h.join();
        }
        self.service.close_layers();
        self.service.log_event("stopped", "");
    }
}

/// Creates one pipe instance. The first instance of a name fails when another process already serves it
/// (C-51, E-21).
fn create_instance(name: &str, first: bool) -> Result<HANDLE, ()> {
    let path = HSTRING::from(format!(r"\\.\pipe\{name}"));
    let mut mode = PIPE_ACCESS_DUPLEX;
    if first {
        mode |= FILE_FLAG_FIRST_PIPE_INSTANCE;
    }
    // SAFETY: the name is a valid wide string for the call; default security keeps the pipe to this user.
    let h = unsafe {
        CreateNamedPipeW(
            &path,
            mode,
            // PIPE_REJECT_REMOTE_CLIENTS: a client over the network would give a pid from another machine, which
            // the identity check (C-48) cannot judge. TB-2 is a local, same-user client only.
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            64 * 1024,
            64 * 1024,
            0,
            None,
        )
    };
    if h.is_invalid() { Err(()) } else { Ok(h) }
}

/// Creates the first instance and starts the accept loop and the config watcher.
pub fn start(opts: BrokerOptions) -> Result<Running, BrokerError> {
    let first = create_instance(&opts.pipe_name, true).map_err(|_| {
        BrokerError::new(
            "E-21",
            "a broker already serves this pipe name, or the name is taken",
        )
    })?;
    let prepare = || -> Result<(), BrokerError> {
        std::fs::create_dir_all(opts.data_dir.join("logs"))
            .and_then(|_| std::fs::create_dir_all(&opts.shared_dir))
            .map_err(|e| {
                BrokerError::new("E-06", format!("cannot create the broker directories: {e}"))
            })?;
        crate::service::ensure_default_config(&opts.shared_dir)
            .map_err(|code| BrokerError::new(code, "cannot write the default config"))
    };
    if let Err(e) = prepare() {
        close(first);
        return Err(e);
    }
    let stop = Arc::new(AtomicBool::new(false));
    let service = match Service::open(&opts.data_dir, &opts.shared_dir, stop.clone()) {
        Ok(s) => Arc::new(s),
        Err(code) => {
            close(first);
            return Err(BrokerError::new(
                code,
                "the broker store could not be opened",
            ));
        }
    };
    service.log_event("started", "");

    let raw = first.0 as usize;
    let accept = {
        let service = service.clone();
        let name = opts.pipe_name.clone();
        std::thread::spawn(move || accept_loop(service, name, HANDLE(raw as *mut c_void)))
    };
    let watcher = {
        let service = service.clone();
        std::thread::spawn(move || watch_config(service))
    };
    Ok(Running {
        pipe_name: opts.pipe_name,
        stop,
        service,
        accept: Some(accept),
        watcher: Some(watcher),
    })
}

fn close(h: HANDLE) {
    // SAFETY: `h` is a pipe handle this module created and owns; it is closed exactly once.
    unsafe {
        let _ = windows::Win32::Foundation::CloseHandle(h);
    }
}

/// Serves each connection on its own thread (C-46).
fn accept_loop(service: Arc<Service>, name: String, first: HANDLE) {
    let mut current = first;
    loop {
        // SAFETY: `current` is a pipe instance owned by this loop.
        let connected = match unsafe { ConnectNamedPipe(current, None) } {
            Ok(()) => true,
            Err(e) => e.code().0 == PIPE_CONNECTED,
        };
        if service.stop.load(Ordering::SeqCst) {
            close(current);
            break;
        }
        if connected {
            let svc = service.clone();
            let raw = current.0 as usize;
            std::thread::spawn(move || serve(svc, HANDLE(raw as *mut c_void)));
        } else {
            close(current);
        }
        current = match create_instance(&name, false) {
            Ok(h) => h,
            Err(()) => break,
        };
    }
}

/// Polls the config file so a change is seen within 1 s (C-39).
fn watch_config(service: Arc<Service>) {
    let mut since_reload = Duration::ZERO;
    while !service.stop.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(100));
        since_reload += Duration::from_millis(100);
        if since_reload >= Duration::from_millis(500) {
            service.reload_config();
            since_reload = Duration::ZERO;
        }
    }
}

fn available(file: &File) -> u32 {
    let handle = HANDLE(file.as_raw_handle());
    let mut total = 0u32;
    // SAFETY: `handle` is the live pipe handle owned by `file`; the out pointer is valid for the call.
    let ok = unsafe { PeekNamedPipe(handle, None, 0, None, Some(&mut total), None) };
    if ok.is_ok() { total } else { 0 }
}

fn send(file: &mut File, msg: &Response) -> std::io::Result<()> {
    let frame = encode_frame(msg).map_err(|e| std::io::Error::other(e.to_string()))?;
    file.write_all(&frame)?;
    file.flush()
}

/// Reads one frame that is already fully available (the caller checked for at least four bytes).
fn read_frame(file: &mut File) -> Result<Vec<u8>, ()> {
    let mut len_bytes = [0u8; 4];
    file.read_exact(&mut len_bytes).map_err(|_| ())?;
    let len = u32::from_le_bytes(len_bytes) as usize;
    if len > MAX_BODY_BYTES {
        return Err(());
    }
    let mut frame = Vec::with_capacity(4 + len);
    frame.extend_from_slice(&len_bytes);
    frame.resize(4 + len, 0);
    file.read_exact(&mut frame[4..]).map_err(|_| ())?;
    Ok(frame)
}

/// Waits for the first request of a connection, up to `HELLO_WAIT`, or until shutdown.
fn wait_request(file: &mut File, stop: &AtomicBool) -> Option<Result<Request, ()>> {
    let deadline = Instant::now() + HELLO_WAIT;
    loop {
        if stop.load(Ordering::SeqCst) || Instant::now() >= deadline {
            return None;
        }
        if available(file) >= 4 {
            return Some(read_request(file));
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn read_request(file: &mut File) -> Result<Request, ()> {
    let frame = read_frame(file)?;
    decode_frame::<Request>(&frame).map_err(|_| ())
}

/// One connection: identity (C-48), Hello, then requests and pushed notifications until it ends.
fn serve(service: Arc<Service>, handle: HANDLE) {
    // SAFETY: `handle` is a pipe instance handed to this thread; `file` owns it and closes it on drop.
    let mut file = unsafe { File::from_raw_handle(handle.0) };
    run_connection(&service, &mut file);
    // SAFETY: the handle is still open; flush and disconnect before the file closes it.
    unsafe {
        let _ = FlushFileBuffers(handle);
        let _ = DisconnectNamedPipe(handle);
    }
    drop(file);
}

fn run_connection(service: &Arc<Service>, file: &mut File) {
    let handle = HANDLE(file.as_raw_handle());
    // C-48: the client must be this user's, outside an AppContainer, at Medium integrity or higher.
    let trusted = match (
        rpy_core::win::pipe_client_identity(handle),
        rpy_core::win::own_identity(),
    ) {
        (Ok(peer), Ok(own)) => peer.trusted_peer_of(&own),
        _ => false,
    };
    if !trusted {
        service.log_event("client_refused", "code=E-18");
        let _ = send(
            file,
            &Response::Error {
                code: "E-18".into(),
            },
        );
        return;
    }

    let kind = match wait_request(file, &service.stop) {
        Some(Ok(Request::Hello { protocol, kind })) if protocol == PROTOCOL_VERSION => kind,
        Some(Ok(_)) | Some(Err(())) => {
            let _ = send(
                file,
                &Response::Error {
                    code: "E-17".into(),
                },
            );
            return;
        }
        None => return,
    };
    if send(
        file,
        &Response::Welcome {
            protocol: PROTOCOL_VERSION,
            generation: service.generation(),
        },
    )
    .is_err()
    {
        return;
    }

    let (tx, rx) = mpsc::channel::<Response>();
    let subscription = (kind == ClientKind::Tip).then(|| service.subscribe(tx));
    let mut ctx = ClientCtx {
        kind,
        limiter: LearnRateLimiter::new(),
    };
    loop {
        if service.stop.load(Ordering::SeqCst) {
            break;
        }
        let mut pushed_ok = true;
        while let Ok(msg) = rx.try_recv() {
            if send(file, &msg).is_err() {
                pushed_ok = false;
                break;
            }
        }
        if !pushed_ok {
            break;
        }
        if available(file) < 4 {
            std::thread::sleep(Duration::from_millis(2));
            continue;
        }
        match read_request(file) {
            Ok(req) => {
                let reply = service.dispatch(&mut ctx, req);
                if send(file, &reply.response).is_err() || reply.close {
                    break;
                }
            }
            Err(()) => {
                service.log_event("frame_invalid", "code=E-19");
                let _ = send(
                    file,
                    &Response::Error {
                        code: "E-19".into(),
                    },
                );
                break;
            }
        }
    }
    if let Some(id) = subscription {
        service.unsubscribe(id);
    }
}
