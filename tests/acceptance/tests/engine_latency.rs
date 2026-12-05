//! Acceptance test: C-24 latency. Release-only (design.md B.7).
//!
//! Uses the real compiled data from `RPY_SYSTEM_LEXICON` (system.rpylex) and
//! `RPY_S2T_CONVERTER` (s2t.rpyconv). A missing variable fails the test.
//! In debug builds the test is ignored; run it with `cargo test -p rpy-acceptance --release`.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rpy_acceptance::*;
use rpy_dict::{CompiledConverter, CompiledLexicon};
use rpy_engine::{Engine, EngineConfig, LexiconSet, LexiconSource, Script, ScriptConverter};

const INPUTS: &[&str] = &[
    "nihao",
    "woshizhongguoren",
    "jintiantianqizhenhao",
    "womenyiqiquchifanba",
    "zhonghuarenmingongheguo",
    "beijingshirenmindaibiaodahui",
    "zhegewentiwomenmingtianzaitaolun",
    "wxhxbydsj",
    "zhuangshuangchuangguangkuang",
    "shishishishishishishishishishish",
    "a'o'e'ai'ei'ao'ou'an'en'ang'eng",
    "xianzaishijiandaolewomenkaishi",
];

fn env_path(var: &str) -> PathBuf {
    match std::env::var_os(var) {
        Some(p) => PathBuf::from(p),
        None => panic!("C-24: {var} is not set; the latency test needs the real compiled data (design.md B.7)"),
    }
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "C-24 is release-only: cargo test -p rpy-acceptance --release"
)]
fn c24_handle_key_p99_within_20ms() {
    let lex = must(
        CompiledLexicon::open(&env_path("RPY_SYSTEM_LEXICON")),
        "open system lexicon",
    );
    let conv = must(
        CompiledConverter::open(&env_path("RPY_S2T_CONVERTER")),
        "open converter",
    );
    assert!(lex.len() > 10_000, "C-24: the full system lexicon is loaded");
    let lex: Arc<dyn LexiconSource> = Arc::new(lex);
    let conv: Arc<dyn ScriptConverter> = Arc::new(conv);
    let mut samples: Vec<Duration> = Vec::new();
    for script in [Script::Simplified, Script::Traditional] {
        for cfg in [EngineConfig::default(), config(9, true, vec![])] {
            let mut e = must(
                Engine::new(
                    cfg,
                    LexiconSet {
                        system: Some(lex.clone()),
                        user: None,
                        converter: Some(conv.clone()),
                    },
                ),
                "Engine::new",
            );
            e.set_learning(true);
            e.set_script(script);
            for _round in 0..5 {
                for input in INPUTS {
                    assert!(input.len() <= 32);
                    for c in input.chars() {
                        let k = char_key(c);
                        let t = Instant::now();
                        let _ = e.handle_key(&k);
                        samples.push(t.elapsed());
                    }
                    let t = Instant::now();
                    let _ = e.handle_key(&ev(rpy_engine::Key::PageDown));
                    samples.push(t.elapsed());
                    let t = Instant::now();
                    let _ = e.handle_key(&ev(rpy_engine::Key::Space));
                    samples.push(t.elapsed());
                    e.reset();
                }
            }
        }
    }
    samples.sort();
    let p99 = samples[(samples.len() * 99) / 100];
    assert!(
        p99 <= Duration::from_millis(20),
        "C-24: p99 handle_key latency {p99:?} > 20 ms ({} samples)",
        samples.len()
    );
}
