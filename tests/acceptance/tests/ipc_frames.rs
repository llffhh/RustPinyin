//! Acceptance tests: IPC framing.
//! Covers C-46, E-19, INV-09 (decode_frame). Portable.

use proptest::prelude::*;
use rpy_acceptance::*;
use rpy_core::ipc::{ClientKind, LearnRecordWire, PROTOCOL_VERSION, Request, Response, decode_frame, encode_frame};

fn all_requests() -> Vec<(Request, &'static str)> {
    let rec = LearnRecordWire {
        text: "你好".into(),
        syllables: vec!["ni".into(), "hao".into()],
    };
    vec![
        (
            Request::Hello {
                protocol: PROTOCOL_VERSION,
                kind: ClientKind::Tip,
            },
            "Hello",
        ),
        (
            Request::Hello {
                protocol: 7,
                kind: ClientKind::Ctl,
            },
            "Hello",
        ),
        (Request::Learn { record: rec.clone() }, "Learn"),
        (Request::Forget { record: rec }, "Forget"),
        (
            Request::SetScript {
                script: "traditional".into(),
            },
            "SetScript",
        ),
        (Request::GetUserLayer, "GetUserLayer"),
        (
            Request::Export {
                path: r"C:\Users\x\dict.txt".into(),
            },
            "Export",
        ),
        (
            Request::Import {
                path: r"C:\Users\x\dict.txt".into(),
            },
            "Import",
        ),
        (Request::Clear, "Clear"),
        (Request::RestoreLatestBackup, "RestoreLatestBackup"),
        (Request::Status, "Status"),
        (Request::Shutdown, "Shutdown"),
        (
            Request::Diag {
                code: "E-05".into(),
                count: 3,
            },
            "Diag",
        ),
    ]
}

fn all_responses() -> Vec<(Response, &'static str)> {
    vec![
        (
            Response::Welcome {
                protocol: 1,
                generation: 9,
            },
            "Welcome",
        ),
        (
            Response::UserLayer {
                generation: 2,
                mapping: r"Local\rpy-layer-2".into(),
                size: 4096,
            },
            "UserLayer",
        ),
        (Response::UserLayerChanged { generation: 3 }, "UserLayerChanged"),
        (Response::Exported { entries: 5 }, "Exported"),
        (
            Response::Imported {
                added: 1,
                merged: 2,
                skipped: 3,
                first_errors: vec![(4, "E-10".into())],
            },
            "Imported",
        ),
        (Response::Cleared, "Cleared"),
        (
            Response::Restored {
                backup_time: 1_700_000_000,
            },
            "Restored",
        ),
        (
            Response::Status {
                entries: 10,
                generation: 4,
                learning: true,
                script: "simplified".into(),
                last_error: Some("E-06".into()),
                last_backup: Some(1),
                recovered: Some("FromBackup".into()),
                config_error: None,
            },
            "Status",
        ),
        (Response::Ok, "Ok"),
        (Response::Error { code: "E-18".into() }, "Error"),
    ]
}

fn frame_of(body: &[u8]) -> Vec<u8> {
    let mut f = (body.len() as u32).to_le_bytes().to_vec();
    f.extend_from_slice(body);
    f
}

#[test]
fn c46_frame_layout_and_type_tag() {
    for (r, tag) in all_requests() {
        let f = must(encode_frame(&r), "encode_frame");
        let len = u32::from_le_bytes([f[0], f[1], f[2], f[3]]) as usize;
        assert_eq!(len, f.len() - 4, "C-46: 4-byte little-endian length prefix");
        let v: serde_json::Value = serde_json::from_slice(&f[4..]).expect("C-46: UTF-8 JSON body");
        assert_eq!(v.get("type").and_then(|t| t.as_str()), Some(tag), "C-46: \"type\" tag");
    }
    for (r, tag) in all_responses() {
        let f = must(encode_frame(&r), "encode_frame");
        let v: serde_json::Value = serde_json::from_slice(&f[4..]).expect("C-46: UTF-8 JSON body");
        assert_eq!(v.get("type").and_then(|t| t.as_str()), Some(tag), "C-46: \"type\" tag");
    }
}

#[test]
fn c46_round_trip() {
    for (r, _) in all_requests() {
        let back: Request = must(decode_frame(&must(encode_frame(&r), "encode")), "decode");
        assert_eq!(back, r, "C-46: requests round-trip");
    }
    for (r, _) in all_responses() {
        let back: Response = must(decode_frame(&must(encode_frame(&r), "encode")), "decode");
        assert_eq!(back, r, "C-46: responses round-trip");
    }
}

#[test]
fn c46_protocol_version() {
    assert_eq!(PROTOCOL_VERSION, 1, "A.5: PROTOCOL_VERSION = 1");
}

#[test]
fn e19_oversized_frames() {
    let big = "a".repeat(1024 * 1024 + 16);
    let body = format!("{{\"type\":\"Diag\",\"code\":\"{big}\",\"count\":1}}");
    expect_err(
        decode_frame::<Request>(&frame_of(body.as_bytes())),
        "E-19",
        "E-19: body over 1 MiB",
    );
    let mut f = ((1024 * 1024 + 1) as u32).to_le_bytes().to_vec();
    f.extend_from_slice(b"{\"type\":\"Status\"}");
    expect_err(decode_frame::<Request>(&f), "E-19", "E-19: declared length over 1 MiB");
    let r = Request::Diag { code: big, count: 1 };
    assert!(encode_frame(&r).is_err(), "C-46: a frame body is at most 1 MiB");
}

#[test]
fn e19_truncated_frames() {
    let f = must(encode_frame(&Request::Status), "encode");
    for cut in 0..f.len() {
        expect_err(
            decode_frame::<Request>(&f[..cut]),
            "E-19",
            &format!("E-19: truncated at {cut}"),
        );
    }
}

#[test]
fn e19_invalid_and_unknown_frames() {
    for body in [
        &b"not json"[..],
        b"{\"type\":\"Status\"",
        b"{\"type\":\"Bogus\"}",
        b"{\"type\":\"Learn\"}",
        b"{\"type\":\"Hello\",\"protocol\":\"one\",\"kind\":\"Tip\"}",
        b"{\"type\":\"Hello\",\"protocol\":1,\"kind\":\"Admin\"}",
        b"{}",
        b"[]",
        b"\xff\xfe\xfd",
        b"",
    ] {
        expect_err(
            decode_frame::<Request>(&frame_of(body)),
            "E-19",
            &format!("E-19: {:?}", String::from_utf8_lossy(body)),
        );
    }
    let mut f = frame_of(b"{\"type\":\"Status\"}");
    f[0] += 3;
    expect_err(
        decode_frame::<Request>(&f),
        "E-19",
        "E-19: length prefix longer than the buffer",
    );
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, .. ProptestConfig::default() })]

    /// INV-09: decode_frame never panics.
    #[test]
    fn inv09_decode_frame_total(bytes in prop::collection::vec(any::<u8>(), 0..512)) {
        let _ = decode_frame::<Request>(&bytes);
        let _ = decode_frame::<Response>(&bytes);
        let _ = decode_frame::<Request>(&frame_of(&bytes));
    }

    /// INV-09: decode_frame never panics on JSON-shaped bodies.
    #[test]
    fn inv09_decode_frame_total_json(body in "\\{(\"[a-z_]{1,10}\":(\"[A-Za-z0-9-]{0,10}\"|[0-9]{1,20}|-[0-9]{1,5}|true|null|\\[\\]),?){0,6}\\}") {
        let _ = decode_frame::<Request>(&frame_of(body.as_bytes()));
        let _ = decode_frame::<Response>(&frame_of(body.as_bytes()));
    }
}
