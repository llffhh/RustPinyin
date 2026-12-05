//! The broker client inside the TIP (C-65, C-47, C-92). It connects under the host policy, queues Learn,
//! SetScript and Diag messages in a bounded queue, bounds its own time on the UI thread, and reads the user
//! layer from the read-only shared section.

use std::path::Path;
use std::process::Command;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use rpy_core::ipc::{Client, ClientKind, Request, Response, default_pipe_name};
use rpy_core::{BrokerAccess, OutboundQueue, RetryGate};
use rpy_engine::LexiconSource;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Memory::{
    FILE_MAP_READ, MapViewOfFile, OpenFileMappingW, UnmapViewOfFile,
};
use windows::core::HSTRING;

use crate::data;

/// The connect and request timeouts, and the time budget per flush, keep IPC within the 50 ms UI bound (C-65).
const CONNECT_MS: u32 = 20;
const REQUEST_MS: u32 = 20;
/// One key press may add a connect (20 ms) and a flush (20 ms) at most, so the total stays at or below 50 ms.
const FLUSH_BUDGET: Duration = Duration::from_millis(20);
/// C-91: the outbound queue holds 256 messages; the oldest are dropped first.
pub const QUEUE_CAPACITY: usize = 256;
/// C-92: at most one connection attempt every 30 s after a failure.
pub const RETRY_INTERVAL_MS: u64 = 30_000;
/// A sanity bound on the user layer size; the decoder checks the content (C-47, C-27).
const MAX_LAYER_BYTES: u64 = 512 * 1024 * 1024;

/// Milliseconds since the first call in this process, monotonic.
pub fn now_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// The TIP's connection to the broker, with its outbound queue and the cached user layer.
pub struct BrokerLink {
    client: Option<Client>,
    queue: OutboundQueue<Request>,
    gate: RetryGate,
    generation: Option<u64>,
    layer: Option<Arc<dyn LexiconSource>>,
    layer_stale: bool,
}

impl Default for BrokerLink {
    fn default() -> Self {
        Self::new()
    }
}

impl BrokerLink {
    pub fn new() -> BrokerLink {
        BrokerLink {
            client: None,
            queue: OutboundQueue::new(QUEUE_CAPACITY),
            gate: RetryGate::new(RETRY_INTERVAL_MS),
            generation: None,
            layer: None,
            layer_stale: true,
        }
    }

    /// Connects under the policy (C-65). `Connect` never launches the broker. `ConnectOrLaunch` starts
    /// `broker_exe` when connecting fails, and the next attempt, at the next composition start after the retry
    /// interval, connects to it. `None` never touches the pipe. Returns true when connected.
    pub fn ensure(&mut self, access: BrokerAccess, broker_exe: Option<&Path>) -> bool {
        if access == BrokerAccess::None {
            return false;
        }
        if self.client.is_some() {
            return true;
        }
        if !self.gate.should_try(now_ms()) {
            return false;
        }
        let pipe = default_pipe_name();
        match Client::connect(&pipe, ClientKind::Tip, CONNECT_MS) {
            Ok((client, generation)) => {
                self.client = Some(client);
                self.generation = Some(generation);
                self.layer_stale = true;
                true
            }
            Err(_) => {
                if access == BrokerAccess::ConnectOrLaunch
                    && let Some(exe) = broker_exe
                {
                    // The broker is a separate per-user process; its launch is the only process the TIP starts.
                    let _ = Command::new(exe).spawn();
                }
                false
            }
        }
    }

    /// Queues a message for the broker. The oldest queued message is dropped when the queue is full (C-91).
    pub fn enqueue(&mut self, req: Request) {
        let _ = self.queue.push(req);
    }

    /// Sends queued messages while the time budget lasts. A failed send drops the connection and the queue:
    /// the TIP then runs without learning until the next successful connect (C-65).
    pub fn flush(&mut self) {
        let start = Instant::now();
        while self.client.is_some() && start.elapsed() < FLUSH_BUDGET {
            let Some(req) = self.queue.pop() else {
                break;
            };
            let Some(client) = self.client.as_mut() else {
                break;
            };
            if client.request(&req, REQUEST_MS).is_err() {
                self.disconnect();
            }
        }
    }

    /// Reads the notifications the broker pushed, and marks the user layer stale when it changed (C-47).
    pub fn poll(&mut self) {
        let Some(client) = self.client.as_mut() else {
            return;
        };
        while let Some(note) = client.poll_notification() {
            if matches!(note, Response::UserLayerChanged { .. }) {
                self.layer_stale = true;
            }
        }
    }

    /// The current user layer, fetched again when the broker says it changed. None when there is no
    /// connection or the section cannot be read (the TIP then runs without the user layer).
    pub fn user_layer(&mut self) -> Option<Arc<dyn LexiconSource>> {
        self.client.as_ref()?;
        if !self.layer_stale {
            return self.layer.clone();
        }
        let reply = self
            .client
            .as_mut()?
            .request(&Request::GetUserLayer, REQUEST_MS);
        match reply {
            Ok(Response::UserLayer {
                generation,
                mapping,
                size,
            }) => match read_section(&mapping, size).and_then(data::user_layer) {
                Ok(layer) => {
                    self.generation = Some(generation);
                    self.layer = Some(layer.clone());
                    self.layer_stale = false;
                    Some(layer)
                }
                Err(code) => {
                    self.enqueue(Request::Diag {
                        code: code.to_string(),
                        count: 1,
                    });
                    self.layer = None;
                    None
                }
            },
            _ => {
                self.disconnect();
                None
            }
        }
    }

    /// Drops the connection and the cached user layer. The queue is cleared, because nothing is sent without
    /// a connection.
    pub fn disconnect(&mut self) {
        self.client = None;
        self.layer = None;
        self.layer_stale = true;
        while self.queue.pop().is_some() {}
    }
}

/// Maps the shared section read-only and copies its bytes (C-47). The size is bounded here and the content is
/// checked by the decoder.
fn read_section(name: &str, size: u64) -> Result<Vec<u8>, &'static str> {
    if size == 0 || size > MAX_LAYER_BYTES {
        return Err("E-05");
    }
    let len = size as usize;
    let wide = HSTRING::from(name);
    // SAFETY: the name is a valid wide string for the call; the handle is closed below.
    let handle = unsafe { OpenFileMappingW(FILE_MAP_READ.0, false, &wide) }.map_err(|_| "E-03")?;
    // SAFETY: maps a read-only view of the section; unmapped below before the handle is closed.
    let view = unsafe { MapViewOfFile(handle, FILE_MAP_READ, 0, 0, len) };
    if view.Value.is_null() {
        // SAFETY: the handle came from OpenFileMappingW above.
        unsafe {
            let _ = CloseHandle(handle);
        }
        return Err("E-03");
    }
    // SAFETY: the view maps at least `len` readable bytes until UnmapViewOfFile.
    let bytes = unsafe { std::slice::from_raw_parts(view.Value as *const u8, len) }.to_vec();
    // SAFETY: releases the view and the handle, both obtained above.
    unsafe {
        let _ = UnmapViewOfFile(view);
        let _ = CloseHandle(handle);
    }
    Ok(bytes)
}
