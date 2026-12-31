//! Acceptance tests (design.md revision 5, release 0.1.2): the `rpy-dictc` build tool.
//! Covers C-28 (`--direction`, `--t2s-phrases`, `--t2s-chars`, the `t2s` metadata, usage errors, E-03, E-30), C-96
//! (readings of essay-only words; revision 6: a weight without `%`, all kept shares 0) and C-97 (spelling normalisation and the tie rule), with the C-95 consequences for
//! the built `s2t` converter. Portable; runs `rpy-dictc` from `RPY_BIN_DIR` (default `target/release`; build it first
//! with `cargo build --release --workspace`).
//!
//! Fixtures: `rime_multi.dict.yaml` and `rime_multi_essay.txt` (shares as in the pinned dict),
//! `opencc_STCharacters_rev5.txt`, and the synthetic `opencc_TS*_rev5.txt` tables.
//!
//! Written by the Phase 1.5 Reviewer. Read-only for the Coder.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use rpy_acceptance::*;
use rpy_dict::{CompiledConverter, CompiledLexicon, DataKind};
use rpy_engine::{LexEntry, ScriptConverter, SimplifiedConverter};

const OPENCC_DEFAULT_SOURCE: &str = "OpenCC (unpinned)";

fn run(args: &[String]) -> Output {
    Command::new(bin_path("rpy-dictc"))
        .args(args)
        .output()
        .expect("run rpy-dictc")
}

fn s(p: &Path) -> String {
    p.to_str().unwrap().to_string()
}

fn fx(name: &str) -> String {
    s(&fixture(name))
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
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

fn mentions_line(o: &Output, line: usize) -> bool {
    text(o)
        .split(|c: char| !c.is_ascii_digit())
        .any(|t| t == line.to_string())
}

fn rime_args(out: &Path, t2s: bool) -> Vec<String> {
    let mut v = vec![
        "rime".into(),
        "--dict".into(),
        fx("rime_multi.dict.yaml"),
        "--essay".into(),
        fx("rime_multi_essay.txt"),
        "--out".into(),
        s(out),
    ];
    if t2s {
        v.extend([
            "--t2s-phrases".into(),
            fx("opencc_TSPhrases_rev5.txt"),
            "--t2s-chars".into(),
            fx("opencc_TSCharacters_rev5.txt"),
        ]);
    }
    v
}

/// Builds the revision 5 fixture lexicon and returns text → [(syllables, weight)], sorted.
fn build_multi(t2s: bool) -> BTreeMap<String, Vec<(String, u32)>> {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("system.rpylex");
    let o = run(&rime_args(&out, t2s));
    assert_exit(&o, 0, "C-28: rpy-dictc rime on the revision 5 fixtures");
    let l = must(CompiledLexicon::open(&out), "C-28: output opens as a lexicon");
    let all: Vec<LexEntry> = real::all_entries(&l);
    assert_eq!(all.len(), l.len(), "helper: every entry enumerated");
    let mut m: BTreeMap<String, Vec<(String, u32)>> = BTreeMap::new();
    for e in all {
        let p = e.syllables.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(" ");
        m.entry(e.text).or_default().push((p, e.weight));
    }
    for v in m.values_mut() {
        v.sort();
    }
    m
}

fn readings(m: &BTreeMap<String, Vec<(String, u32)>>, word: &str) -> Vec<(String, u32)> {
    m.get(word).cloned().unwrap_or_default()
}

fn pairs(v: &[(&str, u32)]) -> Vec<(String, u32)> {
    let mut out: Vec<(String, u32)> = v.iter().map(|(p, w)| (p.to_string(), *w)).collect();
    out.sort();
    out
}

fn opencc(out: &Path, direction: Option<&str>, phrases: &str, chars: &str) -> Output {
    let mut v = vec!["opencc".to_string()];
    if let Some(d) = direction {
        v.extend(["--direction".to_string(), d.to_string()]);
    }
    v.extend([
        "--phrases".into(),
        fx(phrases),
        "--chars".into(),
        fx(chars),
        "--out".into(),
        s(out),
    ]);
    run(&v)
}

fn build_converter(
    direction: Option<&str>,
    phrases: &str,
    chars: &str,
) -> (CompiledConverter, PathBuf, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.rpyconv");
    let o = opencc(&out, direction, phrases, chars);
    assert_exit(&o, 0, &format!("C-28: rpy-dictc opencc --direction {direction:?}"));
    let c = must(CompiledConverter::open(&out), "C-28: output opens as a converter");
    (c, out, dir)
}

// ----------------------------------------------------------------------------- C-28 options

#[test]
fn c28_opencc_direction_t2s_builds_the_t2s_converter() {
    let (c, out, _d) = build_converter(Some("t2s"), "opencc_TSPhrases.txt", "opencc_TSCharacters.txt");
    assert_eq!(c.meta().kind, DataKind::Converter, "C-28: kind");
    assert_eq!(c.meta().id, "t2s", "C-28: id t2s");
    assert_eq!(c.meta().license, "Apache-2.0", "C-28: licence");
    assert_eq!(c.meta().source, OPENCC_DEFAULT_SOURCE, "C-28: source without --source");
    assert_eq!(c.to_simplified("發展"), "发展", "C-28/C-25: the t2s tables");
    assert_eq!(c.to_simplified("乾坤"), "乾坤");
    assert_eq!(c.to_simplified("乾"), "干");
    let again = out.with_file_name("again.rpyconv");
    assert_exit(
        &opencc(&again, Some("t2s"), "opencc_TSPhrases.txt", "opencc_TSCharacters.txt"),
        0,
        "C-28",
    );
    assert_eq!(
        std::fs::read(&out).unwrap(),
        std::fs::read(&again).unwrap(),
        "C-28: byte-identical output"
    );
    // --source is accepted with --direction t2s.
    let src = out.with_file_name("src.rpyconv");
    let o = run(&[
        "opencc".into(),
        "--direction".into(),
        "t2s".into(),
        "--phrases".into(),
        fx("opencc_TSPhrases.txt"),
        "--chars".into(),
        fx("opencc_TSCharacters.txt"),
        "--out".into(),
        s(&src),
        "--source".into(),
        "OpenCC@f850085".into(),
    ]);
    assert_exit(&o, 0, "C-28: --direction t2s with --source");
    assert_eq!(
        must(CompiledConverter::open(&src), "open").meta().source,
        "OpenCC@f850085"
    );
}

#[test]
fn c28_opencc_direction_defaults_to_s2t() {
    for d in [None, Some("s2t")] {
        let (c, _out, _d) = build_converter(d, "opencc_STPhrases.txt", "opencc_STCharacters.txt");
        assert_eq!(c.meta().id, "s2t", "C-28: --direction {d:?} gives id s2t");
        assert_eq!(c.to_traditional("头发"), "頭髮");
    }
}

#[test]
fn c28_revision5_usage_errors_exit_2() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("x.out");
    let o = s(&out);
    let base_opencc = |d: &[&str]| -> Vec<String> {
        let mut v: Vec<String> = vec!["opencc".into()];
        v.extend(d.iter().map(|x| x.to_string()));
        v.extend([
            "--phrases".into(),
            fx("opencc_TSPhrases.txt"),
            "--chars".into(),
            fx("opencc_TSCharacters.txt"),
            "--out".into(),
            o.clone(),
        ]);
        v
    };
    let mut cases: Vec<Vec<String>> = vec![
        base_opencc(&["--direction", "x2y"]),
        base_opencc(&["--direction", "T2S"]),
        base_opencc(&["--direction", ""]),
    ];
    let mut no_value = base_opencc(&[]);
    no_value.push("--direction".into());
    cases.push(no_value);
    let mut one = rime_args(&out, false);
    one.extend(["--t2s-phrases".into(), fx("opencc_TSPhrases_rev5.txt")]);
    cases.push(one);
    let mut one = rime_args(&out, false);
    one.extend(["--t2s-chars".into(), fx("opencc_TSCharacters_rev5.txt")]);
    cases.push(one);
    for args in cases {
        let r = run(&args);
        assert_exit(&r, 2, &format!("C-28: usage error {args:?}"));
        assert!(!out.exists(), "C-28: no output file after a usage error {args:?}");
    }
}

#[test]
fn c28_e03_missing_t2s_input_exits_1() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("system.rpylex");
    let mut args = rime_args(&out, false);
    args.extend([
        "--t2s-phrases".into(),
        fx("opencc_TSPhrases_rev5.txt"),
        "--t2s-chars".into(),
        s(&dir.path().join("missing-TSCharacters.txt")),
    ]);
    let r = run(&args);
    assert_exit(&r, 1, "C-28/E-03: a missing --t2s-chars file");
    assert!(!out.exists(), "C-28: no output file on failure");

    let out = dir.path().join("t2s.rpyconv");
    let r = run(&[
        "opencc".into(),
        "--direction".into(),
        "t2s".into(),
        "--phrases".into(),
        s(&dir.path().join("missing-TSPhrases.txt")),
        "--chars".into(),
        fx("opencc_TSCharacters.txt"),
        "--out".into(),
        s(&out),
    ]);
    assert_exit(&r, 1, "C-28/E-03: a missing t2s phrases file");
    assert!(!out.exists());
}

#[test]
fn c28_e30_malformed_t2s_line_fails_with_line_number() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("t2s.rpyconv");
    let r = opencc(&out, Some("t2s"), "opencc_TSPhrases.txt", "opencc_TSCharacters_bad.txt");
    assert_exit(&r, 1, "C-28/E-30: malformed TSCharacters line");
    assert!(
        mentions_line(&r, 3),
        "C-28/E-30: the report names the 1-based line 3: {}",
        text(&r)
    );
    assert!(!out.exists(), "C-28: no output file on failure");

    let out = dir.path().join("system.rpylex");
    let mut args = rime_args(&out, false);
    args.extend([
        "--t2s-phrases".into(),
        fx("opencc_TSPhrases_rev5.txt"),
        "--t2s-chars".into(),
        fx("opencc_TSCharacters_bad.txt"),
    ]);
    let r = run(&args);
    assert_exit(&r, 1, "C-28/E-30: malformed --t2s-chars line");
    assert!(
        mentions_line(&r, 3),
        "C-28/E-30: the report names the 1-based line 3: {}",
        text(&r)
    );
    assert!(!out.exists());
}

// ----------------------------------------------------------------------------- C-96

#[test]
fn c96_common_readings_give_one_entry_per_combination() {
    let m = build_multi(false);
    assert_eq!(
        readings(&m, "都是"),
        pairs(&[("dou shi", 1_000_000), ("du shi", 56_635)]),
        "C-96 steps 1, 3, 4: 都 dou 94.64% and du 5.36% are both common (>= 5%); du shi gets 1e6 * 536 / 9464"
    );
    assert_eq!(
        readings(&m, "行人"),
        pairs(&[("xing ren", 1_000_000), ("hang ren", 89_561)]),
        "C-96: 行 xing 91.78% and hang 8.22%"
    );
}

#[test]
fn c96_readings_under_5_percent_are_ignored() {
    let m = build_multi(false);
    assert_eq!(
        readings(&m, "和平"),
        pairs(&[("he ping", 1000)]),
        "C-96 step 1: 和 huo 0.02% is not common"
    );
    assert_eq!(
        readings(&m, "啊是"),
        pairs(&[("e shi", 500)]),
        "C-96 step 1: every reading of 啊 is below 5%, so the one with the highest share (e 2%) is common"
    );
    assert_eq!(
        readings(&m, "重要"),
        pairs(&[("chong yao", 800), ("zhong yao", 800)]),
        "C-96 step 1: all below 5% and tied at the highest share: both are common, each with the full weight"
    );
}

#[test]
fn c96_zhu_and_zhe_follow_the_essay_spelling() {
    let m = build_multi(false);
    assert_eq!(
        readings(&m, "看著"),
        pairs(&[("kan zhe", 700)]),
        "C-96 step 2 + C-97: essay 看着 → 着 has its common readings other than zhu (zhe); the text is normalised to 看著"
    );
    assert!(!m.contains_key("看着"), "C-97: 着 is normalised to 著");
    assert_eq!(
        readings(&m, "著作"),
        pairs(&[("zhu zuo", 600)]),
        "C-96 step 2: in the essay 著 has the single reading zhu"
    );
    assert_eq!(readings(&m, "著名"), pairs(&[("zhu ming", 650)]), "C-96 step 2");
}

#[test]
fn c96_dict_words_keep_their_dict_readings() {
    let m = build_multi(false);
    assert_eq!(
        readings(&m, "了解"),
        pairs(&[("liao jie", 900)]),
        "C-96: a dict word keeps exactly the readings the dict lists (liao, a rare reading of 了), weighted by the essay"
    );
    let le: Vec<String> = readings(&m, "了").into_iter().map(|(p, _)| p).collect();
    assert!(
        le.contains(&"le".to_string()) && le.contains(&"liao".to_string()),
        "C-96: the dict word 了 keeps both readings, rare ones included: {le:?}"
    );
}

#[test]
fn c96_bound_of_8_keeps_the_best_combinations() {
    let m = build_multi(false);
    assert_eq!(
        readings(&m, "都行覺乾"),
        pairs(&[
            ("dou xing jue qian", 1_000_000),
            ("dou xing jiao qian", 279_263),
            ("dou xing jue gan", 275_184),
            ("dou hang jue qian", 89_561),
            ("dou xing jiao gan", 76_848),
            ("du xing jue qian", 56_635),
            ("dou hang jiao qian", 25_011),
            ("dou hang jue gan", 24_645),
        ]),
        "C-96 steps 4, 5: 16 combinations, extended left to right, the 8 best kept after each character, each \
         character's factor applied and rounded down in turn; the likeliest combination keeps the full essay weight"
    );
}

#[test]
fn c96_weights_zero_stays_zero_and_otherwise_at_least_one() {
    let m = build_multi(false);
    assert_eq!(
        readings(&m, "都行"),
        pairs(&[("dou xing", 0), ("dou hang", 0), ("du xing", 0), ("du hang", 0)]),
        "C-96 step 4: an essay weight of 0 stays 0"
    );
    assert_eq!(
        readings(&m, "都都"),
        pairs(&[("dou dou", 1), ("dou du", 1), ("du dou", 1), ("du du", 1)]),
        "C-96 step 4: the result is at least 1"
    );
}

#[test]
fn c96_words_without_a_reading_are_dropped() {
    let m = build_multi(false);
    assert!(
        !m.contains_key("㐀行"),
        "C-28/C-96: a word that holds a char with no reading is dropped"
    );
    assert!(
        !m.contains_key("坤"),
        "C-96 step 6: a single-char essay entry that is not a dict word gets no derived reading"
    );
}

#[test]
fn c96_weight_without_percent_is_a_percentage() {
    let m = build_multi(false);
    assert_eq!(
        readings(&m, "繰是"),
        pairs(&[("sao shi", 1000), ("qiao shi", 500)]),
        "C-96 step 1 (revision 6): `繰 qiao 30` is 30% and `繰 zao 0` is 0% (not common); sao 60% keeps the full \
         weight and qiao gets 1000 * 3000 / 6000"
    );
}

#[test]
fn c96_all_kept_shares_zero_leave_the_weight_unchanged() {
    let m = build_multi(false);
    assert_eq!(
        readings(&m, "叒是"),
        pairs(&[("ruo shi", 800), ("zhuo shi", 800)]),
        "C-96 steps 1, 4 (revision 6): 叒 ruo 0% and zhuo 0 are tied at the highest share 0, both kept, equally \
         likely, and the weight is unchanged"
    );
    assert_eq!(
        readings(&m, "都叒"),
        pairs(&[("dou ruo", 1000), ("dou zhuo", 1000), ("du ruo", 56), ("du zhuo", 56)]),
        "C-96 step 4 (revision 6): 都 applies its factor (1000 * 536 / 9464 = 56), then 叒 leaves the weight unchanged"
    );
}

// ----------------------------------------------------------------------------- C-97

#[test]
fn c97_taiwan_table_normalises_lexicon_text() {
    let m = build_multi(false);
    for (variant, normal, pinyin) in [
        ("覈", "核", "he"),
        ("糉", "粽", "zong"),
        ("脣", "唇", "chun"),
        ("癡", "痴", "chi"),
        ("皁", "皂", "zao"),
        ("竈", "灶", "zao"),
        ("爲", "為", "wei"),
    ] {
        assert!(
            readings(&m, normal).iter().any(|(p, _)| p == pinyin),
            "C-97: {variant} is normalised to {normal}: {:?}",
            m.keys().collect::<Vec<_>>()
        );
    }
    assert_eq!(
        readings(&m, "考核"),
        pairs(&[("kao he", 6793)]),
        "C-97: essay 考覈 → 考核"
    );
    let variants: Vec<char> = real::TAIWAN_TABLE.iter().map(|(k, _)| *k).collect();
    for t in m.keys() {
        assert!(
            !t.chars().any(|c| variants.contains(&c)),
            "C-97: no lexicon text keeps a variant char: {t}"
        );
    }
}

#[test]
fn c97_s2t_values_are_normalised_and_c95_holds_for_the_built_converter() {
    let (c, _out, _d) = build_converter(None, "opencc_STPhrases.txt", "opencc_STCharacters_rev5.txt");
    assert_eq!(
        c.to_traditional("里"),
        "裡",
        "C-97: the s2t values are normalised (裏 → 裡)"
    );
    assert_eq!(c.to_traditional("说"), "說", "C-97: 説 → 說");
    assert_eq!(c.to_traditional("为"), "為", "C-97: 爲 → 為");
    assert_eq!(c.to_traditional("粽"), "粽", "C-97: 糉 → 粽");
    assert_eq!(c.to_traditional("唇"), "唇", "C-97: 脣 → 唇");
    assert_eq!(c.to_traditional("霉"), "黴", "C-25: 霉 keeps 黴 as its first value");
    assert!(
        !c.is_simplified("倒霉"),
        "C-97: the s2t row of 霉 also lists 霉 as its last value, so 倒霉 is not a Simplified spelling (C-95)"
    );
    for t in ["粽", "唇", "核", "干", "后", "里", "于"] {
        assert!(!c.is_simplified(t), "C-95/C-97: {t} is one of its own row's values");
    }
    for t in ["发", "说", "没"] {
        assert!(c.is_simplified(t), "C-95: {t} is Simplified-only");
    }
}

#[test]
fn c97_t2s_keys_are_also_accepted_in_normalised_form() {
    let (c, _out, _d) = build_converter(Some("t2s"), "opencc_TSPhrases_rev5.txt", "opencc_TSCharacters_rev5.txt");
    assert_eq!(c.to_simplified("衆"), "众");
    assert_eq!(
        c.to_simplified("眾"),
        "众",
        "C-97: the t2s key 衆 is also accepted in its normalised form 眾 (the file has no 眾 row)"
    );
    assert_eq!(c.to_simplified("爲"), "为");
    assert_eq!(
        c.to_simplified("為"),
        "伪",
        "C-97: the file already has a row for 為, so that row is kept"
    );
    assert_eq!(c.to_simplified("乾衆"), "乾众", "C-25: phrase table");
    assert_eq!(
        c.to_simplified("乾眾"),
        "乾众",
        "C-97: a phrase key is also accepted in its normalised form"
    );
    assert_eq!(
        c.to_simplified("著"),
        "着",
        "C-97: the t2s values are never normalised (着 stays 着)"
    );
}

#[test]
fn c97_tie_rule_ranks_the_traditional_spelling_first() {
    let m = build_multi(true);
    assert_eq!(
        readings(&m, "於是"),
        pairs(&[("yu shi", 5001)]),
        "C-97 tie rule: S(於是) = 于是, an essay-only word with S(于是) = 于是 and the same essay weight: +1"
    );
    assert_eq!(
        readings(&m, "于是"),
        pairs(&[("yu shi", 5000)]),
        "C-97: both spellings stay"
    );
    assert_eq!(
        readings(&m, "製作"),
        pairs(&[("zhi zuo", 2001)]),
        "C-97 tie rule: 製作 ahead of 制作"
    );
    assert_eq!(readings(&m, "制作"), pairs(&[("zhi zuo", 2000)]));
    assert_eq!(
        readings(&m, "老闆"),
        pairs(&[("lao ban", 4000)]),
        "C-97: no tie (different essay weights): unchanged"
    );
    assert_eq!(readings(&m, "老板"), pairs(&[("lao ban", 3000)]));

    let plain = build_multi(false);
    assert_eq!(
        readings(&plain, "於是"),
        pairs(&[("yu shi", 5000)]),
        "C-28: without --t2s-phrases/--t2s-chars the tie rule is off"
    );
    assert_eq!(readings(&plain, "製作"), pairs(&[("zhi zuo", 2000)]));
}
