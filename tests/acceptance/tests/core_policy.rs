//! Acceptance tests: candidate window placement, host policy, FFI guard, Shift-tap detector.
//! Covers C-43, C-44, C-45, C-89, E-24, INV-09 (ShiftTapDetector::feed). Portable.

use proptest::prelude::*;
use rpy_core::{
    BrokerAccess, HostPolicy, HostTraits, Integrity, RawKeyEvent, RectPx, ScopeKind, ShiftTapDetector, SizePx,
    ffi_guard, host_policy, place_candidate_window,
};

// ----------------------------------------------------------------------------- C-43

fn r(left: i32, top: i32, right: i32, bottom: i32) -> RectPx {
    RectPx {
        left,
        top,
        right,
        bottom,
    }
}

const WORK: RectPx = RectPx {
    left: 0,
    top: 0,
    right: 1920,
    bottom: 1040,
};

#[test]
fn c43_below_caret() {
    assert_eq!(
        place_candidate_window(r(100, 100, 102, 120), SizePx { w: 300, h: 40 }, WORK, 2),
        (100, 122),
        "C-43: x = caret.left, y = caret.bottom + gap"
    );
}

#[test]
fn c43_x_is_clamped() {
    let s = SizePx { w: 300, h: 40 };
    assert_eq!(
        place_candidate_window(r(1800, 100, 1802, 120), s, WORK, 2).0,
        1620,
        "C-43: clamped to work.right - w"
    );
    assert_eq!(
        place_candidate_window(r(-50, 100, -48, 120), s, WORK, 2).0,
        0,
        "C-43: clamped to work.left"
    );
    assert_eq!(
        place_candidate_window(r(500, 100, 502, 120), SizePx { w: 2000, h: 40 }, WORK, 2).0,
        0,
        "C-43: wider than the work area gives work.left"
    );
}

#[test]
fn c43_flips_above_when_below_overflows() {
    let s = SizePx { w: 300, h: 40 };
    assert_eq!(
        place_candidate_window(r(100, 1000, 102, 1020), s, WORK, 2),
        (100, 958),
        "C-43: caret.top - gap - h"
    );
    // Exactly fitting below is not an overflow.
    assert_eq!(place_candidate_window(r(100, 978, 102, 998), s, WORK, 2), (100, 1000));
}

#[test]
fn c43_top_when_above_also_overflows() {
    let work = r(0, 0, 1920, 50);
    assert_eq!(
        place_candidate_window(r(10, 5, 12, 25), SizePx { w: 300, h: 40 }, work, 2),
        (10, 0),
        "C-43: work.top when above is out too"
    );
}

#[test]
fn c43_negative_monitor_coordinates() {
    let work = r(-1920, -200, 0, 880);
    assert_eq!(
        place_candidate_window(r(-1000, 100, -998, 120), SizePx { w: 300, h: 40 }, work, 3),
        (-1000, 123)
    );
    assert_eq!(
        place_candidate_window(r(-100, 100, -98, 120), SizePx { w: 300, h: 40 }, work, 3).0,
        -300
    );
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, .. ProptestConfig::default() })]

    /// C-43: the result always lies within the work area when the window fits.
    #[test]
    fn c43_inside_work_area(cl in -3000i32..3000, ct in -3000i32..3000, cw in 0i32..20, ch in 0i32..60, w in 1i32..1900, h in 1i32..1000, gap in 0i32..10) {
        let caret = r(cl, ct, cl + cw, ct + ch);
        let (x, y) = place_candidate_window(caret, SizePx { w, h }, WORK, gap);
        prop_assert!(x >= WORK.left && x + w <= WORK.right, "C-43: x inside");
        prop_assert!(y >= WORK.top, "C-43: y not above work.top");
    }
}

// ----------------------------------------------------------------------------- C-44

fn traits(
    app_container: bool,
    integrity: Integrity,
    secure_mode: bool,
    read_only: bool,
    scopes: &[ScopeKind],
) -> HostTraits {
    HostTraits {
        app_container,
        integrity,
        secure_mode,
        read_only,
        scopes: scopes.to_vec(),
    }
}

fn pol(composition: bool, learning: bool, user_layer: bool, broker: BrokerAccess) -> HostPolicy {
    HostPolicy {
        composition,
        learning,
        user_layer,
        broker,
    }
}

#[test]
fn c44_password_pin_read_only() {
    let off = pol(false, false, false, BrokerAccess::None);
    for t in [
        traits(false, Integrity::Medium, false, false, &[ScopeKind::Password]),
        traits(
            false,
            Integrity::Medium,
            false,
            false,
            &[ScopeKind::Other, ScopeKind::Pin],
        ),
        traits(false, Integrity::Medium, false, true, &[]),
        traits(
            true,
            Integrity::Low,
            true,
            false,
            &[ScopeKind::Private, ScopeKind::Password],
        ),
        traits(false, Integrity::High, false, true, &[ScopeKind::Private]),
    ] {
        assert_eq!(host_policy(&t, true), off, "C-44 row 1 (first match wins): {t:?}");
    }
}

#[test]
fn c44_secure_mode_and_system() {
    let p = pol(true, false, false, BrokerAccess::None);
    assert_eq!(
        host_policy(&traits(false, Integrity::Medium, true, false, &[]), true),
        p,
        "C-44 row 2: secure_mode"
    );
    assert_eq!(
        host_policy(&traits(false, Integrity::System, false, false, &[]), true),
        p,
        "C-44 row 2: System"
    );
    assert_eq!(
        host_policy(
            &traits(true, Integrity::System, true, false, &[ScopeKind::Private]),
            true
        ),
        p,
        "C-44 row 2 before rows 3-4"
    );
}

#[test]
fn c44_sandboxed() {
    let p = pol(true, false, false, BrokerAccess::None);
    assert_eq!(
        host_policy(&traits(true, Integrity::Low, false, false, &[]), true),
        p,
        "C-44 row 3: AppContainer"
    );
    assert_eq!(
        host_policy(&traits(true, Integrity::Medium, false, false, &[]), true),
        p,
        "C-44 row 3: AppContainer at Medium"
    );
    assert_eq!(
        host_policy(&traits(false, Integrity::Low, false, false, &[]), true),
        p,
        "C-44 row 3: Low"
    );
    assert_eq!(
        host_policy(&traits(false, Integrity::Untrusted, false, false, &[]), true),
        p,
        "C-44 row 3: Untrusted"
    );
    assert_eq!(
        host_policy(
            &traits(false, Integrity::Low, false, false, &[ScopeKind::Private]),
            true
        ),
        p,
        "C-44 row 3 before row 4"
    );
}

#[test]
fn c44_private_scope() {
    let p = pol(true, false, true, BrokerAccess::Connect);
    assert_eq!(
        host_policy(
            &traits(false, Integrity::Medium, false, false, &[ScopeKind::Private]),
            true
        ),
        p,
        "C-44 row 4"
    );
    assert_eq!(
        host_policy(
            &traits(
                false,
                Integrity::High,
                false,
                false,
                &[ScopeKind::Other, ScopeKind::Private]
            ),
            true
        ),
        p
    );
}

#[test]
fn c44_high_and_medium() {
    for learning in [true, false] {
        assert_eq!(
            host_policy(&traits(false, Integrity::High, false, false, &[]), learning),
            pol(true, learning, true, BrokerAccess::Connect),
            "C-44 row 5: High"
        );
        assert_eq!(
            host_policy(
                &traits(false, Integrity::Medium, false, false, &[ScopeKind::Other]),
                learning
            ),
            pol(true, learning, true, BrokerAccess::ConnectOrLaunch),
            "C-44 row 6: Medium"
        );
    }
}

// ----------------------------------------------------------------------------- C-45 / E-24

#[test]
fn c45_ffi_guard_returns_value() {
    assert_eq!(ffi_guard(|| 0), 0);
    assert_eq!(ffi_guard(|| 7), 7, "C-45: returns f()");
    assert_eq!(ffi_guard(|| -1), -1);
}

#[test]
fn e24_ffi_guard_catches_panics() {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let r = ffi_guard(|| panic!("boom"));
    let r2 = ffi_guard(|| {
        let a = [1i32, 2];
        a[std::hint::black_box(3usize)]
    });
    std::panic::set_hook(hook);
    assert_eq!(r, 0x80004005u32 as i32, "C-45/E-24: a panic gives E_FAIL");
    assert_eq!(r2, 0x80004005u32 as i32, "C-45/E-24: a panic gives E_FAIL");
}

// ----------------------------------------------------------------------------- C-89

const LSHIFT: u16 = 0xA0;
const RSHIFT: u16 = 0xA1;
const SHIFT: u16 = 0x10;

#[derive(Clone, Copy, Default)]
struct M {
    ctrl: bool,
    alt: bool,
    win: bool,
    mouse: bool,
}

fn k(vk: u16, down: bool, t: u32) -> RawKeyEvent {
    km(vk, down, t, M::default())
}

fn km(vk: u16, down: bool, t: u32, m: M) -> RawKeyEvent {
    RawKeyEvent {
        vk,
        down,
        repeat: false,
        time_ms: t,
        ctrl: m.ctrl,
        alt: m.alt,
        win: m.win,
        mouse_button_down: m.mouse,
    }
}

fn feed_all(evs: &[RawKeyEvent]) -> Vec<bool> {
    let mut d = ShiftTapDetector::new();
    evs.iter().map(|e| d.feed(e)).collect()
}

#[test]
fn c89_simple_tap_each_shift_vk() {
    for vk in [SHIFT, LSHIFT, RSHIFT] {
        assert_eq!(
            feed_all(&[k(vk, true, 1000), k(vk, false, 1100)]),
            [false, true],
            "C-89: tap of VK {vk:#x}"
        );
    }
}

#[test]
fn c89_time_limit() {
    assert_eq!(
        feed_all(&[k(LSHIFT, true, 1000), k(LSHIFT, false, 1500)]),
        [false, true],
        "C-89: 500 ms is a tap"
    );
    assert_eq!(
        feed_all(&[k(LSHIFT, true, 1000), k(LSHIFT, false, 1501)]),
        [false, false],
        "C-89: 501 ms is not"
    );
}

#[test]
fn c89_other_key_cancels() {
    assert_eq!(
        feed_all(&[
            k(LSHIFT, true, 0),
            k(0x41, true, 10),
            k(0x41, false, 20),
            k(LSHIFT, false, 30)
        ]),
        [false; 4],
        "C-89: Shift+A is not a tap"
    );
    assert_eq!(
        feed_all(&[k(LSHIFT, true, 0), k(0x41, false, 10), k(LSHIFT, false, 30)]),
        [false; 3],
        "C-89: any key up in between cancels"
    );
    assert_eq!(
        feed_all(&[
            k(LSHIFT, true, 0),
            k(RSHIFT, true, 10),
            k(RSHIFT, false, 20),
            k(LSHIFT, false, 30)
        ]),
        [false; 4],
        "C-89: the other Shift cancels"
    );
    assert_eq!(
        feed_all(&[k(LSHIFT, true, 0), k(0x11, true, 10), k(LSHIFT, false, 30)]),
        [false; 3],
        "C-89: Ctrl key down in between cancels"
    );
}

#[test]
fn c89_repeats_ignored() {
    let mut rep = k(LSHIFT, true, 100);
    rep.repeat = true;
    let mut rep2 = rep;
    rep2.time_ms = 200;
    assert_eq!(
        feed_all(&[k(LSHIFT, true, 0), rep, rep2, k(LSHIFT, false, 300)]),
        [false, false, false, true],
        "C-89: repeat events for that Shift are ignored"
    );
}

#[test]
fn c89_modifiers_and_mouse_at_down() {
    for m in [
        M {
            ctrl: true,
            ..M::default()
        },
        M {
            alt: true,
            ..M::default()
        },
        M {
            win: true,
            ..M::default()
        },
        M {
            mouse: true,
            ..M::default()
        },
    ] {
        assert_eq!(
            feed_all(&[km(LSHIFT, true, 0, m), k(LSHIFT, false, 50)]),
            [false, false],
            "C-89 rule 1: modifier or mouse at down"
        );
    }
}

#[test]
fn c89_modifiers_and_mouse_at_up() {
    for m in [
        M {
            ctrl: true,
            ..M::default()
        },
        M {
            alt: true,
            ..M::default()
        },
        M {
            win: true,
            ..M::default()
        },
        M {
            mouse: true,
            ..M::default()
        },
    ] {
        assert_eq!(
            feed_all(&[k(LSHIFT, true, 0), km(LSHIFT, false, 50, m)]),
            [false, false],
            "C-89 rule 4: modifier or mouse at up"
        );
    }
}

#[test]
fn c89_up_without_down_and_mismatched_up() {
    assert_eq!(feed_all(&[k(LSHIFT, false, 10)]), [false], "C-89: up without down");
    assert_eq!(
        feed_all(&[k(LSHIFT, true, 0), k(RSHIFT, false, 10)]),
        [false, false],
        "C-89: a different Shift went up"
    );
}

#[test]
fn c89_consecutive_taps() {
    let evs = [
        k(LSHIFT, true, 0),
        k(LSHIFT, false, 50),
        k(LSHIFT, true, 100),
        k(LSHIFT, false, 150),
        k(0x41, true, 200),
        k(0x41, false, 210),
        k(RSHIFT, true, 300),
        k(RSHIFT, false, 350),
    ];
    assert_eq!(
        feed_all(&evs),
        [false, true, false, true, false, false, false, true],
        "C-89: state resets after each tap"
    );
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, .. ProptestConfig::default() })]

    /// INV-09 / C-89: feed never panics, and returns true only on a Shift key-up.
    #[test]
    fn inv09_shift_tap_feed_total(evs in prop::collection::vec((prop::sample::select(vec![0x10u16, 0xA0, 0xA1, 0x11, 0x12, 0x41, 0x5B, 0, 0xFFFF]), any::<bool>(), any::<bool>(), any::<u32>(), any::<bool>(), any::<bool>(), any::<bool>(), any::<bool>()), 0..200)) {
        let mut d = ShiftTapDetector::new();
        for (vk, down, repeat, t, ctrl, alt, win, mouse) in evs {
            let e = RawKeyEvent { vk, down, repeat, time_ms: t, ctrl, alt, win, mouse_button_down: mouse };
            let tap = d.feed(&e);
            if tap {
                prop_assert!(!down && [0x10, 0xA0, 0xA1].contains(&vk), "C-89: true only on a Shift key-up");
                prop_assert!(!ctrl && !alt && !win && !mouse, "C-89 rule 4");
            }
        }
    }
}
