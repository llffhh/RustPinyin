//! Acceptance test (design.md revision 6, release 0.1.2): the memory limits of C-102, through
//! `rpy_tip::data::load_system`.
//!
//! Release-only, real data (B.7): the files named by `RPY_SYSTEM_LEXICON`, `RPY_S2T_CONVERTER` and
//! `RPY_T2S_CONVERTER` are copied into a temporary `data` directory under their installed names. B.7 requires this
//! test on Windows; `rpy_tip::data` builds on every target, so it runs on Linux too. This binary holds this single
//! test and installs the counting global allocator (measured as in C-101), so nothing else runs while it measures.
//! Run it with `cargo test -p rpy-acceptance --release --test memory_c102 -- --nocapture` to see the numbers.
//!
//! Written by the Phase 1.5 Reviewer. Read-only for the Coder.

use std::sync::{Arc, Barrier};

use rpy_acceptance::counting::{self, Counting, mib};
use rpy_acceptance::real::env_path;
use rpy_tip::data::{SystemData, load_system};

#[global_allocator]
static A: Counting = Counting;

const MIB: isize = 1024 * 1024;

fn loaded_fully(d: &SystemData, what: &str) {
    assert!(d.failures.is_empty(), "{what}: no failures, got {:?}", d.failures);
    assert!(
        d.lexicon.is_some() && d.converter.is_some() && d.simplifier.is_some(),
        "{what}: the lexicon and both converters are loaded (C-66)"
    );
}

fn same_data(a: &SystemData, b: &SystemData) -> bool {
    Arc::ptr_eq(a.lexicon.as_ref().unwrap(), b.lexicon.as_ref().unwrap())
        && Arc::ptr_eq(a.converter.as_ref().unwrap(), b.converter.as_ref().unwrap())
        && Arc::ptr_eq(a.simplifier.as_ref().unwrap(), b.simplifier.as_ref().unwrap())
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "release-only, real data (design.md B.7): cargo test -p rpy-acceptance --release"
)]
fn c102_sharing_and_release_memory_limits() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    std::fs::create_dir(&data).unwrap();
    for (var, name) in [
        ("RPY_SYSTEM_LEXICON", "system.rpylex"),
        ("RPY_S2T_CONVERTER", "s2t.rpyconv"),
        ("RPY_T2S_CONVERTER", "t2s.rpyconv"),
    ] {
        std::fs::copy(env_path(var, "C-102"), data.join(name)).unwrap();
    }
    let data_ref: &std::path::Path = &data;
    let mut lines: Vec<String> = Vec::with_capacity(8);

    // The live heap before the first load.
    let base = counting::live();
    counting::reset_peak();
    let first = load_system(Some(data_ref));
    let kept1 = counting::live() - base;
    let peak1 = counting::peak() - base;
    loaded_fully(&first, "C-102: first load");

    let second = load_system(Some(data_ref));
    let further = counting::live() - base - kept1;
    loaded_fully(&second, "C-102: a further load while held");
    let shared = same_data(&first, &second);

    drop(second);
    drop(first);
    let after_release = counting::live() - base;

    // Two threads at once: each file is loaded once, so neither the peak nor the kept heap doubles.
    let barrier = Arc::new(Barrier::new(2));
    let path = data.clone();
    counting::reset_peak();
    let handles: Vec<_> = (0..2)
        .map(|_| {
            let barrier = Arc::clone(&barrier);
            let p = path.clone();
            std::thread::spawn(move || {
                barrier.wait();
                load_system(Some(&p))
            })
        })
        .collect();
    let both: Vec<SystemData> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    let kept2 = counting::live() - base;
    let peak2 = counting::peak() - base;
    for d in &both {
        loaded_fully(d, "C-102: two threads at once");
    }
    let shared2 = same_data(&both[0], &both[1]);
    drop(both);
    let after_release2 = counting::live() - base;

    lines.push(format!(
        "first load: kept {} ({kept1} B), peak {} ({peak1} B)",
        mib(kept1),
        mib(peak1)
    ));
    lines.push(format!("further load while held: +{further} B, same data: {shared}"));
    lines.push(format!("after the last release: {after_release} B over the start"));
    lines.push(format!(
        "two threads at once: kept {} ({kept2} B), peak {} ({peak2} B), same data: {shared2}, after release {after_release2} B",
        mib(kept2),
        mib(peak2)
    ));
    eprintln!("C-102 measurement (live heap from the Rust global allocator, relative to before the first load):");
    for l in &lines {
        eprintln!("  {l}");
    }

    assert!(shared, "C-102 Sharing: a further load while held returns the same data");
    assert!(
        further <= MIB,
        "C-102 Sharing: a further load_system adds at most 1 MiB of live heap, got {further} B"
    );
    assert!(
        after_release <= 64 * 1024,
        "C-102 Release: when the last holder is gone, the data is freed to within 64 KiB, got {after_release} B"
    );
    assert!(shared2, "C-102 Two threads at once: both get the same data");
    assert!(
        kept2 <= kept1 + MIB && peak2 <= peak1 + MIB,
        "C-102 Two threads at once: each file is loaded once (kept {kept2} B vs {kept1} B, peak {peak2} B vs {peak1} B)"
    );
    assert!(
        after_release2 <= 64 * 1024,
        "C-102 Release: freed again after the two threads, got {after_release2} B"
    );
}
