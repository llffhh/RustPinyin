//! Acceptance tests: the broker and the IPC client, started in-process with
//! `rpy_broker::start` on a unique pipe and temporary directories (design.md B.7).
//! Covers C-39, C-46 (live), C-47, C-48, C-49, C-50, C-51, C-52, C-53, C-54, E-06, E-11,
//! E-12, E-16, E-17, E-18 (including the Learn rate limit), E-19, E-20, E-21, E-22, INV-12
//! (broker side), INV-13, INV-18 (store side), and C-80's rule that the broker ignores RPY_PIPE_NAME.
//! Windows-only.
#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use rpy_acceptance::win::*;
use rpy_acceptance::*;
use rpy_core::ipc::{Client, ClientKind, PROTOCOL_VERSION, Request, Response};
use rpy_dict::CompiledLexicon;
use rpy_engine::{LexiconSource, SyllablePattern};

const SEC: Duration = Duration::from_secs(1);

fn generation(c: &mut Client) -> u64 {
    match status(c) {
        Response::Status { generation, .. } => generation,
        _ => unreachable!(),
    }
}

fn learn(c: &mut Client, text: &str, pinyin: &str) -> Response {
    req(
        c,
        &Request::Learn {
            record: wire(text, pinyin),
        },
    )
}

#[track_caller]
fn assert_ok(r: &Response, what: &str) {
    assert!(matches!(r, Response::Ok), "{what}: expected Ok, got {r:?}");
}

#[track_caller]
fn assert_error(r: &Response, code: &str, what: &str) {
    assert_eq!(error_code(r), Some(code), "{what}: got {r:?}");
}

fn wait_for_entries(c: &mut Client, n: usize) -> bool {
    wait_until(2 * SEC, || status_entries(c) == n)
}

fn layer_texts(c: &mut Client) -> (u64, Vec<String>) {
    match req(c, &Request::GetUserLayer) {
        Response::UserLayer {
            generation,
            mapping,
            size,
        } => {
            let bytes = read_mapping(&mapping, size as usize);
            let l = must(
                CompiledLexicon::from_bytes(bytes),
                "C-47: the section holds a valid .rpylex",
            );
            assert_eq!(l.meta().kind, rpy_dict::DataKind::UserLayer, "C-47: a UserLayer");
            let mut out = Vec::new();
            for p in ["ni hao", "bei jing", "ni", "shang hai"] {
                let pat: Vec<_> = syls(p).into_iter().map(|s| SyllablePattern::AnyOf(vec![s])).collect();
                l.lookup(&pat, &mut out);
            }
            (generation, out.into_iter().map(|e| e.text).collect())
        }
        other => panic!("C-47: GetUserLayer answers UserLayer, got {other:?}"),
    }
}

fn export_to(ctl: &mut Client, path: &Path) -> Response {
    req(
        ctl,
        &Request::Export {
            path: path.to_str().unwrap().to_string(),
        },
    )
}

fn import_from(ctl: &mut Client, path: &Path) -> Response {
    req(
        ctl,
        &Request::Import {
            path: path.to_str().unwrap().to_string(),
        },
    )
}

// ----------------------------------------------------------------------------- C-39

#[test]
fn c39_broker_creates_dirs_and_default_config() {
    let b = TestBroker::start();
    assert!(
        b.data_dir.is_dir() && b.shared_dir.is_dir(),
        "C-52: missing directories are created"
    );
    let text = std::fs::read_to_string(b.shared_dir.join("config.toml")).expect("C-39: config.toml created");
    assert_eq!(
        text,
        rpy_core::default_config_text(),
        "C-39: the broker writes default_config_text()"
    );
}

#[test]
fn c39_existing_config_is_never_rewritten() {
    let b = TestBroker::prepare();
    std::fs::create_dir_all(&b.shared_dir).unwrap();
    let mine = "# my config\nschema = 1\n[candidates]\npage_size = 7\n";
    std::fs::write(b.shared_dir.join("config.toml"), mine).unwrap();
    let mut b = b.start_prepared();
    let mut tip = b.tip();
    learn(&mut tip, "你好", "ni hao");
    b.stop();
    assert_eq!(
        std::fs::read_to_string(b.shared_dir.join("config.toml")).unwrap(),
        mine,
        "C-39: never rewrites an existing config"
    );
}

#[test]
fn c39_learning_off_rejects_learn_within_1s() {
    let b = TestBroker::start();
    let mut tip = b.tip();
    assert_ok(&learn(&mut tip, "你好", "ni hao"), "C-39: Learn while learning = true");
    std::fs::write(
        b.shared_dir.join("config.toml"),
        "schema = 1\n[dictionary]\nlearning = false\n",
    )
    .unwrap();
    std::thread::sleep(Duration::from_millis(1300));
    assert_error(
        &learn(&mut tip, "北京", "bei jing"),
        "E-18",
        "C-39/E-18: Learn rejected while learning = false",
    );
    match status(&mut tip) {
        Response::Status { learning, entries, .. } => {
            assert!(!learning, "C-53: Status reports the effective learning flag");
            assert_eq!(entries, 1);
        }
        _ => unreachable!(),
    }
    std::fs::write(b.shared_dir.join("config.toml"), "schema = 1\n").unwrap();
    std::thread::sleep(Duration::from_millis(1300));
    assert_ok(
        &learn(&mut tip, "北京", "bei jing"),
        "C-39: re-read within 1 s of a change",
    );
}

#[test]
fn c53_config_error_reported() {
    let b = TestBroker::start();
    let mut tip = b.tip();
    std::fs::write(b.shared_dir.join("config.toml"), "[input\n").unwrap();
    let got = wait_until(
        2 * SEC,
        || matches!(status(&mut tip), Response::Status { config_error: Some(ref c), .. } if c == "E-13"),
    );
    assert!(got, "C-38/C-53: Status reports the config error code E-13");
    std::fs::write(
        b.shared_dir.join("config.toml"),
        "schema = 1\n[candidates]\npage_size = 99\n",
    )
    .unwrap();
    let got = wait_until(
        2 * SEC,
        || matches!(status(&mut tip), Response::Status { config_error: Some(ref c), .. } if c == "E-14"),
    );
    assert!(got, "C-53: Status reports the config error code E-14");
    std::fs::write(b.shared_dir.join("config.toml"), "schema = 1\n").unwrap();
    let got = wait_until(2 * SEC, || {
        matches!(status(&mut tip), Response::Status { config_error: None, .. })
    });
    assert!(got, "C-53: no config error once the file is valid");
}

// ----------------------------------------------------------------------------- C-47

#[test]
fn c47_user_layer_published_and_regenerated() {
    let b = TestBroker::start();
    let mut tip = b.tip();
    let mut watcher = b.tip();
    let (g0, t0) = layer_texts(&mut tip);
    assert!(t0.is_empty(), "C-47: an empty store publishes an empty layer");
    assert_ok(&learn(&mut tip, "你好", "ni hao"), "Learn");
    let got = wait_until(
        SEC + Duration::from_millis(200),
        || matches!(watcher.poll_notification(), Some(Response::UserLayerChanged { generation }) if generation > g0),
    );
    assert!(got, "C-47: UserLayerChanged pushed to every Tip client within 1 s");
    let (g1, t1) = layer_texts(&mut tip);
    assert!(g1 > g0, "C-47: a new generation after Learn");
    assert!(
        t1.contains(&"你好".to_string()),
        "C-47: the new generation holds the learned entry"
    );
}

#[test]
fn c47_section_is_read_only() {
    let b = TestBroker::start();
    let mut tip = b.tip();
    learn(&mut tip, "你好", "ni hao");
    match req(&mut tip, &Request::GetUserLayer) {
        Response::UserLayer { mapping, size, .. } => {
            assert!(size > 0);
            assert!(!mapping_writable(&mapping), "C-47: the section is read-only to clients");
        }
        other => panic!("C-47: {other:?}"),
    }
}

#[test]
fn c47_every_mutation_publishes_a_new_generation() {
    let b = TestBroker::start();
    let mut tip = b.tip();
    let mut ctl = b.ctl();
    let dir = tempfile::tempdir().unwrap();
    let mut last = generation(&mut tip);
    let mut step = |what: &str, tip: &mut Client, f: &mut dyn FnMut() -> Response| {
        let r = f();
        assert!(error_code(&r).is_none(), "{what}: {r:?}");
        let ok = wait_until(SEC + Duration::from_millis(200), || generation(tip) > last);
        assert!(ok, "C-47: a new generation within 1 s after {what}");
        last = generation(tip);
    };
    let mut t2 = b.tip();
    step("Learn", &mut tip, &mut || learn(&mut t2, "你好", "ni hao"));
    step("Forget", &mut tip, &mut || {
        req(
            &mut t2,
            &Request::Forget {
                record: wire("你好", "ni hao"),
            },
        )
    });
    let f = dir.path().join("in.txt");
    std::fs::copy(fixture("import_valid.txt"), &f).unwrap();
    step("Import", &mut tip, &mut || import_from(&mut ctl, &f));
    step("Clear", &mut tip, &mut || req(&mut ctl, &Request::Clear));
    step("RestoreLatestBackup", &mut tip, &mut || {
        req(&mut ctl, &Request::RestoreLatestBackup)
    });
}

// ----------------------------------------------------------------------------- C-48 / E-17 / E-18

#[test]
fn c48_connect_returns_current_generation() {
    let b = TestBroker::start();
    let (mut c, g) = must(Client::connect(&b.pipe, ClientKind::Tip, 5_000), "connect");
    assert_eq!(
        generation(&mut c),
        g,
        "C-48/C-53: Welcome carries the current generation"
    );
}

#[test]
fn e17_first_frame_must_be_hello() {
    let b = TestBroker::start();
    let mut raw = RawPipe::open(&b.pipe).expect("open pipe");
    raw.send(&Request::Status);
    match raw.recv(5 * SEC) {
        Some(Ok(r)) => assert_error(&r, "E-17", "C-48/E-17: first frame not Hello"),
        other => panic!("C-48: expected Error{{E-17}}, got {other:?}"),
    }
    assert!(raw.disconnected_within(5 * SEC), "C-48: the broker disconnects");
}

#[test]
fn e17_wrong_protocol_version() {
    let b = TestBroker::start();
    let mut raw = RawPipe::open(&b.pipe).expect("open pipe");
    raw.send(&Request::Hello {
        protocol: PROTOCOL_VERSION + 1,
        kind: ClientKind::Tip,
    });
    match raw.recv(5 * SEC) {
        Some(Ok(r)) => assert_error(&r, "E-17", "C-48/E-17: wrong protocol"),
        other => panic!("C-48: expected Error{{E-17}}, got {other:?}"),
    }
    assert!(raw.disconnected_within(5 * SEC), "C-48: the broker disconnects");
}

#[test]
fn c48_raw_hello_gets_welcome() {
    let b = TestBroker::start();
    let mut raw = RawPipe::open(&b.pipe).expect("open pipe");
    raw.send(&Request::Hello {
        protocol: PROTOCOL_VERSION,
        kind: ClientKind::Tip,
    });
    match raw.recv(5 * SEC) {
        Some(Ok(Response::Welcome { protocol, .. })) => assert_eq!(protocol, PROTOCOL_VERSION),
        other => panic!("C-48: expected Welcome, got {other:?}"),
    }
}

#[test]
fn e18_operations_limited_by_client_kind() {
    let b = TestBroker::start();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("x.txt").to_str().unwrap().to_string();
    let mut tip = b.tip();
    for r in [
        Request::Export { path: path.clone() },
        Request::Import { path: path.clone() },
        Request::Clear,
        Request::RestoreLatestBackup,
        Request::Shutdown,
    ] {
        let mut t = b.tip();
        assert_error(&req(&mut t, &r), "E-18", &format!("C-48/E-18: {r:?} from a Tip client"));
    }
    let mut ctl = b.ctl();
    for r in [
        Request::Learn {
            record: wire("你好", "ni hao"),
        },
        Request::Forget {
            record: wire("你好", "ni hao"),
        },
        Request::SetScript {
            script: "traditional".into(),
        },
    ] {
        let mut c = b.ctl();
        assert_error(&req(&mut c, &r), "E-18", &format!("C-48/E-18: {r:?} from a Ctl client"));
    }
    assert_eq!(status_entries(&mut tip), 0, "E-18: rejected requests change nothing");
    assert!(
        matches!(status(&mut ctl), Response::Status { .. }),
        "Status is allowed for both kinds"
    );
}

#[test]
fn e18_low_integrity_client_rejected() {
    let b = TestBroker::start();
    let helper = PathBuf::from(env!("CARGO_BIN_EXE_rpy-acc-helper"));
    let code = spawn_low_integrity(&helper, &["client", &pipe_path(&b.pipe)]).wait(15 * SEC);
    assert_eq!(
        code,
        Some(0),
        "C-48/E-18: a Low-integrity client is refused (helper exit codes: 0 refused, 1 accepted, 2 other reply, 3 no reply)"
    );
    let mut tip = b.tip();
    assert_eq!(status_entries(&mut tip), 0);
}

// ----------------------------------------------------------------------------- C-49 / E-12 / E-19 / E-22 / E-11

#[test]
fn e12_invalid_learn_and_forget_records() {
    let b = TestBroker::start();
    let mut tip = b.tip();
    let long = "好".repeat(33);
    for (t, p) in [
        ("", "ni"),
        (long.as_str(), "hao"),
        ("你", "xx"),
        ("你", "NI"),
        ("你", "ni3"),
    ] {
        assert_error(&learn(&mut tip, t, p), "E-12", &format!("C-49/E-12: Learn {t:?} {p:?}"));
        assert_error(
            &req(&mut tip, &Request::Forget { record: wire(t, p) }),
            "E-12",
            "C-49/E-12: Forget",
        );
    }
    assert_eq!(status_entries(&mut tip), 0);
}

#[test]
fn c49_e18_learn_rate_limit() {
    let b = TestBroker::start();
    let mut raw = RawPipe::open(&b.pipe).expect("open pipe");
    raw.send(&Request::Hello {
        protocol: PROTOCOL_VERSION,
        kind: ClientKind::Tip,
    });
    assert!(matches!(raw.recv(5 * SEC), Some(Ok(Response::Welcome { .. }))));
    // RawPipe reads on its own thread, so sending all 300 first cannot block on replies.
    let start = std::time::Instant::now();
    for i in 0..300 {
        raw.send(&Request::Learn {
            record: wire(&format!("词{i}"), "ci"),
        });
    }
    let (mut ok, mut limited) = (0usize, 0usize);
    while ok + limited < 300 {
        match raw.recv(10 * SEC) {
            Some(Ok(Response::Ok)) => ok += 1,
            Some(Ok(Response::Error { code })) if code == "E-18" => limited += 1,
            Some(Ok(Response::UserLayerChanged { .. })) => {}
            other => panic!(
                "C-49: every Learn gets Ok or Error{{E-18}} ({} answered so far), got {other:?}",
                ok + limited
            ),
        }
    }
    // Window from the first send to the last reply: the broker sees every Learn inside it.
    let window = start.elapsed();
    let allowed = 50 * (window.as_secs() as usize + 2);
    assert!(
        ok >= 1 && ok <= allowed,
        "C-49: at most 50 Learn per second per client; {ok} of 300 accepted in {window:?}"
    );
    if window < Duration::from_secs(4) {
        assert!(limited >= 1, "C-49/E-18: a Learn over the limit gets Error{{E-18}}");
    }
    std::thread::sleep(Duration::from_millis(1500));
    let mut tip = b.tip();
    assert_eq!(
        status_entries(&mut tip),
        ok,
        "C-49/E-18: a rate-limited Learn is not stored ({limited} limited)"
    );
}

#[test]
fn e19_bad_set_script_value() {
    let b = TestBroker::start();
    let mut raw = RawPipe::open(&b.pipe).expect("open pipe");
    raw.send(&Request::Hello {
        protocol: PROTOCOL_VERSION,
        kind: ClientKind::Tip,
    });
    assert!(matches!(raw.recv(5 * SEC), Some(Ok(Response::Welcome { .. }))));
    raw.send(&Request::SetScript {
        script: "klingon".into(),
    });
    match raw.recv(5 * SEC) {
        Some(Ok(r)) => assert_error(&r, "E-19", "C-49/E-19: SetScript must be simplified or traditional"),
        Some(Err(())) => {}
        None => panic!("E-19: no reply and no disconnect"),
    }
    assert!(
        raw.disconnected_within(5 * SEC),
        "E-19: the broker disconnects the client"
    );
    assert!(
        !b.shared_dir.join("state.toml").exists() || {
            let t = std::fs::read_to_string(b.shared_dir.join("state.toml")).unwrap();
            !t.contains("klingon")
        }
    );
}

#[test]
fn e19_garbage_frame_disconnects() {
    let b = TestBroker::start();
    let mut raw = RawPipe::open(&b.pipe).expect("open pipe");
    raw.send(&Request::Hello {
        protocol: PROTOCOL_VERSION,
        kind: ClientKind::Tip,
    });
    assert!(matches!(raw.recv(5 * SEC), Some(Ok(Response::Welcome { .. }))));
    let mut f = 9u32.to_le_bytes().to_vec();
    f.extend_from_slice(b"not json!");
    raw.send_bytes(&f).unwrap();
    assert!(
        raw.disconnected_within(5 * SEC),
        "C-46/E-19: the broker disconnects a client that sends a bad frame"
    );
    let mut tip = b.tip();
    assert!(
        matches!(status(&mut tip), Response::Status { .. }),
        "the broker keeps serving others"
    );
}

#[test]
fn e22_export_import_paths_must_be_absolute_local_files() {
    let b = TestBroker::start();
    let mut ctl = b.ctl();
    let dir = tempfile::tempdir().unwrap();
    let ok = dir.path().join("ok.txt");
    let ok = ok.to_str().unwrap();
    for bad in [
        "relative.txt".to_string(),
        r"..\up.txt".to_string(),
        r"\\?\C:\Windows\Temp\x.txt".to_string(),
        r"\\.\C:\x.txt".to_string(),
        r"\\server\share\x.txt".to_string(),
        format!("{ok}:stream"),
        r"C:x.txt".to_string(),
        String::new(),
    ] {
        assert_error(
            &req(&mut ctl, &Request::Export { path: bad.clone() }),
            "E-22",
            &format!("C-49/E-22: Export {bad:?}"),
        );
        assert_error(
            &req(&mut ctl, &Request::Import { path: bad.clone() }),
            "E-22",
            &format!("C-49/E-22: Import {bad:?}"),
        );
    }
    assert!(
        matches!(
            req(&mut ctl, &Request::Export { path: ok.to_string() }),
            Response::Exported { entries: 0 }
        ),
        "C-49: a valid absolute path"
    );
}

#[test]
fn e11_export_io_failure() {
    let b = TestBroker::start();
    let mut ctl = b.ctl();
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("no-such-dir").join("out.txt");
    assert_error(
        &export_to(&mut ctl, &missing),
        "E-11",
        "E-11: cannot write the export file",
    );
    assert!(!missing.exists());
    assert_error(
        &export_to(&mut ctl, dir.path()),
        "E-11",
        "E-11: the path is a directory",
    );
}

// ----------------------------------------------------------------------------- C-34 / C-35 / C-36 through the broker

#[test]
fn c35_import_and_export_through_broker() {
    let b = TestBroker::start();
    let mut ctl = b.ctl();
    let mut tip = b.tip();
    let dir = tempfile::tempdir().unwrap();
    let mixed = dir.path().join("mixed.txt");
    std::fs::copy(fixture("import_mixed.txt"), &mixed).unwrap();
    match import_from(&mut ctl, &mixed) {
        Response::Imported {
            added,
            merged,
            skipped,
            first_errors,
        } => {
            assert_eq!((added, merged, skipped), (2, 0, 3), "C-35: counts");
            let lines: Vec<usize> = first_errors.iter().map(|e| e.0).collect();
            assert_eq!(lines, [3, 4, 5], "C-80: first skipped line numbers");
            assert!(first_errors.iter().all(|e| e.1 == "E-10"), "E-10 codes");
        }
        other => panic!("C-35: Import answers Imported, got {other:?}"),
    }
    assert_eq!(status_entries(&mut tip), 2);
    let out = dir.path().join("out.txt");
    assert!(
        matches!(export_to(&mut ctl, &out), Response::Exported { entries: 2 }),
        "C-34: Exported"
    );
    let text = std::fs::read_to_string(&out).unwrap();
    assert!(text.starts_with("# rustpinyin-userdict v1"), "C-34: header");
    assert_eq!(text.lines().count(), 3);
    let none = dir.path().join("no-header.txt");
    std::fs::copy(fixture("import_no_header.txt"), &none).unwrap();
    assert_error(&import_from(&mut ctl, &none), "E-09", "E-09 through the broker");
    assert!(
        matches!(req(&mut ctl, &Request::Clear), Response::Cleared),
        "C-36: Cleared"
    );
    assert_eq!(status_entries(&mut tip), 0);
}

// ----------------------------------------------------------------------------- C-50 / E-16 / E-20

#[test]
fn e16_no_pipe() {
    let name = unique_pipe_name();
    let t = std::time::Instant::now();
    expect_err(Client::connect(&name, ClientKind::Tip, 500), "E-16", "E-16: no pipe");
    assert!(
        t.elapsed() < Duration::from_secs(5),
        "E-16: connect honours its timeout"
    );
}

#[test]
fn e20_server_identity_checked_and_nothing_sent() {
    let name = unique_pipe_name();
    let helper = PathBuf::from(env!("CARGO_BIN_EXE_rpy-acc-helper"));
    let server = spawn_low_integrity(&helper, &["server", &pipe_path(&name), "20"]);
    assert!(
        wait_pipe_exists(&name, 10 * SEC),
        "the Low-integrity helper serves the pipe"
    );
    expect_err(
        Client::connect(&name, ClientKind::Tip, 3_000),
        "E-20",
        "C-50/E-20: Low-integrity pipe server",
    );
    assert_eq!(
        server.wait(15 * SEC),
        Some(0),
        "C-50: the client sends nothing to a server that fails the check"
    );
}

// ----------------------------------------------------------------------------- C-51 / E-21

#[test]
fn e21_second_broker_on_same_pipe() {
    let b = TestBroker::start();
    let second = rpy_broker::BrokerOptions {
        data_dir: b.root.path().join("data2"),
        shared_dir: b.root.path().join("shared2"),
        pipe_name: b.pipe.clone(),
    };
    expect_err(
        rpy_broker::start(second),
        "E-21",
        "C-51/E-21: only one broker serves a pipe name",
    );
    let mut tip = b.tip();
    assert!(
        matches!(status(&mut tip), Response::Status { .. }),
        "C-51: the first broker keeps serving"
    );
}

#[test]
fn e21_squatted_pipe() {
    let b = TestBroker::prepare();
    let h = squat_pipe(&b.pipe);
    expect_err(rpy_broker::start(b.options()), "E-21", "C-51/E-21: squatted name");
    unsafe {
        let _ = windows::Win32::Foundation::CloseHandle(h);
    }
}

// ----------------------------------------------------------------------------- C-52 (executable)

#[test]
fn c52_broker_executable() {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("d");
    let shared = root.path().join("s");
    let pipe = unique_pipe_name();
    let exe = bin_path("rpy-broker");
    assert_eq!(pe_subsystem(&exe), 2, "C-52: no console window (Windows GUI subsystem)");
    let args = [
        "--data-dir",
        data.to_str().unwrap(),
        "--shared-dir",
        shared.to_str().unwrap(),
        "--pipe-name",
        &pipe,
    ];
    // C-80: only rpy-ctl reads RPY_PIPE_NAME; the broker takes --pipe-name and ignores the variable.
    let decoy = unique_pipe_name();
    let mut child = Command::new(&exe)
        .args(args)
        .env("RPY_PIPE_NAME", &decoy)
        .spawn()
        .expect("start rpy-broker.exe");
    let up = wait_until(10 * SEC, || Client::connect(&pipe, ClientKind::Ctl, 200).is_ok());
    if !up {
        let _ = child.kill();
        panic!("C-52: rpy-broker.exe serves --pipe-name");
    }
    assert!(
        !wait_pipe_exists(&decoy, Duration::from_millis(300)),
        "C-80: the broker ignores RPY_PIPE_NAME"
    );
    assert!(data.is_dir() && shared.is_dir(), "C-52: creates missing directories");
    assert!(
        shared.join("config.toml").is_file(),
        "C-52/C-39: creates the default config"
    );
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(visible_windows_of(child.id()), 0, "C-52: no visible window");

    let second = Command::new(&exe).args(args).output().expect("second instance");
    assert_eq!(
        second.status.code(),
        Some(0),
        "C-51/E-21: the second instance exits with code 0"
    );

    let mut ctl = must(Client::connect(&pipe, ClientKind::Ctl, 5_000), "connect").0;
    let _ = ctl.request(&Request::Shutdown, 5_000);
    let exited = wait_until(10 * SEC, || matches!(child.try_wait(), Ok(Some(_))));
    if !exited {
        let _ = child.kill();
    }
    assert!(exited, "C-52: exits on Shutdown from a Ctl client");
}

// ----------------------------------------------------------------------------- C-53 / C-33 / E-06

#[test]
fn c53_status_fields() {
    let b = TestBroker::start();
    let mut tip = b.tip();
    match status(&mut tip) {
        Response::Status {
            entries,
            learning,
            script,
            recovered,
            config_error,
            ..
        } => {
            assert_eq!(entries, 0);
            assert!(learning, "C-53: effective learning flag (default true)");
            assert_eq!(script, "simplified", "C-53: persisted script (default simplified)");
            assert_eq!(recovered, None, "C-53: no startup recovery");
            assert_eq!(config_error, None);
        }
        _ => unreachable!(),
    }
    assert_ok(&learn(&mut tip, "你好", "ni hao"), "Learn");
    match status(&mut tip) {
        Response::Status {
            entries, last_backup, ..
        } => {
            assert_eq!(entries, 1, "C-53: entry count");
            assert!(
                last_backup.is_some(),
                "C-33/C-53: a backup is taken before the day's first write"
            );
        }
        _ => unreachable!(),
    }
    assert!(
        b.data_dir.join("logs").join("broker.log").is_file(),
        "C-53: the broker logs to data\\logs\\broker.log"
    );
}

#[test]
fn c53_startup_recovery_reported() {
    let b = TestBroker::prepare();
    std::fs::create_dir_all(&b.data_dir).unwrap();
    {
        let (mut s, _) = must(rpy_dict::UserStore::open(&b.data_dir), "UserStore::open");
        must(
            s.learn(
                &rpy_engine::LearnRecord {
                    text: "你好".into(),
                    syllables: syls("ni hao"),
                },
                1,
            ),
            "learn",
        );
    }
    for e in std::fs::read_dir(&b.data_dir).unwrap().flatten() {
        if e.path().is_file() {
            std::fs::write(e.path(), vec![0x5Au8; 8192]).unwrap();
        }
    }
    let b = b.start_prepared();
    let mut tip = b.tip();
    match status(&mut tip) {
        Response::Status { recovered, entries, .. } => {
            assert_eq!(
                recovered.as_deref(),
                Some("Empty"),
                "C-32/C-53: startup recovery reported"
            );
            assert_eq!(entries, 0);
        }
        _ => unreachable!(),
    }
}

#[test]
fn e06_restore_without_backup_then_with() {
    let b = TestBroker::start();
    let mut ctl = b.ctl();
    let mut tip = b.tip();
    assert_error(
        &req(&mut ctl, &Request::RestoreLatestBackup),
        "E-06",
        "C-53/E-06: no backup to restore",
    );
    assert_ok(&learn(&mut tip, "你好", "ni hao"), "Learn");
    assert!(wait_for_entries(&mut tip, 1));
    match req(&mut ctl, &Request::RestoreLatestBackup) {
        Response::Restored { .. } => {}
        other => panic!("C-53: Restored after the daily backup, got {other:?}"),
    }
    assert_eq!(
        status_entries(&mut tip),
        0,
        "C-33: the backup taken before the day's first write is restored"
    );
}

// ----------------------------------------------------------------------------- C-54 / INV-18

#[test]
fn c54_set_script_persists_state() {
    let b = TestBroker::start();
    let mut tip = b.tip();
    let mut ctl = b.ctl();
    learn(&mut tip, "你好", "ni hao");
    let dir = tempfile::tempdir().unwrap();
    let before = dir.path().join("before.txt");
    export_to(&mut ctl, &before);
    assert_ok(
        &req(
            &mut tip,
            &Request::SetScript {
                script: "traditional".into(),
            },
        ),
        "C-54: SetScript replies Ok",
    );
    let st = std::fs::read_to_string(b.shared_dir.join("state.toml")).expect("C-54: state.toml written");
    assert_eq!(
        must(rpy_core::parse_state(&st), "parse_state").script,
        rpy_engine::Script::Traditional
    );
    assert!(
        matches!(status(&mut tip), Response::Status { ref script, .. } if script == "traditional"),
        "C-53: persisted script"
    );
    assert_ok(
        &req(
            &mut tip,
            &Request::SetScript {
                script: "simplified".into(),
            },
        ),
        "SetScript",
    );
    assert_ok(
        &req(
            &mut tip,
            &Request::SetScript {
                script: "traditional".into(),
            },
        ),
        "SetScript",
    );
    let st = std::fs::read_to_string(b.shared_dir.join("state.toml")).unwrap();
    assert_eq!(
        must(rpy_core::parse_state(&st), "parse_state").script,
        rpy_engine::Script::Traditional,
        "C-54: the latest request wins"
    );
    let after = dir.path().join("after.txt");
    export_to(&mut ctl, &after);
    assert_eq!(
        std::fs::read(&before).unwrap(),
        std::fs::read(&after).unwrap(),
        "INV-18: switching the script never changes the user store"
    );
}

#[test]
fn c40_state_survives_broker_restart() {
    let mut b = TestBroker::start();
    {
        let mut tip = b.tip();
        req(
            &mut tip,
            &Request::SetScript {
                script: "traditional".into(),
            },
        );
    }
    b.stop();
    let b2 = TestBroker {
        handle: None,
        root: tempfile::tempdir().unwrap(),
        data_dir: b.data_dir.clone(),
        shared_dir: b.shared_dir.clone(),
        pipe: unique_pipe_name(),
    };
    let b2 = b2.start_prepared();
    let mut tip = b2.tip();
    assert!(
        matches!(status(&mut tip), Response::Status { ref script, .. } if script == "traditional"),
        "C-40: the choice survives restarts"
    );
}

// ----------------------------------------------------------------------------- INV-12 / INV-13

#[test]
fn inv12_broker_writes_only_data_and_shared_state() {
    let b = TestBroker::start();
    let mut tip = b.tip();
    let mut ctl = b.ctl();
    learn(&mut tip, "你好", "ni hao");
    req(
        &mut tip,
        &Request::SetScript {
            script: "traditional".into(),
        },
    );
    let out = b.root.path().join("export.txt");
    export_to(&mut ctl, &out);
    let inp = b.root.path().join("import.txt");
    std::fs::copy(fixture("import_valid.txt"), &inp).unwrap();
    import_from(&mut ctl, &inp);
    std::thread::sleep(Duration::from_millis(300));
    let mut shared: Vec<String> = std::fs::read_dir(&b.shared_dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    shared.sort();
    assert_eq!(
        shared,
        ["config.toml", "state.toml"],
        "INV-12: under shared\\ only state.toml and the initial config.toml"
    );
    let mut root: Vec<String> = std::fs::read_dir(b.root.path())
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    root.sort();
    assert_eq!(
        root,
        ["data", "export.txt", "import.txt", "shared"],
        "INV-12: nothing written outside data\\, shared\\ and the named export file"
    );
}

#[test]
fn inv13_canary_never_in_logs() {
    const CANARY: &str = "金丝雀测试";
    let b = TestBroker::start();
    let mut tip = b.tip();
    let mut ctl = b.ctl();
    learn(&mut tip, CANARY, "jin si que ce shi");
    learn(&mut tip, CANARY, "jin si que ce shi");
    learn(&mut tip, &"好".repeat(40), "hao"); // rejected record: its text must not be logged either
    req(
        &mut tip,
        &Request::Forget {
            record: wire(CANARY, "jin si que ce shi"),
        },
    );
    req(
        &mut tip,
        &Request::Diag {
            code: "E-05".into(),
            count: 1,
        },
    );
    let dir = tempfile::tempdir().unwrap();
    let inp = dir.path().join("canary.txt");
    std::fs::write(
        &inp,
        format!("# rustpinyin-userdict v1\n{CANARY}\tjin si que ce shi\t2\t1700000000\n{CANARY}\txx\t1\t1\n"),
    )
    .unwrap();
    import_from(&mut ctl, &inp);
    export_to(&mut ctl, &dir.path().join("out.txt"));
    let bad = dir.path().join("no-such").join("out.txt");
    export_to(&mut ctl, &bad);
    std::thread::sleep(Duration::from_millis(500));
    let logs = files_under(&b.data_dir.join("logs"));
    assert!(!logs.is_empty(), "C-53: log files exist");
    let utf8 = CANARY.as_bytes().to_vec();
    let utf16: Vec<u8> = CANARY.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    for f in logs {
        let bytes = std::fs::read(&f).unwrap();
        assert!(
            !bytes.windows(utf8.len()).any(|w| w == utf8.as_slice()),
            "INV-13: canary (UTF-8) found in {}",
            f.display()
        );
        assert!(
            !bytes.windows(utf16.len()).any(|w| w == utf16.as_slice()),
            "INV-13: canary (UTF-16) found in {}",
            f.display()
        );
        let text = String::from_utf8_lossy(&bytes);
        assert!(
            !text.contains("jin si que"),
            "INV-13: no typed pinyin in {}",
            f.display()
        );
    }
}
