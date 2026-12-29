//! Acceptance tests: C-47 pushes under publish load (fix note 0004, `fix_notes/0004-c47-subscribe-before-welcome.md`
//! §6), with C-48 (Welcome is the first frame) as a guard. The broker runs in-process with `rpy_broker::start`
//! on a unique pipe and temporary directories (design.md B.7). Windows-only.
//!
//! These tests saturate the broker's service lock with about 32 publisher connections, so they live in their own
//! test binary: cargo runs test binaries one after another, so the load never overlaps the 1 s timing bounds of
//! the tests in `broker.rs`. Inside this binary the tests take a shared lock, so only one load runs at a time.
//!
//! The race in the fix note is a window of microseconds with no client-side seam, so test 1 is statistical: it
//! runs many probes and fails when any probe misses a generation. Its oracle has no false red once the broker
//! subscribes a Tip client no later than it reads the Welcome generation (fix note §3 R1, §6).
#![cfg(windows)]

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use rpy_acceptance::must;
use rpy_acceptance::win::*;
use rpy_core::ipc::{self, ClientKind, PROTOCOL_VERSION, Request, Response};

const SEC: Duration = Duration::from_secs(1);

/// Publisher connections that keep the service lock busy (fix note §6: about 32).
const PUBLISHERS: usize = 32;
/// Probe threads, one connection each at a time. 32 + 10 + 1 Ctl = 43, below MAX_CONNECTIONS (64).
const PROBES: usize = 10;
/// How long a probe waits for its first `UserLayerChanged` before asking for Status. Publishers run
/// continuously, so a correct broker pushes within milliseconds; 3 s is three times the C-47 bound.
const FIRST_PUSH_WAIT: Duration = Duration::from_secs(3);
/// How long to wait for a Status reply on a probe that saw no push.
const STATUS_WAIT: Duration = Duration::from_secs(2);
/// After a Status reply, how long to wait for a push the broker queued just before it read Status.
const AFTER_STATUS_WAIT: Duration = Duration::from_millis(500);
/// How long a connection may take to open and get its Welcome, retries for the 64-connection limit included.
const CONNECT_WAIT: Duration = Duration::from_secs(10);
/// How long the load may take to reach a steady rate before the test gives up.
const WARMUP_WAIT: Duration = Duration::from_secs(10);
/// Accepted Learns that mark the load as running (two per publisher).
const WARMUP_LEARNS: u64 = 2 * PUBLISHERS as u64;

static SERIAL: Mutex<()> = Mutex::new(());

/// Only one load per process at a time (the tests of this binary otherwise run in parallel).
fn serial() -> MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|p| p.into_inner())
}

fn generation(c: &mut rpy_core::ipc::Client) -> u64 {
    match status(c) {
        Response::Status { generation, .. } => generation,
        _ => unreachable!(),
    }
}

/// Writes one frame; false when the broker has closed the connection (for example over the connection limit).
fn send(raw: &mut RawPipe, r: &Request) -> bool {
    let f = must(ipc::encode_frame(r), "encode_frame");
    raw.send_bytes(&f).is_ok()
}

fn panic_text(e: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = e.downcast_ref::<String>() {
        s.clone()
    } else if let Some(s) = e.downcast_ref::<&str>() {
        (*s).to_string()
    } else {
        "non-string panic".into()
    }
}

// ----------------------------------------------------------------------------- connecting

/// Why a connection attempt produced no Welcome and should be retried.
#[derive(Debug, Clone, Copy)]
enum Retry {
    /// `RawPipe::open` failed after its own retries (pipe busy, or no free instance yet).
    Open,
    /// The broker closed the connection before any frame: the 64-connection limit.
    Rejected,
    /// No frame within 5 s.
    NoReply,
}

enum Hello {
    Welcome(RawPipe, u64),
    /// The first frame was not Welcome (C-48).
    NotWelcome(String),
    Retry(Retry),
}

fn hello(pipe: &str, protocol: u32, kind: ClientKind) -> Hello {
    let Ok(mut raw) = RawPipe::open(pipe) else {
        return Hello::Retry(Retry::Open);
    };
    if !send(&mut raw, &Request::Hello { protocol, kind }) {
        return Hello::Retry(Retry::Rejected);
    }
    match raw.recv(5 * SEC) {
        Some(Ok(Response::Welcome { generation, .. })) => Hello::Welcome(raw, generation),
        Some(Ok(other)) => Hello::NotWelcome(format!("{other:?}")),
        Some(Err(())) => Hello::Retry(Retry::Rejected),
        None => Hello::Retry(Retry::NoReply),
    }
}

/// Connects with retries until `CONNECT_WAIT` passes. Err names the last reason.
fn connect(pipe: &str, kind: ClientKind) -> Result<(RawPipe, u64), String> {
    let end = Instant::now() + CONNECT_WAIT;
    loop {
        match hello(pipe, PROTOCOL_VERSION, kind) {
            Hello::Welcome(raw, g) => return Ok((raw, g)),
            Hello::NotWelcome(r) => return Err(format!("first frame is not Welcome: {r}")),
            Hello::Retry(_) if Instant::now() < end => std::thread::sleep(Duration::from_millis(20)),
            Hello::Retry(why) => return Err(format!("no Welcome within {CONNECT_WAIT:?} (last: {why:?})")),
        }
    }
}

// ----------------------------------------------------------------------------- load

/// About 32 Tip connections, each sending `Learn` for the same valid record in a loop (fix note §6). Every
/// accepted Learn publishes a new generation under the service lock.
struct Load {
    stop: Arc<AtomicBool>,
    accepted: Arc<AtomicU64>,
    threads: Vec<JoinHandle<Result<(), String>>>,
}

impl Load {
    /// Starts the publishers and waits until they are publishing. Panics when the load does not start.
    #[track_caller]
    fn start(pipe: &str) -> Load {
        let stop = Arc::new(AtomicBool::new(false));
        let accepted = Arc::new(AtomicU64::new(0));
        let threads = (0..PUBLISHERS)
            .map(|_| {
                let (pipe, stop, accepted) = (pipe.to_string(), stop.clone(), accepted.clone());
                std::thread::spawn(move || publisher(&pipe, &stop, &accepted))
            })
            .collect();
        let load = Load {
            stop,
            accepted,
            threads,
        };
        let warm = wait_until(WARMUP_WAIT, || load.accepted.load(Ordering::Relaxed) >= WARMUP_LEARNS);
        if !warm {
            let n = load.accepted.load(Ordering::Relaxed);
            let errors = load.finish().1;
            panic!(
                "C-47 (test harness): the publish load did not start: {n} Learns accepted in {WARMUP_WAIT:?} \
                 (need {WARMUP_LEARNS}); publisher errors: {errors:?}"
            );
        }
        load
    }

    /// Stops and joins the publishers. Returns the accepted Learns and every publisher error.
    fn finish(mut self) -> (u64, Vec<String>) {
        self.stop.store(true, Ordering::SeqCst);
        let mut errors = Vec::new();
        for t in std::mem::take(&mut self.threads) {
            match t.join() {
                Ok(Ok(())) => {}
                Ok(Err(e)) => errors.push(e),
                Err(p) => errors.push(format!("publisher panicked: {}", panic_text(p))),
            }
        }
        (self.accepted.load(Ordering::Relaxed), errors)
    }
}

impl Drop for Load {
    fn drop(&mut self) {
        // On a panic before `finish`, let the publishers end; the broker's shutdown closes their pipes.
        self.stop.store(true, Ordering::SeqCst);
    }
}

fn publisher(pipe: &str, stop: &AtomicBool, accepted: &AtomicU64) -> Result<(), String> {
    let (mut raw, _) = connect(pipe, ClientKind::Tip).map_err(|e| format!("publisher: {e}"))?;
    let learn = Request::Learn {
        record: wire("你好", "ni hao"),
    };
    while !stop.load(Ordering::Relaxed) {
        if !send(&mut raw, &learn) {
            return Err("publisher: the broker closed the connection".into());
        }
        loop {
            match raw.recv(10 * SEC) {
                Some(Ok(Response::Ok)) => {
                    accepted.fetch_add(1, Ordering::Relaxed);
                    break;
                }
                // C-49: 50 Learn per second per client. Back off briefly; a rejected Learn takes no lock.
                Some(Ok(Response::Error { code })) if code == "E-18" => {
                    std::thread::sleep(Duration::from_millis(10));
                    break;
                }
                Some(Ok(Response::UserLayerChanged { .. })) => continue,
                other => return Err(format!("publisher: Learn answered {other:?}")),
            }
        }
    }
    Ok(())
}

// ----------------------------------------------------------------------------- probes

const MAX_SAMPLES: usize = 5;

/// Outcomes of every probe connection.
#[derive(Default)]
struct Tally {
    /// Connections that got Welcome.
    welcomed: usize,
    /// Probes whose first `UserLayerChanged` was seen (the C-47 oracle ran).
    completed: usize,
    /// Completed probes whose first `UserLayerChanged` had a generation above Welcome + 1 (C-47 violated).
    missed: usize,
    /// Completed probes whose first push came only after `FIRST_PUSH_WAIT` (reported, not a failure).
    late: usize,
    /// No push at all although Status showed a generation above Welcome (C-47 violated).
    silent: usize,
    /// No push and Status showed no new generation: the load stalled (inconclusive).
    idle: usize,
    /// No push and no Status reply (inconclusive).
    unanswered: usize,
    /// The first frame was not Welcome (C-48).
    not_welcome: usize,
    /// A frame that is neither `UserLayerChanged` nor the Status reply.
    unexpected: usize,
    /// The broker closed the connection after Welcome.
    dropped: usize,
    open_failed: usize,
    rejected: usize,
    no_reply: usize,
    /// Longest wait from Welcome to the first push, over completed probes.
    max_wait: Duration,
    miss_samples: Vec<String>,
    other_samples: Vec<String>,
}

impl Tally {
    fn merge(&mut self, o: Tally) {
        self.welcomed += o.welcomed;
        self.completed += o.completed;
        self.missed += o.missed;
        self.late += o.late;
        self.silent += o.silent;
        self.idle += o.idle;
        self.unanswered += o.unanswered;
        self.not_welcome += o.not_welcome;
        self.unexpected += o.unexpected;
        self.dropped += o.dropped;
        self.open_failed += o.open_failed;
        self.rejected += o.rejected;
        self.no_reply += o.no_reply;
        self.max_wait = self.max_wait.max(o.max_wait);
        for s in o.miss_samples {
            push_sample(&mut self.miss_samples, s);
        }
        for s in o.other_samples {
            push_sample(&mut self.other_samples, s);
        }
    }

    fn summary(&self) -> String {
        format!(
            "probes: welcomed={} completed={} missed={} late={} silent={} idle={} unanswered={} not_welcome={} \
             unexpected={} dropped={} retries(open_failed={} rejected={} no_reply={}) max_first_push_wait={:?}; \
             miss samples {:?}; other samples {:?}",
            self.welcomed,
            self.completed,
            self.missed,
            self.late,
            self.silent,
            self.idle,
            self.unanswered,
            self.not_welcome,
            self.unexpected,
            self.dropped,
            self.open_failed,
            self.rejected,
            self.no_reply,
            self.max_wait,
            self.miss_samples,
            self.other_samples,
        )
    }

    fn first_push(&mut self, g: u64, h: u64, waited: Duration) {
        self.completed += 1;
        self.max_wait = self.max_wait.max(waited);
        if waited >= FIRST_PUSH_WAIT {
            self.late += 1;
        }
        // R1: generation g+1 is pushed to this connection before any later one, so the first push is at most
        // g+1 (R3 allows a push of g or lower). A first push above g+1 means g+1 never reached it.
        if h > g + 1 {
            self.missed += 1;
            push_sample(
                &mut self.miss_samples,
                format!("Welcome generation {g}, first UserLayerChanged {h}"),
            );
        }
    }

    fn other(&mut self, s: String) {
        push_sample(&mut self.other_samples, s);
    }
}

fn push_sample(v: &mut Vec<String>, s: String) {
    if v.len() < MAX_SAMPLES {
        v.push(s);
    }
}

/// One probe: connect as Tip, read Welcome `g`, read the first `UserLayerChanged` `h`, check `h <= g + 1`.
/// The probe sends nothing after Hello, so every frame after Welcome is a push until it asks for Status.
fn probe_once(pipe: &str, t: &mut Tally) {
    let (mut raw, g) = match hello(pipe, PROTOCOL_VERSION, ClientKind::Tip) {
        Hello::Welcome(raw, g) => (raw, g),
        Hello::NotWelcome(r) => {
            t.not_welcome += 1;
            t.other(format!("first frame not Welcome: {r}"));
            return;
        }
        Hello::Retry(why) => {
            match why {
                Retry::Open => t.open_failed += 1,
                Retry::Rejected => t.rejected += 1,
                Retry::NoReply => t.no_reply += 1,
            }
            std::thread::sleep(Duration::from_millis(20));
            return;
        }
    };
    t.welcomed += 1;
    let welcomed_at = Instant::now();
    match raw.recv(FIRST_PUSH_WAIT) {
        Some(Ok(Response::UserLayerChanged { generation: h })) => {
            t.first_push(g, h, welcomed_at.elapsed());
            return;
        }
        Some(Ok(other)) => {
            t.unexpected += 1;
            t.other(format!("after Welcome {g}: {other:?}"));
            return;
        }
        Some(Err(())) => {
            t.dropped += 1;
            return;
        }
        None => {}
    }
    // No push for FIRST_PUSH_WAIT although publishers run continuously. Ask for Status on the same connection:
    // the broker writes queued pushes before it reads a request, and Status carries the current generation.
    if !send(&mut raw, &Request::Status) {
        t.dropped += 1;
        return;
    }
    let mut status_generation = None;
    let mut end = Instant::now() + STATUS_WAIT;
    loop {
        match raw.recv(end.saturating_duration_since(Instant::now())) {
            Some(Ok(Response::UserLayerChanged { generation: h })) => {
                t.first_push(g, h, welcomed_at.elapsed());
                return;
            }
            Some(Ok(Response::Status { generation, .. })) if status_generation.is_none() => {
                status_generation = Some(generation);
                // A push queued between the broker's last drain and the Status read follows the reply.
                end = Instant::now() + AFTER_STATUS_WAIT;
            }
            Some(Ok(other)) => {
                t.unexpected += 1;
                t.other(format!("after Welcome {g} and Status: {other:?}"));
                return;
            }
            Some(Err(())) => {
                t.dropped += 1;
                return;
            }
            None => break,
        }
    }
    match status_generation {
        Some(s) if s > g => {
            t.silent += 1;
            t.other(format!(
                "Welcome generation {g}, Status generation {s}, no UserLayerChanged in {:?}",
                welcomed_at.elapsed()
            ));
        }
        Some(_) => t.idle += 1,
        None => t.unanswered += 1,
    }
}

struct Run {
    tally: Tally,
    probe_panics: Vec<String>,
    accepted_learns: u64,
    publisher_errors: Vec<String>,
    publishes: u64,
    elapsed: Duration,
}

impl Run {
    fn summary(&self) -> String {
        let secs = self.elapsed.as_secs_f64().max(0.001);
        format!(
            "{}; load: {} publishes ({:.0}/s), {} Learns accepted, in {:?}; publisher errors {:?}; probe panics {:?}",
            self.tally.summary(),
            self.publishes,
            self.publishes as f64 / secs,
            self.accepted_learns,
            self.elapsed,
            self.publisher_errors,
            self.probe_panics,
        )
    }
}

/// Starts a broker and the load, runs `PROBES` probe threads until `phase` passes or `target` probes completed,
/// then stops everything and returns the counts. Never panics on a probe outcome: the caller asserts.
fn run_probes(phase: Duration, target: usize) -> Run {
    let b = TestBroker::start();
    let mut ctl = b.ctl();
    let g0 = generation(&mut ctl);
    let load = Load::start(&b.pipe);
    let started = Instant::now();
    let end = started + phase;
    let done = Arc::new(AtomicUsize::new(0));
    let probes: Vec<_> = (0..PROBES)
        .map(|_| {
            let (pipe, done) = (b.pipe.clone(), done.clone());
            std::thread::spawn(move || {
                let mut t = Tally::default();
                while Instant::now() < end && done.load(Ordering::Relaxed) < target {
                    let before = t.completed;
                    probe_once(&pipe, &mut t);
                    done.fetch_add(t.completed - before, Ordering::Relaxed);
                }
                t
            })
        })
        .collect();
    let mut tally = Tally::default();
    let mut probe_panics = Vec::new();
    for p in probes {
        match p.join() {
            Ok(t) => tally.merge(t),
            Err(e) => probe_panics.push(panic_text(e)),
        }
    }
    let elapsed = started.elapsed();
    let (accepted_learns, publisher_errors) = load.finish();
    let g1 = generation(&mut ctl);
    Run {
        tally,
        probe_panics,
        accepted_learns,
        publisher_errors,
        publishes: g1.saturating_sub(g0),
        elapsed,
    }
}

// ----------------------------------------------------------------------------- C-47 (fix note §6 test 1)

/// Probe phase of test 1, and the probe count that ends it early.
const MISS_PHASE: Duration = Duration::from_secs(12);
const MISS_TARGET: usize = 400;
/// Completed probes below which test 1 proves nothing.
const MISS_MIN_COMPLETED: usize = 100;

#[test]
fn c47_tip_client_gets_every_publish_after_its_welcome() {
    let _serial = serial();
    let run = run_probes(MISS_PHASE, MISS_TARGET);
    let t = &run.tally;
    // The red rate first: misses out of completed probes.
    assert!(
        t.missed == 0,
        "C-47: UserLayerChanged pushed to every Tip client after every publish: {} of {} probes missed a \
         generation published after their Welcome (first UserLayerChanged > Welcome generation + 1); {}",
        t.missed,
        t.completed,
        run.summary()
    );
    assert!(
        t.silent == 0,
        "C-47: UserLayerChanged pushed to every Tip client within 1 s: {} of {} welcomed probes got no push in \
         {FIRST_PUSH_WAIT:?} although Status showed a newer generation; {}",
        t.silent,
        t.welcomed,
        run.summary()
    );
    assert!(
        run.probe_panics.is_empty() && run.publisher_errors.is_empty(),
        "C-47 (test harness): a probe or publisher failed; {}",
        run.summary()
    );
    assert!(
        t.completed >= MISS_MIN_COMPLETED,
        "C-47 (test validity): only {} probes completed (need {MISS_MIN_COMPLETED}); {}",
        t.completed,
        run.summary()
    );
}

// ----------------------------------------------------------------------------- C-48 guard (fix note §6 test 2)

const WELCOME_PHASE: Duration = Duration::from_secs(5);
const WELCOME_TARGET: usize = 200;
const WELCOME_MIN: usize = 50;

#[test]
fn c48_c47_welcome_is_first_frame_under_publish_load() {
    let _serial = serial();
    let run = run_probes(WELCOME_PHASE, WELCOME_TARGET);
    let t = &run.tally;
    assert!(
        t.not_welcome == 0,
        "C-48: Welcome is the first frame a Tip client receives: {} of {} connections got another frame first; {}",
        t.not_welcome,
        t.welcomed + t.not_welcome,
        run.summary()
    );
    assert!(
        run.probe_panics.is_empty() && run.publisher_errors.is_empty(),
        "C-48 (test harness): a probe or publisher failed; {}",
        run.summary()
    );
    assert!(
        t.welcomed >= WELCOME_MIN,
        "C-48 (test validity): only {} connections got Welcome under load (need {WELCOME_MIN}); {}",
        t.welcomed,
        run.summary()
    );
}

// ----------------------------------------------------------------------------- C-47 R5 guard (fix note §6 test 3)

/// Ctl connections, each listening this long; with a new generation at least every few milliseconds a
/// subscribed Ctl client would receive many pushes.
const CTL_CLIENTS: usize = 4;
const CTL_LISTEN: Duration = Duration::from_millis(1500);
/// How long a Ctl client waits for its Status reply under the 32-publisher load. No design.md clause bounds the
/// Status reply time (C-53), so this is a harness wait, not an oracle. 2 s (`STATUS_WAIT`) was too short on a
/// runner that was about 3.5 times slower than usual (CI job 161685985307: two of four Ctl clients, no push, no
/// publisher error). A lost reply still fails after 10 s; pushes that arrive during the wait are still counted, so
/// a longer wait can only see more C-47 violations, never fewer. The test stays bounded: the Ctl threads run in
/// parallel, each at most CONNECT_WAIT + CTL_LISTEN + CTL_STATUS_WAIT (about 22 s).
const CTL_STATUS_WAIT: Duration = Duration::from_secs(10);

/// What a non-Tip connection received while the load ran.
struct Listened {
    who: String,
    pushes: usize,
    other: Vec<String>,
    /// True when the generation advanced while the connection was open (the check is not vacuous).
    advanced: Option<bool>,
}

/// A Ctl connection: Welcome, listen, then Status to see that publishes happened while it listened.
fn listen_ctl(pipe: &str, i: usize) -> Listened {
    let who = format!("Ctl client {i}");
    let (mut raw, g) = match connect(pipe, ClientKind::Ctl) {
        Ok(c) => c,
        Err(e) => {
            return Listened {
                who,
                pushes: 0,
                other: vec![format!("connect: {e}")],
                advanced: None,
            };
        }
    };
    let mut out = Listened {
        who,
        pushes: 0,
        other: Vec::new(),
        advanced: None,
    };
    let end = Instant::now() + CTL_LISTEN;
    loop {
        match raw.recv(end.saturating_duration_since(Instant::now())) {
            Some(Ok(Response::UserLayerChanged { .. })) => out.pushes += 1,
            Some(Ok(other)) => out.other.push(format!("{other:?}")),
            Some(Err(())) => {
                out.other.push("disconnected".into());
                return out;
            }
            None => break,
        }
    }
    if !send(&mut raw, &Request::Status) {
        out.other.push("disconnected before Status".into());
        return out;
    }
    let end = Instant::now() + CTL_STATUS_WAIT;
    loop {
        match raw.recv(end.saturating_duration_since(Instant::now())) {
            Some(Ok(Response::UserLayerChanged { .. })) => out.pushes += 1,
            Some(Ok(Response::Status { generation, .. })) => {
                out.advanced = Some(generation > g);
                break;
            }
            Some(Ok(other)) => out.other.push(format!("{other:?}")),
            Some(Err(())) => {
                out.other.push("disconnected before the Status reply".into());
                break;
            }
            None => {
                out.other.push("no Status reply".into());
                break;
            }
        }
    }
    out
}

/// A refused client (wrong protocol, E-17) and a client that never sends Hello: neither may get a push.
fn listen_refused(pipe: &str, protocol: Option<u32>) -> Listened {
    let who = match protocol {
        Some(p) => format!("refused client (protocol {p})"),
        None => "client without Hello".to_string(),
    };
    let mut out = Listened {
        who,
        pushes: 0,
        other: Vec::new(),
        advanced: None,
    };
    let mut raw = match RawPipe::open(pipe) {
        Ok(r) => r,
        Err(e) => {
            out.other.push(format!("open: {e}"));
            return out;
        }
    };
    if let Some(protocol) = protocol
        && !send(
            &mut raw,
            &Request::Hello {
                protocol,
                kind: ClientKind::Tip,
            },
        )
    {
        return out;
    }
    let end = Instant::now() + CTL_LISTEN;
    loop {
        match raw.recv(end.saturating_duration_since(Instant::now())) {
            Some(Ok(Response::UserLayerChanged { .. })) => out.pushes += 1,
            Some(Ok(Response::Error { .. })) if protocol.is_some() => {}
            Some(Ok(other)) => out.other.push(format!("{other:?}")),
            Some(Err(())) | None => break,
        }
    }
    out
}

#[test]
fn c47_ctl_client_gets_no_user_layer_changed() {
    let _serial = serial();
    let b = TestBroker::start();
    let load = Load::start(&b.pipe);
    let mut threads: Vec<JoinHandle<Listened>> = (0..CTL_CLIENTS)
        .map(|i| {
            let pipe = b.pipe.clone();
            std::thread::spawn(move || listen_ctl(&pipe, i))
        })
        .collect();
    for protocol in [Some(PROTOCOL_VERSION + 1), None] {
        let pipe = b.pipe.clone();
        threads.push(std::thread::spawn(move || listen_refused(&pipe, protocol)));
    }
    let mut results = Vec::new();
    let mut panics = Vec::new();
    for t in threads {
        match t.join() {
            Ok(l) => results.push(l),
            Err(e) => panics.push(panic_text(e)),
        }
    }
    let (accepted, publisher_errors) = load.finish();
    let pushes: usize = results.iter().map(|l| l.pushes).sum();
    let report: Vec<String> = results
        .iter()
        .map(|l| {
            format!(
                "{}: pushes={} advanced={:?} other={:?}",
                l.who, l.pushes, l.advanced, l.other
            )
        })
        .collect();
    let summary = format!(
        "{report:?}; load: {accepted} Learns accepted; publisher errors {publisher_errors:?}; panics {panics:?}"
    );
    assert!(
        pushes == 0,
        "C-47: UserLayerChanged is pushed only to accepted Tip clients (fix note R5): {pushes} pushes reached Ctl, \
         refused or Hello-less connections; {summary}"
    );
    let ctl_ok = results
        .iter()
        .filter(|l| l.advanced.is_some() && l.other.is_empty())
        .count();
    let advanced = results.iter().filter(|l| l.advanced == Some(true)).count();
    assert!(
        panics.is_empty() && publisher_errors.is_empty() && ctl_ok == CTL_CLIENTS,
        "C-47 (test harness): every Ctl client gets Welcome and a Status reply and nothing else; {summary}"
    );
    assert!(
        advanced == CTL_CLIENTS,
        "C-47 (test validity): a new generation was published while each Ctl client listened \
         ({advanced} of {CTL_CLIENTS}); {summary}"
    );
}
