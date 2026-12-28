//! Unit tests for the broker's request handling and publishing (C-39, C-40, C-47, C-48). They run on Windows only,
//! because publishing creates a named section. Each test works in its own scratch directory.

use super::*;
use std::sync::Arc;
use std::sync::mpsc::{TryRecvError, sync_channel};

/// Serialises the tests of this module. Each test opens its own service, and `section.rs` documents that
/// creating named sections can fail intermittently, so concurrent opens in one test process are avoided.
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// A scratch directory under the system temporary directory, removed on drop. Holding it also holds the
/// module's serial lock, so one test runs at a time.
struct Scratch {
    dir: PathBuf,
    _serial: std::sync::MutexGuard<'static, ()>,
}

impl Scratch {
    fn new(name: &str) -> Scratch {
        let serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
        let dir =
            std::env::temp_dir().join(format!("rpy-broker-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch directory");
        Scratch {
            dir,
            _serial: serial,
        }
    }

    fn shared(&self) -> PathBuf {
        self.dir.join("shared")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn open_with(s: &Scratch, config: Option<&str>) -> Service {
    std::fs::create_dir_all(s.shared()).expect("shared directory");
    if let Some(text) = config {
        std::fs::write(s.shared().join("config.toml"), text).expect("config");
    }
    let stop = Arc::new(AtomicBool::new(false));
    Service::open(&s.dir.join("data"), &s.shared(), stop).expect("service opens")
}

fn open(s: &Scratch) -> Service {
    open_with(s, None)
}

fn ctx(kind: ClientKind) -> ClientCtx {
    ClientCtx {
        kind,
        limiter: crate::rules::LearnRateLimiter::new(),
    }
}

fn wire(text: &str, pinyin: &[&str]) -> LearnRecordWire {
    LearnRecordWire {
        text: text.to_string(),
        syllables: pinyin.iter().map(|s| (*s).to_string()).collect(),
    }
}

fn answer(service: &Service, c: &mut ClientCtx, req: Request) -> Response {
    service.dispatch(c, req).response
}

fn error_of(code: &str) -> Response {
    Response::Error {
        code: code.to_string(),
    }
}

#[test]
fn opening_publishes_the_first_generation() {
    let s = Scratch::new("open-publish");
    let service = open(&s);
    assert_eq!(service.generation(), 1);
    let mut c = ctx(ClientKind::Tip);
    match answer(&service, &mut c, Request::GetUserLayer) {
        Response::UserLayer {
            generation,
            mapping,
            size,
        } => {
            assert_eq!(generation, 1);
            assert!(!mapping.is_empty());
            assert!(size > 0);
        }
        other => panic!("unexpected response {other:?}"),
    }
    service.close_layers();
}

#[test]
fn every_learn_forget_and_clear_publishes_a_generation_and_pushes_a_change() {
    let s = Scratch::new("publish");
    let service = open(&s);
    let (tx, rx) = sync_channel(16);
    let sub = service.subscribe(tx);
    let mut c = ctx(ClientKind::Tip);

    let learned = answer(
        &service,
        &mut c,
        Request::Learn {
            record: wire("你好", &["ni", "hao"]),
        },
    );
    assert_eq!(learned, Response::Ok);
    assert_eq!(service.generation(), 2);
    assert_eq!(
        rx.try_recv(),
        Ok(Response::UserLayerChanged { generation: 2 })
    );

    let forgot = answer(
        &service,
        &mut c,
        Request::Forget {
            record: wire("你好", &["ni", "hao"]),
        },
    );
    assert_eq!(forgot, Response::Ok);
    assert_eq!(service.generation(), 3);
    assert_eq!(
        rx.try_recv(),
        Ok(Response::UserLayerChanged { generation: 3 })
    );

    let mut ctl = ctx(ClientKind::Ctl);
    let cleared = answer(&service, &mut ctl, Request::Clear);
    assert_eq!(cleared, Response::Cleared);
    assert_eq!(service.generation(), 4);
    assert_eq!(
        rx.try_recv(),
        Ok(Response::UserLayerChanged { generation: 4 })
    );

    drop(sub);
    assert_eq!(rx.try_recv(), Err(TryRecvError::Disconnected));
    service.close_layers();
}

#[test]
fn subscribe_reads_the_current_generation_and_queues_the_next_publish() {
    let s = Scratch::new("subscribe-generation");
    let service = open(&s);
    let mut c = ctx(ClientKind::Tip);
    // A publish before the subscription is covered by the generation the subscription returns, so it is not queued.
    let learned = answer(
        &service,
        &mut c,
        Request::Learn {
            record: wire("你好", &["ni", "hao"]),
        },
    );
    assert_eq!(learned, Response::Ok);
    assert_eq!(service.generation(), 2);

    let (tx, rx) = sync_channel(16);
    let sub = service.subscribe(tx);
    assert_eq!(sub.generation, 2);
    assert_eq!(rx.try_recv(), Err(TryRecvError::Empty));

    let forgot = answer(
        &service,
        &mut c,
        Request::Forget {
            record: wire("你好", &["ni", "hao"]),
        },
    );
    assert_eq!(forgot, Response::Ok);
    assert_eq!(
        rx.try_recv(),
        Ok(Response::UserLayerChanged { generation: 3 })
    );
    drop(sub);
    service.close_layers();
}

#[test]
fn dropping_a_subscription_stops_its_pushes_and_leaves_others_running() {
    let s = Scratch::new("subscribe-drop");
    let service = open(&s);
    let mut c = ctx(ClientKind::Tip);
    let (gone_tx, gone_rx) = sync_channel(16);
    let (kept_tx, kept_rx) = sync_channel(16);
    let gone = service.subscribe(gone_tx);
    let kept = service.subscribe(kept_tx);
    assert_eq!(gone.generation, 1);
    drop(gone);
    // The dropped subscriber's sender is removed, so its receiver reports disconnection and gets no push.
    assert_eq!(gone_rx.try_recv(), Err(TryRecvError::Disconnected));

    let learned = answer(
        &service,
        &mut c,
        Request::Learn {
            record: wire("你好", &["ni", "hao"]),
        },
    );
    assert_eq!(learned, Response::Ok);
    assert_eq!(
        kept_rx.try_recv(),
        Ok(Response::UserLayerChanged { generation: 2 })
    );
    assert_eq!(gone_rx.try_recv(), Err(TryRecvError::Disconnected));
    drop(kept);
    service.close_layers();
}

#[test]
fn an_invalid_learn_record_is_refused_without_publishing() {
    let s = Scratch::new("invalid-record");
    let service = open(&s);
    let mut c = ctx(ClientKind::Tip);
    let empty_text = answer(
        &service,
        &mut c,
        Request::Learn {
            record: wire("", &["ni"]),
        },
    );
    assert_eq!(empty_text, error_of("E-12"));
    let bad_syllable = answer(
        &service,
        &mut c,
        Request::Learn {
            record: wire("你", &["xx"]),
        },
    );
    assert_eq!(bad_syllable, error_of("E-12"));
    assert_eq!(service.generation(), 1);
    service.close_layers();
}

#[test]
fn a_learn_is_refused_when_the_config_turns_learning_off() {
    let s = Scratch::new("learning-off");
    let service = open_with(&s, Some("schema = 1\n\n[dictionary]\nlearning = false\n"));
    let mut c = ctx(ClientKind::Tip);
    let refused = answer(
        &service,
        &mut c,
        Request::Learn {
            record: wire("你好", &["ni", "hao"]),
        },
    );
    assert_eq!(refused, error_of("E-18"));
    assert_eq!(service.generation(), 1);
    service.close_layers();
}

#[test]
fn requests_from_the_wrong_client_kind_are_refused_with_e18() {
    let s = Scratch::new("kinds");
    let service = open(&s);
    let mut ctl = ctx(ClientKind::Ctl);
    let learn = answer(
        &service,
        &mut ctl,
        Request::Learn {
            record: wire("你好", &["ni", "hao"]),
        },
    );
    assert_eq!(learn, error_of("E-18"));
    let mut tip = ctx(ClientKind::Tip);
    let clear = answer(&service, &mut tip, Request::Clear);
    assert_eq!(clear, error_of("E-18"));
    service.close_layers();
}

#[test]
fn set_script_is_persisted_and_reported_by_status() {
    let s = Scratch::new("script");
    let service = open(&s);
    let mut c = ctx(ClientKind::Tip);
    let set = answer(
        &service,
        &mut c,
        Request::SetScript {
            script: "traditional".to_string(),
        },
    );
    assert_eq!(set, Response::Ok);
    match answer(&service, &mut c, Request::Status) {
        Response::Status { script, .. } => assert_eq!(script, "traditional"),
        other => panic!("unexpected response {other:?}"),
    }
    let saved = std::fs::read_to_string(s.shared().join("state.toml")).expect("state file");
    assert_eq!(
        rpy_core::parse_state(&saved).expect("valid state").script,
        rpy_engine::Script::Traditional
    );
    service.close_layers();
}

#[test]
fn shutdown_sets_the_stop_flag_and_closes_the_connection() {
    let s = Scratch::new("shutdown");
    let service = open(&s);
    let mut ctl = ctx(ClientKind::Ctl);
    let reply = service.dispatch(&mut ctl, Request::Shutdown);
    assert_eq!(reply.response, Response::Ok);
    assert!(reply.close);
    assert!(service.stop.load(Ordering::SeqCst));
    service.close_layers();
}

#[test]
fn ensure_default_config_writes_a_parseable_template_and_never_overwrites() {
    let s = Scratch::new("default-config");
    let shared = s.shared();
    std::fs::create_dir_all(&shared).expect("shared directory");
    ensure_default_config(&shared).expect("first write");
    let text = std::fs::read_to_string(shared.join("config.toml")).expect("config file");
    assert_eq!(
        rpy_core::Config::parse(&text).expect("template parses"),
        rpy_core::Config::default()
    );
    std::fs::write(shared.join("config.toml"), "schema = 1\n").expect("user edit");
    ensure_default_config(&shared).expect("second call");
    assert_eq!(
        std::fs::read_to_string(shared.join("config.toml")).expect("config file"),
        "schema = 1\n"
    );
}

/// Reads the broker log of a scratch service (`data\logs\broker.log`).
fn broker_log(s: &Scratch) -> String {
    std::fs::read_to_string(s.dir.join("data").join("logs").join("broker.log")).unwrap_or_default()
}

#[test]
fn a_diag_code_with_free_text_and_a_newline_is_logged_as_invalid() {
    // INV-13: a hostile client's text, and a newline that would forge a second log line, never reach the log.
    let s = Scratch::new("diag-canary");
    let service = open(&s);
    let before = broker_log(&s).lines().count();
    let mut c = ctx(ClientKind::Tip);
    let canary = "CANARY-7f3a91";
    let code = format!("E-25 {canary}\nforged 1700000000 layer_published generation=99");
    let reply = answer(&service, &mut c, Request::Diag { code, count: 2 });
    assert_eq!(reply, Response::Ok);
    let text = broker_log(&s);
    assert!(!text.contains(canary), "the canary must not be logged");
    assert!(!text.contains("forged"), "a forged line must not be logged");
    let new_lines: Vec<&str> = text.lines().skip(before).collect();
    assert_eq!(new_lines.len(), 1, "exactly one new line: {new_lines:?}");
    assert_eq!(new_lines[0].split_whitespace().nth(1), Some("diag"));
    assert!(
        new_lines[0].ends_with("code=invalid count=2"),
        "{}",
        new_lines[0]
    );
}

#[test]
fn a_diag_with_an_a11_id_is_logged_with_the_id() {
    let s = Scratch::new("diag-a11");
    let service = open(&s);
    let mut c = ctx(ClientKind::Tip);
    let reply = answer(
        &service,
        &mut c,
        Request::Diag {
            code: "E-25".to_string(),
            count: 1,
        },
    );
    assert_eq!(reply, Response::Ok);
    assert!(broker_log(&s).contains("diag code=E-25 count=1"));
}

#[test]
fn reload_config_clears_error_when_invalid_file_is_removed() {
    let s = Scratch::new("reload-remove");
    let service = open_with(&s, Some("not valid toml ====\n"));
    let mut c = ctx(ClientKind::Tip);
    match answer(&service, &mut c, Request::Status) {
        Response::Status { config_error, .. } => assert_eq!(config_error.as_deref(), Some("E-13")),
        other => panic!("unexpected {other:?}"),
    }
    std::fs::remove_file(s.shared().join("config.toml")).expect("remove invalid config");
    service.reload_config();
    match answer(&service, &mut c, Request::Status) {
        Response::Status { config_error, .. } => assert_eq!(config_error, None),
        other => panic!("unexpected {other:?}"),
    }
    service.close_layers();
}
