//! The broker client inside the TIP (C-65, C-47, C-92). It connects under the host policy, queues Learn,
//! SetScript and Diag messages in a bounded queue, bounds its own time on the UI thread, and reads the user
//! layer from the read-only shared section.

use std::path::Path;
use std::process::Command;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use rpy_core::ipc::{Client, ClientKind, Request, Response, default_pipe_name};
use rpy_core::{BrokerAccess, OutboundQueue, RetryGate};
use rpy_engine::LexiconSource;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Memory::{
    FILE_MAP_READ, MapViewOfFile, OpenFileMappingW, UnmapViewOfFile,
};
use windows::core::HSTRING;

use crate::data;

/// The longest single connect and the longest single request (B.7a). Each one also gets at most the time left in
/// the key press (see `IpcBudget`).
const CONNECT_MS: u32 = 20;
const REQUEST_MS: u32 = 20;
/// C-65: the IPC time one key press may spend on the UI thread, in total. It is below the 50 ms bound, so the
/// budget keeps the whole key press within it.
pub const KEY_PRESS_BUDGET_MS: u64 = 45;
/// A request is not started with less than this left in the key press: it could not complete in that time.
const MIN_REQUEST_MS: u32 = 5;
/// C-91: the outbound queue holds 256 messages; the oldest are dropped first.
pub const QUEUE_CAPACITY: usize = 256;
/// C-92: at most one connection attempt every 30 s after a failure.
pub const RETRY_INTERVAL_MS: u64 = 30_000;
/// A sanity bound on the user layer size; the decoder checks the content (C-47, C-27).
/// Maximum shared-section size mapped into a host process (SEC-03).
const MAX_LAYER_BYTES: u64 = 32 * 1024 * 1024;
/// Maximum broker notifications drained per `poll()` call on the host UI thread (SEC-15).
const MAX_POLL_ITERATIONS: usize = 16;

/// Milliseconds since the first call in this process, monotonic.
pub fn now_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// The IPC time left in one key press (C-65). It is created where the key handling starts, and every IPC call of
/// that key press takes its timeout from it, so the connect, the user-layer request and the flushes together never
/// exceed `KEY_PRESS_BUDGET_MS`. A request gets `min(its maximum, time left)`, and none starts when less than
/// `MIN_REQUEST_MS` is left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IpcBudget {
    deadline_ms: u64,
}

impl IpcBudget {
    /// The budget of a key press that starts now.
    pub fn start() -> IpcBudget {
        IpcBudget::starting_at(now_ms())
    }

    /// The budget of a key press that starts at `now` (milliseconds, as `now_ms` counts them).
    pub fn starting_at(now: u64) -> IpcBudget {
        IpcBudget {
            deadline_ms: now + KEY_PRESS_BUDGET_MS,
        }
    }

    /// The timeout for the next request at `now`: the smaller of `max_ms` and the time left. None when too little is
    /// left to start a request, so the request is not started.
    pub fn request_timeout(&self, now: u64, max_ms: u32) -> Option<u32> {
        let left = self.deadline_ms.saturating_sub(now);
        if left < u64::from(MIN_REQUEST_MS) {
            return None;
        }
        // `left` never exceeds the budget, which fits in a u32.
        let left = u32::try_from(left).unwrap_or(u32::MAX);
        Some(max_ms.min(left))
    }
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
    /// interval, connects to it. `None` never touches the pipe. The connect takes at most the time left in the
    /// key press. Returns true when connected.
    pub fn ensure(
        &mut self,
        access: BrokerAccess,
        broker_exe: Option<&Path>,
        budget: IpcBudget,
    ) -> bool {
        if access == BrokerAccess::None {
            return false;
        }
        if self.client.is_some() {
            return true;
        }
        let now = now_ms();
        // The budget is checked first: `should_try` uses up the retry slot when it answers true.
        let Some(timeout) = budget.request_timeout(now, CONNECT_MS) else {
            return false;
        };
        if !self.gate.should_try(now) {
            return false;
        }
        let pipe = default_pipe_name();
        match Client::connect_expected(&pipe, ClientKind::Tip, timeout, broker_exe) {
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
                    // SEC-15: detach cleanly without a console window and use the install folder as CWD.
                    use std::os::windows::process::CommandExt;
                    const DETACHED_PROCESS: u32 = 0x0000_0008;
                    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                    let mut cmd = Command::new(exe);
                    cmd.creation_flags(DETACHED_PROCESS | CREATE_NO_WINDOW);
                    if let Some(dir) = exe.parent() {
                        cmd.current_dir(dir);
                    }
                    let _ = cmd.spawn();
                }
                false
            }
        }
    }

    /// Queues a message for the broker. The oldest queued message is dropped when the queue is full (C-91).
    pub fn enqueue(&mut self, req: Request) {
        let _ = self.queue.push(req);
    }

    /// Sends queued messages while the key press has time left. Each send takes at most the time left. A failed
    /// send drops the connection and the queue: the TIP then runs without learning until the next successful
    /// connect (C-65).
    pub fn flush(&mut self, budget: IpcBudget) {
        while self.client.is_some() {
            let Some(timeout) = budget.request_timeout(now_ms(), REQUEST_MS) else {
                break;
            };
            let Some(req) = self.queue.pop() else {
                break;
            };
            let Some(client) = self.client.as_mut() else {
                break;
            };
            if client.request(&req, timeout).is_err() {
                self.disconnect();
            }
        }
    }

    /// Reads the notifications the broker pushed (bounded per call, SEC-15), and marks the user layer stale
    /// when it changed (C-47).
    pub fn poll(&mut self) {
        let Some(client) = self.client.as_mut() else {
            return;
        };
        for _ in 0..MAX_POLL_ITERATIONS {
            let Some(note) = client.poll_notification() else {
                break;
            };
            if matches!(note, Response::UserLayerChanged { .. }) {
                self.layer_stale = true;
            }
        }
    }

    /// The current user layer, fetched again when the broker says it changed. None when there is no
    /// connection or the section cannot be read (the TIP then runs without the user layer). When the key press
    /// has no time left for the request, the cached layer is returned and the fetch is left for the next key.
    pub fn user_layer(&mut self, budget: IpcBudget) -> Option<Arc<dyn LexiconSource>> {
        self.client.as_ref()?;
        if !self.layer_stale {
            return self.layer.clone();
        }
        let Some(timeout) = budget.request_timeout(now_ms(), REQUEST_MS) else {
            return self.layer.clone();
        };
        let reply = self
            .client
            .as_mut()?
            .request(&Request::GetUserLayer, timeout);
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

/// Validates that a broker-supplied section name follows the `Local\rpy-*` convention (SEC-03).
fn is_valid_section_name(name: &str) -> bool {
    let Some(rest) = name.strip_prefix(r"Local\rpy-") else {
        return false;
    };
    !rest.is_empty()
        && name.len() <= 128
        && !rest.contains('\\')
        && !rest.contains('/')
        && !rest.contains('\0')
}

/// READ_CONTROL (winnt.h): the right to read the section's security descriptor. The owner check needs it (fix note
/// 0005 R5). It is the only right the TIP asks for besides map-read.
const READ_CONTROL: u32 = 0x0002_0000;

/// Maps the shared section read-only and copies its bytes without constructing `&[u8]` over shared memory
/// (C-47, SEC-03). The name, owner SID, and size are validated before mapping.
///
/// The section is opened with map-read and READ_CONTROL and nothing else (fix note 0005 R5). Without READ_CONTROL the
/// owner check cannot read the owner and fails, so READ_CONTROL is the minimum the open needs. The owner check stays
/// fail-closed: any error or a different owner gives E-03 and no bytes.
///
/// `pub(crate)` only so the test seam (`seam.rs`, feature `test-seam`) can call this same function.
pub(crate) fn read_section(name: &str, size: u64) -> Result<Vec<u8>, &'static str> {
    if !is_valid_section_name(name) {
        return Err("E-03");
    }
    if size == 0 || size > MAX_LAYER_BYTES {
        return Err("E-05");
    }
    let len = size as usize;
    let wide = HSTRING::from(name);
    // SAFETY: the name is a valid wide string for the call; the handle is closed below.
    let handle = unsafe { OpenFileMappingW(FILE_MAP_READ.0 | READ_CONTROL, false, &wide) }
        .map_err(|_| "E-03")?;
    // Fail closed (SEC-03, fix note 0005 R2): an error reading the owner is not a match.
    let owner_ok = rpy_core::win::section_owner_matches_self(handle).unwrap_or(false);
    if !owner_ok {
        // SAFETY: `handle` came from `OpenFileMappingW` above.
        unsafe {
            let _ = CloseHandle(handle);
        }
        return Err("E-03");
    }
    let mut bytes = Vec::new();
    if bytes.try_reserve_exact(len).is_err() {
        // SAFETY: `handle` came from `OpenFileMappingW` above.
        unsafe {
            let _ = CloseHandle(handle);
        }
        return Err("E-05");
    }
    // SAFETY: maps a read-only view of the section; unmapped below before the handle is closed.
    let view = unsafe { MapViewOfFile(handle, FILE_MAP_READ, 0, 0, len) };
    if view.Value.is_null() {
        // SAFETY: the handle came from OpenFileMappingW above.
        unsafe {
            let _ = CloseHandle(handle);
        }
        return Err("E-03");
    }
    // SAFETY: `view.Value` maps `len` readable bytes until `UnmapViewOfFile`. Using `read_volatile`
    // avoids creating a Rust `&[u8]` reference over shared memory that another process could mutate.
    let src = view.Value as *const u8;
    for i in 0..len {
        bytes.push(unsafe { std::ptr::read_volatile(src.add(i)) });
    }
    // SAFETY: releases the view and the handle, both obtained above.
    unsafe {
        let _ = UnmapViewOfFile(view);
        let _ = CloseHandle(handle);
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_gets_its_maximum_when_there_is_room() {
        let b = IpcBudget::starting_at(1000);
        assert_eq!(b.request_timeout(1000, CONNECT_MS), Some(20));
        assert_eq!(b.request_timeout(1000, REQUEST_MS), Some(20));
    }

    #[test]
    fn a_request_gets_the_time_left_when_that_is_less() {
        let b = IpcBudget::starting_at(1000);
        // 45 ms in total; 30 ms have gone, so 15 are left.
        assert_eq!(b.request_timeout(1030, REQUEST_MS), Some(15));
        assert_eq!(b.request_timeout(1040, REQUEST_MS), Some(5));
    }

    #[test]
    fn no_request_starts_with_less_than_the_minimum_left() {
        let b = IpcBudget::starting_at(1000);
        assert_eq!(b.request_timeout(1041, REQUEST_MS), None);
        assert_eq!(b.request_timeout(1045, REQUEST_MS), None);
        assert_eq!(
            b.request_timeout(2000, REQUEST_MS),
            None,
            "past the deadline"
        );
    }

    #[test]
    fn connect_layer_and_flushes_never_exceed_the_key_press_budget() {
        // Every request takes its whole timeout, the worst case. The sequence is one connect, one user-layer
        // request, then as many flushes as fit. The total stays within the budget, and the later requests get
        // only what is left.
        let start = 5_000;
        let b = IpcBudget::starting_at(start);
        let mut now = start;
        let mut timeouts = Vec::new();
        let mut plan = vec![CONNECT_MS, REQUEST_MS];
        plan.extend(std::iter::repeat_n(REQUEST_MS, 10));
        for max in plan {
            if let Some(t) = b.request_timeout(now, max) {
                timeouts.push(t);
                now += u64::from(t);
            }
        }
        assert_eq!(timeouts, vec![20, 20, 5]);
        assert!(
            now <= start + KEY_PRESS_BUDGET_MS,
            "spent {} ms",
            now - start
        );
        assert!(
            now - start < 50,
            "the key press stays below the C-65 bound of 50 ms"
        );
    }

    #[test]
    fn the_key_press_budget_is_below_the_c65_bound() {
        const { assert!(KEY_PRESS_BUDGET_MS < 50) };
    }

    #[test]
    fn a_fresh_budget_starts_with_the_full_key_press_allowance() {
        let b = IpcBudget::start();
        let now = now_ms();
        let t = b.request_timeout(now, REQUEST_MS).expect("a request fits");
        assert!(t >= MIN_REQUEST_MS);
        assert!(u64::from(t) <= KEY_PRESS_BUDGET_MS);
    }

    #[test]
    fn a_budget_without_a_connection_does_nothing() {
        let mut link = BrokerLink::new();
        let b = IpcBudget::starting_at(now_ms());
        link.flush(b);
        assert!(link.user_layer(b).is_none());
        assert!(!link.ensure(BrokerAccess::None, None, b));
    }

    #[test]
    fn sec03_section_name_and_size_validation() {
        assert!(is_valid_section_name(r"Local\rpy-1234-1-abcdef0123456789"));
        assert!(!is_valid_section_name(r"Global\rpy-1234"));
        assert!(!is_valid_section_name(r"Local\other-section"));
        assert!(!is_valid_section_name(r"Local\rpy-"));
        assert!(!is_valid_section_name(r"Local\rpy-foo\bar"));
        assert_eq!(read_section(r"Global\evil", 16), Err("E-03"));
        assert_eq!(
            read_section(r"Local\rpy-valid", MAX_LAYER_BYTES + 1),
            Err("E-05")
        );
        assert_eq!(read_section(r"Local\rpy-valid", 0), Err("E-05"));
    }

    #[test]
    fn read_section_fails_closed_when_the_section_cannot_be_opened() {
        // Fix note 0005 R2, R5: the open (map-read plus READ_CONTROL) is refused for a name that does not exist, so
        // no owner check runs and no bytes are read. The E-03 is the same as for any other refused open.
        assert_eq!(
            read_section(r"Local\rpy-unit-no-such-section-fix-0005", 16),
            Err("E-03")
        );
    }
}
