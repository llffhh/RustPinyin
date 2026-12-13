//! Unit tests for the shared core: config (C-37, E-13, E-14), state (C-40, E-15), host policy (C-44), candidate
//! placement (C-43) and IPC framing (C-46, E-16 to E-20). They use only the public API.

use rpy_core::ipc::{
    IpcError, IpcErrorKind, MAX_BODY_BYTES, Request, Response, decode_frame, encode_frame,
};
use rpy_core::{
    BrokerAccess, Config, HostTraits, Integrity, RectPx, ScopeKind, SizePx, ThemeSetting,
    UserState, default_config_text, host_policy, load_config, parse_state, place_candidate_window,
    state_to_toml,
};
use rpy_engine::{FuzzyPair, Script};

fn code_of_config(text: &str) -> &'static str {
    Config::parse(text)
        .expect_err("config must be rejected")
        .code()
}

// ----------------------------------------------------------------------------- config (C-37, C-39)

#[test]
fn the_default_template_parses_to_the_default_config() {
    let parsed = Config::parse(default_config_text()).expect("template parses");
    assert_eq!(parsed, Config::default());
}

#[test]
fn a_config_survives_a_to_toml_and_parse_round_trip() {
    let config = Config {
        fuzzy: vec![FuzzyPair::ZZh, FuzzyPair::LN, FuzzyPair::AnAng],
        abbreviation: false,
        traditional_hotkey: false,
        page_size: 7,
        learning: false,
        theme: ThemeSetting::Dark,
        font_size_pt: 12,
    };
    let text = config.to_toml();
    assert_eq!(Config::parse(&text).expect("round trip"), config);
}

#[test]
fn fuzzy_names_map_to_their_pairs_in_file_order() {
    let config =
        Config::parse("schema = 1\n[input]\nfuzzy = [\"an-ang\", \"z-zh\"]\n").expect("valid");
    assert_eq!(config.fuzzy, vec![FuzzyPair::AnAng, FuzzyPair::ZZh]);
}

#[test]
fn an_unknown_fuzzy_name_is_a_schema_error() {
    assert_eq!(
        code_of_config("schema = 1\n[input]\nfuzzy = [\"q-x\"]\n"),
        "E-14"
    );
}

#[test]
fn page_size_outside_three_to_nine_is_a_schema_error() {
    assert_eq!(
        code_of_config("schema = 1\n[candidates]\npage_size = 2\n"),
        "E-14"
    );
    assert_eq!(
        code_of_config("schema = 1\n[candidates]\npage_size = 10\n"),
        "E-14"
    );
    let ok = Config::parse("schema = 1\n[candidates]\npage_size = 9\n").expect("9 is valid");
    assert_eq!(ok.page_size, 9);
}

#[test]
fn font_size_is_zero_or_between_nine_and_twenty_four() {
    assert_eq!(
        Config::parse("schema = 1\n[appearance]\nfont_size_pt = 0\n")
            .expect("0")
            .font_size_pt,
        0
    );
    assert_eq!(
        Config::parse("schema = 1\n[appearance]\nfont_size_pt = 9\n")
            .expect("9")
            .font_size_pt,
        9
    );
    assert_eq!(
        Config::parse("schema = 1\n[appearance]\nfont_size_pt = 24\n")
            .expect("24")
            .font_size_pt,
        24
    );
    assert_eq!(
        code_of_config("schema = 1\n[appearance]\nfont_size_pt = 8\n"),
        "E-14"
    );
    assert_eq!(
        code_of_config("schema = 1\n[appearance]\nfont_size_pt = 25\n"),
        "E-14"
    );
}

#[test]
fn an_unknown_key_or_section_is_a_schema_error() {
    assert_eq!(code_of_config("schema = 1\nmystery = true\n"), "E-14");
    assert_eq!(
        code_of_config("schema = 1\n[input]\nmystery = true\n"),
        "E-14"
    );
    assert_eq!(
        code_of_config("schema = 1\n[appearance]\ntheme = \"neon\"\n"),
        "E-14"
    );
}

#[test]
fn a_wrong_schema_version_is_a_schema_error() {
    assert_eq!(code_of_config("schema = 2\n"), "E-14");
    assert_eq!(code_of_config("schema = \"1\"\n"), "E-14");
}

#[test]
fn a_toml_syntax_error_is_a_config_parse_error() {
    assert_eq!(code_of_config("schema = 1\n[input\n"), "E-13");
}

#[test]
fn a_config_larger_than_64_kib_is_a_schema_error() {
    let padding = "#".repeat(64 * 1024 + 1);
    assert_eq!(code_of_config(&padding), "E-14");
}

#[test]
fn a_missing_config_file_loads_the_default() {
    let dir = std::env::temp_dir().join(format!("rpy-core-missing-{}", std::process::id()));
    let config = load_config(&dir.join("config.toml")).expect("missing is the default");
    assert_eq!(config, Config::default());
}

#[test]
fn a_config_file_that_is_not_utf8_is_a_config_parse_error() {
    let dir = std::env::temp_dir().join(format!("rpy-core-utf8-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("scratch");
    let path = dir.join("config.toml");
    std::fs::write(&path, [0xFFu8, 0xFE, 0x00]).expect("write");
    let err = load_config(&path).expect_err("not utf-8");
    assert_eq!(err.code(), "E-13");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_engine_config_carries_the_input_and_candidate_settings() {
    let config = Config::parse(
        "schema = 1\n[input]\nfuzzy = [\"s-sh\"]\nabbreviation = false\n[candidates]\npage_size = 4\n",
    )
    .expect("valid");
    let engine = config.engine_config();
    assert_eq!(engine.fuzzy, vec![FuzzyPair::SSh]);
    assert!(!engine.abbreviation);
    assert_eq!(engine.page_size, 4);
}

// ----------------------------------------------------------------------------- state (C-40, E-15)

#[test]
fn both_scripts_round_trip_through_state_toml() {
    for script in [Script::Simplified, Script::Traditional] {
        let state = UserState { script };
        let text = state_to_toml(&state);
        assert_eq!(parse_state(&text).expect("round trip"), state);
    }
}

#[test]
fn state_toml_with_an_unknown_script_is_rejected_with_e15() {
    let err = parse_state("schema = 1\nscript = \"pinyin\"\n").expect_err("bad script");
    assert_eq!(err.code(), "E-15");
}

#[test]
fn state_toml_without_a_script_key_is_rejected_with_e15() {
    let err = parse_state("schema = 1\n").expect_err("no script");
    assert_eq!(err.code(), "E-15");
}

#[test]
fn state_toml_with_an_unknown_key_or_a_bad_schema_is_rejected_with_e15() {
    assert_eq!(
        parse_state("schema = 1\nscript = \"simplified\"\nextra = 1\n")
            .expect_err("unknown key")
            .code(),
        "E-15"
    );
    assert_eq!(
        parse_state("schema = 9\nscript = \"simplified\"\n")
            .expect_err("bad schema")
            .code(),
        "E-15"
    );
    assert_eq!(
        parse_state("script = [").expect_err("syntax").code(),
        "E-15"
    );
}

// ----------------------------------------------------------------------------- host policy (C-44)

fn traits(integrity: Integrity) -> HostTraits {
    HostTraits {
        app_container: false,
        integrity,
        secure_mode: false,
        read_only: false,
        scopes: Vec::new(),
    }
}

#[test]
fn a_password_or_pin_field_turns_everything_off() {
    for scope in [ScopeKind::Password, ScopeKind::Pin] {
        let mut t = traits(Integrity::High);
        t.scopes = vec![scope];
        let p = host_policy(&t, true);
        assert!(!p.composition, "{scope:?} must not compose");
        assert!(!p.learning);
        assert!(!p.user_layer);
        assert_eq!(p.broker, BrokerAccess::None);
    }
}

#[test]
fn a_read_only_context_turns_everything_off() {
    let mut t = traits(Integrity::Medium);
    t.read_only = true;
    assert!(!host_policy(&t, true).composition);
}

#[test]
fn secure_mode_and_system_integrity_compose_without_learning_or_the_broker() {
    let mut secure = traits(Integrity::Medium);
    secure.secure_mode = true;
    let p = host_policy(&secure, true);
    assert!(p.composition);
    assert!(!p.learning);
    assert!(!p.user_layer);
    assert_eq!(p.broker, BrokerAccess::None);

    let system = host_policy(&traits(Integrity::System), true);
    assert!(system.composition);
    assert_eq!(system.broker, BrokerAccess::None);
}

#[test]
fn app_containers_and_low_or_untrusted_integrity_compose_only() {
    let mut container = traits(Integrity::Medium);
    container.app_container = true;
    for t in [
        container,
        traits(Integrity::Low),
        traits(Integrity::Untrusted),
    ] {
        let p = host_policy(&t, true);
        assert!(p.composition);
        assert!(!p.learning);
        assert!(!p.user_layer);
        assert_eq!(p.broker, BrokerAccess::None);
    }
}

#[test]
fn a_private_scope_connects_to_the_broker_without_learning() {
    let mut t = traits(Integrity::Medium);
    t.scopes = vec![ScopeKind::Private];
    let p = host_policy(&t, true);
    assert!(p.composition);
    assert!(!p.learning, "private scopes never learn");
    assert!(p.user_layer);
    assert_eq!(p.broker, BrokerAccess::Connect);
}

#[test]
fn high_integrity_connects_and_learns_only_when_the_config_allows() {
    let on = host_policy(&traits(Integrity::High), true);
    assert!(on.composition && on.learning && on.user_layer);
    assert_eq!(on.broker, BrokerAccess::Connect);
    let off = host_policy(&traits(Integrity::High), false);
    assert!(!off.learning);
}

#[test]
fn medium_integrity_may_launch_the_broker() {
    let p = host_policy(&traits(Integrity::Medium), true);
    assert!(p.learning && p.user_layer);
    assert_eq!(p.broker, BrokerAccess::ConnectOrLaunch);
}

#[test]
fn the_first_matching_row_wins() {
    let mut password_secure = traits(Integrity::Medium);
    password_secure.scopes = vec![ScopeKind::Password];
    password_secure.secure_mode = true;
    assert!(!host_policy(&password_secure, true).composition);

    let mut private_high = traits(Integrity::High);
    private_high.scopes = vec![ScopeKind::Private];
    let p = host_policy(&private_high, true);
    assert!(!p.learning);
    assert_eq!(p.broker, BrokerAccess::Connect);
}

// ----------------------------------------------------------------------------- placement (C-43)

const WORK: RectPx = RectPx {
    left: 0,
    top: 0,
    right: 1920,
    bottom: 1080,
};

fn caret(left: i32, top: i32, bottom: i32) -> RectPx {
    RectPx {
        left,
        top,
        right: left + 2,
        bottom,
    }
}

#[test]
fn the_window_goes_below_the_caret_when_it_fits() {
    let size = SizePx { w: 200, h: 50 };
    assert_eq!(
        place_candidate_window(caret(100, 100, 120), size, WORK, 4),
        (100, 124)
    );
}

#[test]
fn the_window_is_clamped_to_the_right_and_left_edges() {
    let size = SizePx { w: 200, h: 50 };
    assert_eq!(
        place_candidate_window(caret(1900, 100, 120), size, WORK, 4).0,
        1720
    );
    assert_eq!(
        place_candidate_window(caret(-50, 100, 120), size, WORK, 4).0,
        0
    );
}

#[test]
fn the_window_flips_above_the_caret_when_there_is_no_room_below() {
    let size = SizePx { w: 200, h: 100 };
    assert_eq!(
        place_candidate_window(caret(100, 1000, 1020), size, WORK, 4),
        (100, 896)
    );
}

#[test]
fn the_window_falls_back_to_the_top_when_neither_side_fits() {
    let work = RectPx {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 80,
    };
    let size = SizePx { w: 200, h: 100 };
    assert_eq!(
        place_candidate_window(caret(100, 10, 20), size, work, 4).1,
        0
    );
}

#[test]
fn a_window_wider_than_the_work_area_starts_at_its_left_edge() {
    let size = SizePx { w: 2000, h: 50 };
    assert_eq!(
        place_candidate_window(caret(500, 100, 120), size, WORK, 4).0,
        0
    );
}

#[test]
fn a_caret_above_the_work_area_still_places_the_window_inside_it() {
    let size = SizePx { w: 200, h: 50 };
    let (_, y) = place_candidate_window(caret(100, -500, -480), size, WORK, 4);
    assert_eq!(y, 0);
}

#[test]
fn a_window_on_a_monitor_left_of_the_primary_stays_inside_it() {
    let left_monitor = RectPx {
        left: -1920,
        top: 0,
        right: 0,
        bottom: 1080,
    };
    let size = SizePx { w: 200, h: 50 };
    let (x, _) = place_candidate_window(caret(-100, 100, 120), size, left_monitor, 4);
    assert_eq!(x, -200);
}

// ----------------------------------------------------------------------------- framing (C-46, E-16 to E-20)

#[test]
fn a_frame_starts_with_the_little_endian_body_length() {
    let frame = encode_frame(&Request::Clear).expect("encode");
    let body_len = frame.len() - 4;
    assert_eq!(&frame[..4], &(body_len as u32).to_le_bytes());
}

#[test]
fn requests_and_responses_round_trip_through_a_frame() {
    let request = Request::Learn {
        record: rpy_core::ipc::LearnRecordWire {
            text: "你好".to_string(),
            syllables: vec!["ni".to_string(), "hao".to_string()],
        },
    };
    let frame = encode_frame(&request).expect("encode");
    assert_eq!(decode_frame::<Request>(&frame).expect("decode"), request);

    let response = Response::Imported {
        added: 1,
        merged: 2,
        skipped: 1,
        first_errors: vec![(3, "E-10".to_string())],
    };
    let frame = encode_frame(&response).expect("encode");
    assert_eq!(decode_frame::<Response>(&frame).expect("decode"), response);
}

#[test]
fn a_header_shorter_than_four_bytes_is_a_frame_error() {
    let err = decode_frame::<Request>(&[0x01, 0x00, 0x00]).expect_err("short header");
    assert_eq!(err.code(), "E-19");
}

#[test]
fn a_body_that_does_not_match_its_length_is_a_frame_error() {
    let mut frame = encode_frame(&Request::Clear).expect("encode");
    frame.push(b' ');
    assert_eq!(
        decode_frame::<Request>(&frame)
            .expect_err("trailing byte")
            .code(),
        "E-19"
    );
    let short = &frame[..frame.len() - 3];
    assert_eq!(
        decode_frame::<Request>(short)
            .expect_err("truncated")
            .code(),
        "E-19"
    );
}

#[test]
fn a_length_over_one_mebibyte_is_a_frame_error_before_the_body_is_read() {
    let mut buf = ((MAX_BODY_BYTES + 1) as u32).to_le_bytes().to_vec();
    buf.push(b'{');
    assert_eq!(
        decode_frame::<Request>(&buf).expect_err("oversized").code(),
        "E-19"
    );
}

#[test]
fn an_oversized_message_cannot_be_encoded() {
    let huge = Request::Import {
        path: "x".repeat(MAX_BODY_BYTES + 1),
    };
    assert_eq!(encode_frame(&huge).expect_err("too large").code(), "E-19");
}

#[test]
fn invalid_json_and_unknown_message_types_are_frame_errors() {
    let not_json = {
        let body = b"not json";
        let mut f = (body.len() as u32).to_le_bytes().to_vec();
        f.extend_from_slice(body);
        f
    };
    assert_eq!(
        decode_frame::<Request>(&not_json).expect_err("json").code(),
        "E-19"
    );

    let unknown = {
        let body = br#"{"type":"Nope"}"#;
        let mut f = (body.len() as u32).to_le_bytes().to_vec();
        f.extend_from_slice(body);
        f
    };
    assert_eq!(
        decode_frame::<Request>(&unknown)
            .expect_err("unknown tag")
            .code(),
        "E-19"
    );
}

#[test]
fn the_ipc_error_codes_follow_the_closed_taxonomy() {
    let cases = [
        (IpcErrorKind::BrokerUnavailable, "E-16"),
        (IpcErrorKind::ProtocolMismatch, "E-17"),
        (IpcErrorKind::FrameInvalid, "E-19"),
        (IpcErrorKind::ServerIdentityInvalid, "E-20"),
    ];
    for (kind, code) in cases {
        let err = IpcError::new(kind, "detail");
        assert_eq!(err.kind(), kind);
        assert_eq!(err.code(), code);
        assert_eq!(err.to_string(), format!("{code}: detail"));
    }
}
