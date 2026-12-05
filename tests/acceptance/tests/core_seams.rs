//! Acceptance tests: the revision 3 pure-function seams in `rpy-core` (design.md B.7a option a).
//! Covers C-90 (`resolve_caret`, the E-27 fallback decision), C-91 (`OutboundQueue`) and
//! C-92 (`RetryGate`). Portable.
//! That the TIP actually uses these seams (with 256 and 30,000 ms) is checked by the Auditor (B.7a).

use std::collections::VecDeque;

use proptest::prelude::*;
use rpy_core::{CaretSource, OutboundQueue, RectPx, RetryGate, resolve_caret};

fn r(left: i32, top: i32, right: i32, bottom: i32) -> RectPx {
    RectPx {
        left,
        top,
        right,
        bottom,
    }
}

const MON: RectPx = RectPx {
    left: 0,
    top: 0,
    right: 1920,
    bottom: 1080,
};
const MON2: RectPx = RectPx {
    left: 1920,
    top: 0,
    right: 3840,
    bottom: 1080,
};
const OWNER: RectPx = RectPx {
    left: 100,
    top: 200,
    right: 900,
    bottom: 700,
};
const LAST: RectPx = RectPx {
    left: 50,
    top: 60,
    right: 52,
    bottom: 80,
};

fn owner_fallback(o: RectPx) -> RectPx {
    r(o.left, o.bottom, o.left, o.bottom + 1)
}

// ----------------------------------------------------------------------------- C-90

#[test]
fn c90_usable_host_rect_is_used() {
    let host = r(400, 300, 402, 320);
    assert_eq!(
        resolve_caret(Some(host), &[MON], Some(LAST), OWNER),
        (host, CaretSource::Host),
        "C-90: a usable host rect wins"
    );
}

#[test]
fn c90_zero_width_caret_is_usable() {
    let host = r(400, 300, 400, 320);
    assert_eq!(
        resolve_caret(Some(host), &[MON], Some(LAST), OWNER),
        (host, CaretSource::Host),
        "C-90: left == right is fine"
    );
}

#[test]
fn c90_host_rect_on_second_monitor_is_usable() {
    let host = r(2500, 300, 2502, 320);
    assert_eq!(
        resolve_caret(Some(host), &[MON, MON2], None, OWNER),
        (host, CaretSource::Host),
        "C-90: intersecting any monitor is enough"
    );
}

#[test]
fn c90_host_rect_touching_a_monitor_edge_is_usable() {
    // Touches MON's right edge (x == 1920) and bottom edge (y == 1080) without overlapping it.
    for host in [r(1920, 300, 1925, 320), r(400, 1080, 402, 1100), r(-5, -20, 0, 0)] {
        assert_eq!(
            resolve_caret(Some(host), &[MON], Some(LAST), OWNER),
            (host, CaretSource::Host),
            "C-90: a rect that touches a monitor is usable: {host:?}"
        );
    }
}

#[test]
fn c90_unusable_host_rect_falls_back_to_last_good() {
    let cases = [
        (r(402, 300, 400, 320), "left > right"),
        (r(400, 320, 402, 320), "top == bottom"),
        (r(400, 330, 402, 320), "top > bottom"),
        (r(5000, 300, 5002, 320), "off every monitor"),
        (r(400, -500, 402, -480), "above every monitor"),
    ];
    for (host, why) in cases {
        assert_eq!(
            resolve_caret(Some(host), &[MON], Some(LAST), OWNER),
            (LAST, CaretSource::LastGood),
            "C-90: unusable host rect ({why}) -> last good"
        );
    }
}

#[test]
fn c90_no_host_rect_falls_back_to_last_good() {
    assert_eq!(
        resolve_caret(None, &[MON], Some(LAST), OWNER),
        (LAST, CaretSource::LastGood),
        "C-90: no host rect -> last good"
    );
}

#[test]
fn c90_owner_fallback_when_nothing_else() {
    assert_eq!(
        resolve_caret(None, &[MON], None, OWNER),
        (r(100, 700, 100, 701), CaretSource::OwnerFallback),
        "C-90: owner client bottom-left, 1 px high"
    );
    assert_eq!(
        resolve_caret(Some(r(9000, 9000, 9001, 9010)), &[MON], None, OWNER),
        (r(100, 700, 100, 701), CaretSource::OwnerFallback),
        "C-90: unusable host rect and no last good -> owner fallback"
    );
}

#[test]
fn c90_empty_monitor_list_makes_no_host_rect_usable() {
    let host = r(400, 300, 402, 320);
    assert_eq!(
        resolve_caret(Some(host), &[], Some(LAST), OWNER),
        (LAST, CaretSource::LastGood),
        "C-90: with no monitors no host rect is usable"
    );
    assert_eq!(
        resolve_caret(Some(host), &[], None, OWNER),
        (owner_fallback(OWNER), CaretSource::OwnerFallback),
        "C-90: and without a last good rect the owner fallback is used"
    );
}

fn any_rect() -> impl Strategy<Value = RectPx> {
    (any::<i32>(), any::<i32>(), any::<i32>(), any::<i32>()).prop_map(|(a, b, c, d)| r(a, b, c, d))
}

fn small_rect() -> impl Strategy<Value = RectPx> {
    (-5000i32..5000, -5000i32..5000, -5000i32..5000, -5000i32..5000).prop_map(|(a, b, c, d)| r(a, b, c, d))
}

fn usable(h: RectPx, monitors: &[RectPx]) -> bool {
    h.left <= h.right
        && h.top < h.bottom
        && monitors
            .iter()
            .any(|m| h.left <= m.right && h.right >= m.left && h.top <= m.bottom && h.bottom >= m.top)
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, .. ProptestConfig::default() })]

    /// C-90: never panics, for any input including i32 extremes.
    #[test]
    fn c90_never_panics(
        host in proptest::option::of(any_rect()),
        monitors in proptest::collection::vec(any_rect(), 0..4),
        last in proptest::option::of(any_rect()),
        owner in any_rect(),
    ) {
        let _ = resolve_caret(host, &monitors, last, owner);
    }

    /// C-90: the decision follows the three rules in order.
    #[test]
    fn c90_decision_rule(
        host in proptest::option::of(small_rect()),
        monitors in proptest::collection::vec(small_rect(), 0..4),
        last in proptest::option::of(small_rect()),
        owner in small_rect(),
    ) {
        let got = resolve_caret(host, &monitors, last, owner);
        let want = match (host, last) {
            (Some(h), _) if usable(h, &monitors) => (h, CaretSource::Host),
            (_, Some(l)) => (l, CaretSource::LastGood),
            _ => (owner_fallback(owner), CaretSource::OwnerFallback),
        };
        prop_assert_eq!(got, want, "C-90");
    }
}

// ----------------------------------------------------------------------------- C-91

#[test]
fn c91_fifo_order() {
    let mut q = OutboundQueue::new(3);
    assert_eq!(q.len(), 0);
    for i in 1..=3 {
        assert_eq!(q.push(i), None, "C-91: push below capacity returns None");
    }
    assert_eq!(q.len(), 3);
    assert_eq!(
        (q.pop(), q.pop(), q.pop(), q.pop()),
        (Some(1), Some(2), Some(3), None),
        "C-91: FIFO"
    );
    assert_eq!(q.len(), 0);
}

#[test]
fn c91_full_queue_drops_the_oldest() {
    let mut q = OutboundQueue::new(2);
    assert_eq!(q.push("a"), None);
    assert_eq!(q.push("b"), None);
    assert_eq!(q.push("c"), Some("a"), "C-91: a full queue returns the oldest item");
    assert_eq!(q.len(), 2, "C-91: len never exceeds capacity");
    assert_eq!(q.push("d"), Some("b"));
    assert_eq!(
        (q.pop(), q.pop(), q.pop()),
        (Some("c"), Some("d"), None),
        "C-91: the new item is appended"
    );
}

#[test]
fn c91_capacity_zero_is_treated_as_one() {
    let mut q = OutboundQueue::new(0);
    assert_eq!(q.push(1), None, "C-91: capacity 0 holds one item");
    assert_eq!(q.len(), 1);
    assert_eq!(q.push(2), Some(1), "C-91: capacity 0 behaves like 1");
    assert_eq!(q.len(), 1);
    assert_eq!(q.pop(), Some(2));
    assert_eq!(q.pop(), None);
}

#[test]
fn c91_tip_capacity_256() {
    let mut q = OutboundQueue::new(256);
    for i in 0..256u32 {
        assert_eq!(q.push(i), None);
    }
    assert_eq!(q.push(256), Some(0), "C-91/C-65: the 257th item evicts the first");
    assert_eq!(q.len(), 256);
    assert_eq!(q.pop(), Some(1));
}

#[derive(Debug, Clone)]
enum QOp {
    Push(u16),
    Pop,
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, .. ProptestConfig::default() })]

    /// C-91: behaves like a bounded FIFO model that drops the oldest item.
    #[test]
    fn c91_matches_model(
        cap in 0usize..8,
        ops in proptest::collection::vec(prop_oneof![any::<u16>().prop_map(QOp::Push), Just(QOp::Pop)], 0..64),
    ) {
        let effective = cap.max(1);
        let mut q = OutboundQueue::new(cap);
        let mut model: VecDeque<u16> = VecDeque::new();
        for op in ops {
            match op {
                QOp::Push(v) => {
                    let want = if model.len() == effective { model.pop_front() } else { None };
                    model.push_back(v);
                    prop_assert_eq!(q.push(v), want, "C-91: push");
                }
                QOp::Pop => prop_assert_eq!(q.pop(), model.pop_front(), "C-91: pop"),
            }
            prop_assert_eq!(q.len(), model.len(), "C-91: len");
            prop_assert!(q.len() <= effective, "C-91: len never exceeds capacity");
        }
    }
}

// ----------------------------------------------------------------------------- C-92

#[test]
fn c92_first_try_is_allowed() {
    for start in [0u64, 1, 1_000, 1_700_000_000_000] {
        let mut g = RetryGate::new(30_000);
        assert!(
            g.should_try(start),
            "C-92: the first should_try returns true (at {start})"
        );
    }
}

#[test]
fn c92_interval_between_tries() {
    let mut g = RetryGate::new(30_000);
    assert!(g.should_try(1_000));
    assert!(!g.should_try(1_000), "C-92: not again at the same time");
    assert!(!g.should_try(1_001));
    assert!(!g.should_try(30_999), "C-92: not before t + interval");
    assert!(g.should_try(31_000), "C-92: true at exactly t + interval");
    assert!(!g.should_try(60_999), "C-92: the true at 31,000 became the new t");
    assert!(g.should_try(61_000));
}

#[test]
fn c92_false_answers_do_not_move_the_window() {
    let mut g = RetryGate::new(30_000);
    assert!(g.should_try(0));
    assert!(!g.should_try(10_000));
    assert!(!g.should_try(20_000));
    assert!(g.should_try(30_000), "C-92: only a true answer resets t");
}

#[test]
fn c92_clock_going_backwards() {
    let mut g = RetryGate::new(30_000);
    assert!(g.should_try(100_000));
    assert!(!g.should_try(50_000), "C-92: an earlier clock returns false");
    assert!(!g.should_try(79_999), "C-92: and sets t = now_ms");
    assert!(g.should_try(80_000), "C-92: the interval counts from the reset t");
}

#[test]
fn c92_tip_interval_30_seconds() {
    let mut g = RetryGate::new(30_000);
    assert!(g.should_try(5));
    assert!(!g.should_try(29_999 + 5));
    assert!(g.should_try(30_000 + 5), "C-92/C-65: reconnect at most every 30 s");
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, .. ProptestConfig::default() })]

    /// C-92: matches the clause's state machine for any clock sequence (including backwards jumps).
    #[test]
    fn c92_matches_model(
        interval in 0u64..100_000,
        times in proptest::collection::vec(0u64..1_000_000, 1..64),
    ) {
        let mut g = RetryGate::new(interval);
        let mut t: Option<u64> = None;
        for now in times {
            let want = match t {
                None => {
                    t = Some(now);
                    true
                }
                Some(prev) if now < prev => {
                    t = Some(now);
                    false
                }
                Some(prev) if now >= prev + interval => {
                    t = Some(now);
                    true
                }
                Some(_) => false,
            };
            prop_assert_eq!(g.should_try(now), want, "C-92 at {}", now);
        }
    }
}
