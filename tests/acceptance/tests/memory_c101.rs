//! Acceptance test (design.md revision 6, release 0.1.2): C-101, memory for the system data.
//!
//! Release-only, real data (B.7): `RPY_SYSTEM_LEXICON`, `RPY_S2T_CONVERTER` and `RPY_T2S_CONVERTER`. Runs on Linux
//! and Windows. This binary holds this single test and installs the counting global allocator, so nothing else
//! runs while it measures. Run it with `cargo test -p rpy-acceptance --release --test memory_c101 -- --nocapture`
//! to see the numbers.
//!
//! Written by the Phase 1.5 Reviewer. Read-only for the Coder.

use rpy_acceptance::counting::{self, Counting, mib};
use rpy_acceptance::must;
use rpy_acceptance::real::env_path;
use rpy_dict::{CompiledConverter, CompiledLexicon};

#[global_allocator]
static A: Counting = Counting;

const MIB: isize = 1024 * 1024;

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "release-only, real data (design.md B.7): cargo test -p rpy-acceptance --release"
)]
fn c101_system_data_kept_peak_and_after_drop() {
    let paths = [
        env_path("RPY_SYSTEM_LEXICON", "C-101"),
        env_path("RPY_S2T_CONVERTER", "C-101"),
        env_path("RPY_T2S_CONVERTER", "C-101"),
    ];
    let names = ["system.rpylex", "s2t.rpyconv", "t2s.rpyconv"];
    let sizes: Vec<usize> = paths
        .iter()
        .map(|p| std::fs::metadata(p).unwrap().len() as usize)
        .collect();
    // Large blocks (at least half the smallest file) are listed in the report to help find a kept file copy. They
    // are not asserted: a compact index may legitimately be as large as a file. "No copy of a whole file is kept"
    // is bounded by the 16 MiB limit below.
    counting::set_track_min(sizes.iter().copied().min().unwrap() / 2);
    let mut report: Vec<String> = Vec::with_capacity(8);

    let base = counting::live();
    counting::reset_peak();
    let mut overall_peak = 0isize;
    let step = |i: usize, report: &mut Vec<String>, before: isize| -> isize {
        let after = counting::live() - base;
        let peak = counting::peak() - base;
        report.push(format!(
            "{}: {} B on disk, kept {} (+{}), peak {} (+{} over the data loaded before it)",
            names[i],
            sizes[i],
            mib(after),
            mib(after - before),
            mib(peak),
            mib(peak - before)
        ));
        peak
    };

    counting::set_phase(1);
    let lex = must(CompiledLexicon::open(&paths[0]), "C-101: open system.rpylex");
    counting::set_phase(0);
    overall_peak = overall_peak.max(step(0, &mut report, 0));
    let k0 = counting::live() - base;
    counting::reset_peak();

    counting::set_phase(2);
    let s2t = must(CompiledConverter::open(&paths[1]), "C-101: open s2t.rpyconv");
    counting::set_phase(0);
    overall_peak = overall_peak.max(step(1, &mut report, k0));
    let k1 = counting::live() - base;
    counting::reset_peak();

    counting::set_phase(3);
    let t2s = must(CompiledConverter::open(&paths[2]), "C-101: open t2s.rpyconv");
    counting::set_phase(0);
    overall_peak = overall_peak.max(step(2, &mut report, k1));
    let kept = counting::live() - base;

    let large: Vec<String> = counting::tracked_live()
        .into_iter()
        .filter(|&(_, phase)| phase >= 1)
        .map(|(size, phase)| format!("{size} B ({})", names[phase - 1]))
        .collect();

    drop(t2s);
    drop(s2t);
    drop(lex);
    let after_drop = counting::live() - base;

    eprintln!("C-101 measurement (live heap from the Rust global allocator, relative to the start):");
    for r in &report {
        eprintln!("  {r}");
    }
    eprintln!(
        "  all three: kept {} ({kept} B), peak {} ({overall_peak} B), after drop {after_drop} B",
        mib(kept),
        mib(overall_peak)
    );
    eprintln!(
        "  large live blocks once loaded{}: {large:?}",
        if counting::overflowed() {
            " (list incomplete)"
        } else {
            ""
        }
    );

    assert!(
        kept <= 16 * MIB,
        "C-101: at most 16 MiB of live heap once all three are loaded, got {} ({report:?})",
        mib(kept)
    );
    assert!(
        overall_peak <= 40 * MIB,
        "C-101: live heap never exceeds 40 MiB during the loading, got {} ({report:?})",
        mib(overall_peak)
    );
    assert!(
        after_drop <= 64 * 1024,
        "C-101: at most 64 KiB more live heap after dropping all three, got {after_drop} B"
    );
}
