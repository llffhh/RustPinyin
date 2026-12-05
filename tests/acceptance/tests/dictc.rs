//! Acceptance tests: the `rpy-dictc` build tool.
//! Covers C-28 (output, metadata, `--source`, exit codes 0/1/2, no output left on failure,
//! determinism, revision 4: off-inventory syllables skipped), E-03 (missing input file), E-30.
//! Portable; runs the `rpy-dictc` binary from `RPY_BIN_DIR` (default `target/release`; build it
//! first with `cargo build --release --workspace`).

use std::path::Path;
use std::process::{Command, Output};

use rpy_acceptance::*;
use rpy_dict::{CompiledConverter, CompiledLexicon, DataKind};
use rpy_engine::{LexiconSource, ScriptConverter, SyllablePattern};

const RIME_DEFAULT_SOURCE: &str = "rime-luna-pinyin + rime-essay (unpinned)";
const OPENCC_DEFAULT_SOURCE: &str = "OpenCC (unpinned)";

fn dictc(args: &[&str]) -> Output {
    Command::new(bin_path("rpy-dictc"))
        .args(args)
        .output()
        .expect("run rpy-dictc")
}

fn rime_args(dict: &str, out: &Path) -> Vec<String> {
    vec![
        "rime".into(),
        "--dict".into(),
        fixture(dict).to_str().unwrap().into(),
        "--essay".into(),
        fixture("rime_essay.txt").to_str().unwrap().into(),
        "--out".into(),
        out.to_str().unwrap().into(),
    ]
}

fn opencc_args(chars: &str, out: &Path) -> Vec<String> {
    vec![
        "opencc".into(),
        "--phrases".into(),
        fixture("opencc_STPhrases.txt").to_str().unwrap().into(),
        "--chars".into(),
        fixture(chars).to_str().unwrap().into(),
        "--out".into(),
        out.to_str().unwrap().into(),
    ]
}

fn run(args: &[String]) -> Output {
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    dictc(&refs)
}

fn with_source(mut args: Vec<String>, source: &str) -> Vec<String> {
    args.push("--source".into());
    args.push(source.into());
    args
}

fn build_rime(out: &Path) -> Output {
    run(&rime_args("rime_luna_pinyin.dict.yaml", out))
}

fn build_opencc(out: &Path, chars: &str) -> Output {
    run(&opencc_args(chars, out))
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn lookup_weight(l: &CompiledLexicon, text: &str, pinyin: &str) -> Option<u32> {
    let pat: Vec<_> = syls(pinyin)
        .into_iter()
        .map(|s| SyllablePattern::AnyOf(vec![s]))
        .collect();
    let mut out = Vec::new();
    l.lookup(&pat, &mut out);
    out.iter()
        .find(|e| e.text == text && e.syllables == syls(pinyin))
        .map(|e| e.weight)
}

fn mentions_line(o: &Output, line: usize) -> bool {
    text(o)
        .split(|c: char| !c.is_ascii_digit())
        .any(|t| t == line.to_string())
}

fn contains(bytes: &[u8], needle: &str) -> bool {
    bytes.windows(needle.len()).any(|w| w == needle.as_bytes())
}

#[track_caller]
fn assert_exit(o: &Output, code: i32, what: &str) {
    assert_eq!(
        o.status.code(),
        Some(code),
        "{what}: exit code {code}; output: {}",
        text(o)
    );
}

// ----------------------------------------------------------------------------- C-28 rime

#[test]
fn c28_rime_builds_system_lexicon() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("system.rpylex");
    let o = build_rime(&out);
    assert_exit(&o, 0, "C-28: rpy-dictc rime succeeds");
    let l = must(CompiledLexicon::open(&out), "C-28: output opens as a lexicon");
    assert_eq!(l.meta().kind, DataKind::SystemLexicon, "C-28: kind");
    assert_eq!(l.meta().id, "system", "C-28: id");
    assert_eq!(l.meta().license, "LGPL-3.0", "C-28: licence");
    assert_eq!(l.meta().source, RIME_DEFAULT_SOURCE, "C-28: source without --source");

    let w_nihao = lookup_weight(&l, "你好", "ni hao").expect("C-28: dict word/reading pair 你好");
    let w_ni = lookup_weight(&l, "你", "ni").expect("C-28: 你");
    let w_hao = lookup_weight(&l, "好", "hao").expect("C-28: 好");
    assert!(
        w_nihao > w_ni && w_ni > w_hao,
        "C-28: weighted by essay frequency (900 > 500 > 400)"
    );
    assert!(
        lookup_weight(&l, "号", "hao").is_some(),
        "C-28: dict words without essay frequency are kept"
    );
    assert!(lookup_weight(&l, "发展", "fa zhan").is_some());
    assert!(
        lookup_weight(&l, "头发", "tou fa").is_some(),
        "C-28: essay-only word gets its reading from the dict's character readings"
    );
    assert_eq!(
        l.len(),
        9,
        "C-28: 8 dict entries + 1 derived essay word; 㐀 (no reading) is dropped"
    );
}

#[test]
fn c28_rime_source_flag() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("system.rpylex");
    let source = "rime-luna-pinyin@0123abcd + rime-essay@4567ef01";
    let o = run(&with_source(rime_args("rime_luna_pinyin.dict.yaml", &out), source));
    assert_exit(&o, 0, "C-28: rime with --source succeeds");
    let l = must(CompiledLexicon::open(&out), "C-28: output opens");
    assert_eq!(l.meta().source, source, "C-28: --source text is recorded");
    assert_eq!(l.meta().id, "system");
    assert_eq!(l.meta().license, "LGPL-3.0");
}

#[test]
fn c28_rime_output_is_deterministic() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.rpylex");
    let b = dir.path().join("b.rpylex");
    assert_exit(&build_rime(&a), 0, "C-28");
    assert_exit(&build_rime(&b), 0, "C-28");
    assert_eq!(
        std::fs::read(&a).unwrap(),
        std::fs::read(&b).unwrap(),
        "C-28: byte-identical output"
    );
    let c = dir.path().join("c.rpylex");
    let d = dir.path().join("d.rpylex");
    let src = "rime-luna-pinyin@aa + rime-essay@bb";
    assert_exit(
        &run(&with_source(rime_args("rime_luna_pinyin.dict.yaml", &c), src)),
        0,
        "C-28",
    );
    assert_exit(
        &run(&with_source(rime_args("rime_luna_pinyin.dict.yaml", &d), src)),
        0,
        "C-28",
    );
    assert_eq!(
        std::fs::read(&c).unwrap(),
        std::fs::read(&d).unwrap(),
        "C-28: same inputs and same --source give byte-identical output"
    );
}

#[test]
fn c28_rime_skips_syllables_outside_the_inventory() {
    // Revision 4 note: a structurally valid line whose syllables are outside the C-01 inventory
    // (m, ng, hm, hng) is skipped and counted, not E-30. The printed counts are not contractual.
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("system.rpylex");
    let o = run(&rime_args("rime_luna_pinyin_offinventory.dict.yaml", &out));
    assert_exit(&o, 0, "C-28: off-inventory syllables are skipped, the build succeeds");
    let l = must(CompiledLexicon::open(&out), "C-28: output opens as a lexicon");
    assert_eq!(
        l.len(),
        9,
        "C-28: the same 9 entries as the base excerpt; the 5 off-inventory lines are skipped"
    );
    assert!(
        lookup_weight(&l, "你好", "ni hao").is_some(),
        "C-28: valid lines are kept"
    );
    assert!(lookup_weight(&l, "头发", "tou fa").is_some());
    let mut all = Vec::new();
    for p in ["hao", "ni", "fa", "zhan", "tou", "ni hao", "fa zhan", "tou fa"] {
        let pat: Vec<_> = syls(p).into_iter().map(|s| SyllablePattern::AnyOf(vec![s])).collect();
        l.lookup(&pat, &mut all);
    }
    for word in ["呣", "嗯", "噷", "哼", "嗯好"] {
        assert!(
            !all.iter().any(|e| e.text == word),
            "C-28: {word} (off-inventory reading) is not in the lexicon"
        );
    }
}

// ----------------------------------------------------------------------------- C-28 opencc

#[test]
fn c28_opencc_builds_converter() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("s2t.rpyconv");
    let o = build_opencc(&out, "opencc_STCharacters.txt");
    assert_exit(&o, 0, "C-28: rpy-dictc opencc succeeds");
    let c = must(CompiledConverter::open(&out), "C-28: output opens as a converter");
    assert_eq!(c.to_traditional("头发"), "頭髮");
    assert_eq!(c.to_traditional("发展"), "發展");
    assert_eq!(c.to_traditional("发"), "發", "C-25: first value");
    assert_eq!(c.to_traditional("后"), "後");
    // CompiledConverter has no meta() accessor; C-26 requires the file to carry the LexiconMeta.
    let bytes = std::fs::read(&out).unwrap();
    assert!(contains(&bytes, "Apache-2.0"), "C-28: converter records its licence");
    assert!(contains(&bytes, "s2t"), "C-28: converter records id s2t");
    assert!(
        contains(&bytes, OPENCC_DEFAULT_SOURCE),
        "C-28: source without --source is {OPENCC_DEFAULT_SOURCE:?}"
    );
    let again = dir.path().join("s2t-2.rpyconv");
    assert_exit(&build_opencc(&again, "opencc_STCharacters.txt"), 0, "C-28");
    assert_eq!(bytes, std::fs::read(&again).unwrap(), "C-28: byte-identical output");
}

#[test]
fn c28_opencc_source_flag() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("s2t.rpyconv");
    let source = "OpenCC@89abcdef";
    let o = run(&with_source(opencc_args("opencc_STCharacters.txt", &out), source));
    assert_exit(&o, 0, "C-28: opencc with --source succeeds");
    let bytes = std::fs::read(&out).unwrap();
    assert!(contains(&bytes, source), "C-28: --source text is recorded");
    assert!(
        !contains(&bytes, OPENCC_DEFAULT_SOURCE),
        "C-28: the default source is not used when --source is given"
    );
    must(CompiledConverter::from_bytes(bytes), "C-28: output opens");
}

// ----------------------------------------------------------------------------- C-28 exit codes

#[test]
fn c28_usage_errors_exit_2() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("x.out");
    let o_str = out.to_str().unwrap();
    let dict = fixture("rime_luna_pinyin.dict.yaml");
    let essay = fixture("rime_essay.txt");
    let (dict, essay) = (dict.to_str().unwrap(), essay.to_str().unwrap());
    let cases: Vec<Vec<&str>> = vec![
        vec![],
        vec!["no-such-subcommand"],
        vec!["rime"],
        vec!["rime", "--dict", dict, "--essay", essay],
        vec!["rime", "--dict", dict, "--out", o_str],
        vec!["rime", "--dict", dict, "--essay", essay, "--out", o_str, "--bogus", "x"],
        vec!["opencc", "--chars", dict, "--out", o_str],
        vec![
            "opencc",
            "--phrases",
            dict,
            "--chars",
            dict,
            "--out",
            o_str,
            "--dict",
            dict,
        ],
    ];
    for args in cases {
        let o = dictc(&args);
        assert_exit(&o, 2, &format!("C-28: usage error {args:?}"));
        assert!(!out.exists(), "C-28: no output file after a usage error {args:?}");
    }
}

#[test]
fn e03_missing_input_file_exits_1() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("system.rpylex");
    let missing = dir.path().join("missing.dict.yaml");
    let o = dictc(&[
        "rime",
        "--dict",
        missing.to_str().unwrap(),
        "--essay",
        fixture("rime_essay.txt").to_str().unwrap(),
        "--out",
        out.to_str().unwrap(),
    ]);
    assert_exit(&o, 1, "C-28/E-03: a missing input file is an I/O error");
    assert!(!out.exists(), "C-28: no output file is left behind on failure");

    let out = dir.path().join("s2t.rpyconv");
    let o = dictc(&[
        "opencc",
        "--phrases",
        missing.to_str().unwrap(),
        "--chars",
        fixture("opencc_STCharacters.txt").to_str().unwrap(),
        "--out",
        out.to_str().unwrap(),
    ]);
    assert_exit(&o, 1, "C-28/E-03: a missing OpenCC input file is an I/O error");
    assert!(!out.exists(), "C-28: no output file is left behind on failure");
}

// ----------------------------------------------------------------------------- E-30

#[test]
fn e30_malformed_rime_line_fails_with_line_number() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("system.rpylex");
    let o = run(&rime_args("rime_luna_pinyin_bad.dict.yaml", &out));
    assert_exit(&o, 1, "C-28/E-30: a malformed line fails the build with exit code 1");
    assert!(mentions_line(&o, 11), "E-30: the report names the 1-based line 11");
    assert!(!out.exists(), "C-28: no output file is left behind on failure");
}

#[test]
fn e30_malformed_opencc_line_fails_with_line_number() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("s2t.rpyconv");
    let o = build_opencc(&out, "opencc_STCharacters_bad.txt");
    assert_exit(&o, 1, "C-28/E-30: a malformed line fails the build with exit code 1");
    assert!(mentions_line(&o, 3), "E-30: the report names the 1-based line 3");
    assert!(!out.exists(), "C-28: no output file is left behind on failure");
}
