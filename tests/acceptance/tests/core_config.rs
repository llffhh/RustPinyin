//! Acceptance tests: `config.toml` and `state.toml`.
//! Covers C-37 (including `load_config`, revision 3), C-40, E-13 (syntax, unreadable, not UTF-8),
//! E-14, E-15, INV-09 (Config::parse, parse_state). Portable.

use proptest::prelude::*;
use rpy_acceptance::*;
use rpy_core::{Config, UserState, default_config_text, load_config, parse_state, state_to_toml};
use rpy_engine::{FuzzyPair, Script};

fn parse(text: &str) -> Config {
    must(Config::parse(text), &format!("Config::parse({text:?})"))
}

// ----------------------------------------------------------------------------- C-37

#[test]
fn c37_default_template_parses_to_default() {
    assert!(
        Config::parse(default_config_text()).ok() == Some(Config::default()),
        "C-37: default_config_text() parses to Config::default()"
    );
    assert!(default_config_text().contains('#'), "C-37: the template is commented");
}

#[test]
fn c37_missing_keys_take_defaults() {
    assert!(
        parse("") == Config::default(),
        "C-37: an empty file is the default config"
    );
    assert!(parse("schema = 1\n") == Config::default());
    assert!(parse("[input]\n") == Config::default());
    assert!(
        parse("[candidates]\npage_size = 5\n") == Config::default(),
        "C-37: explicit defaults equal the default"
    );
    assert!(
        parse("[dictionary]\nlearning = true\n[appearance]\ntheme = \"system\"\nfont_size_pt = 0\n")
            == Config::default()
    );
    assert!(parse("[input]\nfuzzy = []\nabbreviation = false\ntraditional_hotkey = true\n") == Config::default());
}

#[test]
fn c37_default_engine_config() {
    let e = Config::default().engine_config();
    assert!(e.fuzzy.is_empty(), "C-37: fuzzy = []");
    assert!(!e.abbreviation, "C-37: abbreviation = false");
    assert_eq!(e.page_size, 5, "C-37: page_size = 5");
}

#[test]
fn c37_full_config_maps_to_engine_config() {
    let c = must(load_config(&fixture("config_full.toml")), "load_config");
    let e = c.engine_config();
    assert_eq!(e.fuzzy.len(), 2);
    assert!(
        e.fuzzy.contains(&FuzzyPair::ZZh) && e.fuzzy.contains(&FuzzyPair::AnAng),
        "C-37: fuzzy strings map to pairs"
    );
    assert!(!e.abbreviation);
    assert_eq!(e.page_size, 7);
    assert!(
        c == parse(&std::fs::read_to_string(fixture("config_full.toml")).unwrap()),
        "load_config == parse(file)"
    );
}

#[test]
fn c37_every_fuzzy_name() {
    let names = [
        ("z-zh", FuzzyPair::ZZh),
        ("c-ch", FuzzyPair::CCh),
        ("s-sh", FuzzyPair::SSh),
        ("l-n", FuzzyPair::LN),
        ("f-h", FuzzyPair::FH),
        ("r-l", FuzzyPair::RL),
        ("an-ang", FuzzyPair::AnAng),
        ("en-eng", FuzzyPair::EnEng),
        ("in-ing", FuzzyPair::InIng),
        ("ian-iang", FuzzyPair::IanIang),
        ("uan-uang", FuzzyPair::UanUang),
    ];
    for (n, p) in names {
        let c = parse(&format!("[input]\nfuzzy = [\"{n}\"]\n"));
        assert_eq!(c.engine_config().fuzzy, vec![p], "C-37: {n:?}");
    }
}

#[test]
fn c37_every_non_engine_option_is_modelled() {
    for text in [
        "[input]\ntraditional_hotkey = false\n",
        "[dictionary]\nlearning = false\n",
        "[appearance]\ntheme = \"light\"\n",
        "[appearance]\ntheme = \"dark\"\n",
        "[appearance]\nfont_size_pt = 9\n",
        "[appearance]\nfont_size_pt = 24\n",
    ] {
        assert!(
            parse(text) != Config::default(),
            "C-37: {text:?} differs from the default"
        );
    }
    assert!(parse("[appearance]\ntheme = \"light\"\n") != parse("[appearance]\ntheme = \"dark\"\n"));
}

#[test]
fn c37_page_size_range() {
    for ps in 3..=9 {
        assert_eq!(
            parse(&format!("[candidates]\npage_size = {ps}\n"))
                .engine_config()
                .page_size,
            ps as u8
        );
    }
}

#[test]
fn e14_schema_violations_name_the_key() {
    let cases: &[(&str, &str)] = &[
        ("foo = 1\n", "foo"),
        ("[input]\nbar = true\n", "bar"),
        ("[skins]\nname = \"x\"\n", "skins"),
        ("[candidates]\npage_size = \"5\"\n", "page_size"),
        ("[candidates]\npage_size = 2\n", "page_size"),
        ("[candidates]\npage_size = 10\n", "page_size"),
        ("[candidates]\npage_size = -1\n", "page_size"),
        ("[appearance]\nfont_size_pt = 8\n", "font_size_pt"),
        ("[appearance]\nfont_size_pt = 25\n", "font_size_pt"),
        ("[appearance]\ntheme = \"blue\"\n", "theme"),
        ("[appearance]\ntheme = 1\n", "theme"),
        ("[input]\nfuzzy = [\"x-y\"]\n", "fuzzy"),
        ("[input]\nfuzzy = \"z-zh\"\n", "fuzzy"),
        ("[input]\nabbreviation = \"yes\"\n", "abbreviation"),
        ("[input]\ntraditional_hotkey = 1\n", "traditional_hotkey"),
        ("[dictionary]\nlearning = \"no\"\n", "learning"),
        ("schema = 2\n", "schema"),
        ("schema = 0\n", "schema"),
        ("schema = \"1\"\n", "schema"),
        ("input = 3\n", "input"),
    ];
    for (text, key) in cases {
        let e = expect_err(Config::parse(text), "E-14", &format!("E-14: {text:?}"));
        assert!(
            e.to_string().contains(key),
            "C-37: E-14 names the key {key:?}; got {:?}",
            e.to_string()
        );
    }
}

#[test]
fn e14_file_over_64_kib() {
    let mut text = String::from("schema = 1\n");
    while text.len() <= 64 * 1024 {
        text.push_str("# padding comment line to make the file larger than the limit\n");
    }
    expect_err(Config::parse(&text), "E-14", "E-14: file over 64 KiB");
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("config.toml");
    std::fs::write(&p, &text).unwrap();
    expect_err(load_config(&p), "E-14", "E-14: load_config of a file over 64 KiB");
}

#[test]
fn e13_toml_syntax_errors() {
    for text in [
        "schema = \n",
        "[input\n",
        "[candidates]\npage_size = = 3\n",
        "schema = 1\nschema = 1\n",
        "\"unterminated = 1\n",
    ] {
        expect_err(Config::parse(text), "E-13", &format!("E-13: {text:?}"));
    }
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("config.toml");
    std::fs::write(&p, "[input\n").unwrap();
    expect_err(load_config(&p), "E-13", "E-13: load_config of a syntax error");
}

#[test]
fn c37_load_config_missing_file_is_default() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("config.toml");
    assert_eq!(
        must(load_config(&p), "C-37: load_config of a missing file"),
        Config::default(),
        "C-37: a missing file returns Ok(Config::default())"
    );
    let p = dir.path().join("no-such-dir").join("config.toml");
    assert_eq!(
        must(load_config(&p), "C-37: load_config under a missing directory"),
        Config::default(),
        "C-37: a missing file (missing parent) returns Ok(Config::default())"
    );
}

#[test]
fn e13_load_config_not_utf8() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("config.toml");
    std::fs::write(&p, b"schema = 1\n[candidates]\npage_size = 5 # \xff\xfe bad bytes\n").unwrap();
    expect_err(load_config(&p), "E-13", "C-37/E-13: a config file that is not UTF-8");
}

#[test]
fn e13_load_config_unreadable() {
    // A directory at the config path exists but cannot be read as a file (on Windows and Linux).
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("config.toml");
    std::fs::create_dir(&p).unwrap();
    expect_err(
        load_config(&p),
        "E-13",
        "C-37/E-13: a config file that exists but cannot be read",
    );
}

fn config_strategy() -> impl Strategy<Value = String> {
    let fuzzy = prop::sample::subsequence(
        vec![
            "z-zh", "c-ch", "s-sh", "l-n", "f-h", "r-l", "an-ang", "en-eng", "in-ing", "ian-iang", "uan-uang",
        ],
        0..11,
    );
    (
        any::<bool>(),
        fuzzy,
        prop::option::of(any::<bool>()),
        prop::option::of(any::<bool>()),
        prop::option::of(3u8..=9),
        prop::option::of(any::<bool>()),
        prop::option::of(prop::sample::select(vec!["system", "light", "dark"])),
        prop::option::of(prop_oneof![Just(0u8), 9u8..=24]),
    )
        .prop_map(|(schema, fuzzy, abbr, hot, ps, learning, theme, font)| {
            let mut t = String::new();
            if schema {
                t.push_str("schema = 1\n");
            }
            t.push_str("[input]\n");
            t.push_str(&format!(
                "fuzzy = [{}]\n",
                fuzzy.iter().map(|f| format!("\"{f}\"")).collect::<Vec<_>>().join(", ")
            ));
            if let Some(a) = abbr {
                t.push_str(&format!("abbreviation = {a}\n"));
            }
            if let Some(h) = hot {
                t.push_str(&format!("traditional_hotkey = {h}\n"));
            }
            if let Some(p) = ps {
                t.push_str(&format!("[candidates]\npage_size = {p}\n"));
            }
            if let Some(l) = learning {
                t.push_str(&format!("[dictionary]\nlearning = {l}\n"));
            }
            t.push_str("[appearance]\n");
            if let Some(th) = theme {
                t.push_str(&format!("theme = \"{th}\"\n"));
            }
            if let Some(f) = font {
                t.push_str(&format!("font_size_pt = {f}\n"));
            }
            t
        })
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, .. ProptestConfig::default() })]

    /// C-37: parse(to_toml(c)) == c for every valid c.
    #[test]
    fn c37_round_trip(text in config_strategy()) {
        let c = must(Config::parse(&text), "valid config");
        let again = must(Config::parse(&c.to_toml()), "to_toml output parses");
        prop_assert!(again == c, "C-37: parse(to_toml(c)) == c for {:?}", text);
    }

    /// INV-09: Config::parse never panics.
    #[test]
    fn inv09_config_parse_total(text in ".{0,512}") {
        let _ = Config::parse(&text);
    }

    /// INV-09: Config::parse never panics on TOML-shaped input.
    #[test]
    fn inv09_config_parse_total_tomlish(lines in prop::collection::vec("(\\[[a-z]{0,12}\\]|[a-z_]{0,20} = ([0-9-]{0,12}|\"[a-z-]{0,10}\"|true|false|\\[[^\\]]{0,20}\\]))", 0..20)) {
        let _ = Config::parse(&lines.join("\n"));
    }

    /// INV-09: parse_state never panics.
    #[test]
    fn inv09_parse_state_total(text in ".{0,256}") {
        let _ = parse_state(&text);
    }
}

// ----------------------------------------------------------------------------- C-40 / E-15

#[test]
fn c40_state_round_trip() {
    for script in [Script::Simplified, Script::Traditional] {
        let s = UserState { script };
        let text = state_to_toml(&s);
        let back = must(parse_state(&text), "parse_state(state_to_toml)");
        assert_eq!(back, s, "C-40: parse_state(state_to_toml(s)) == s");
        let t: toml::Table = text.parse().expect("state_to_toml is TOML");
        assert_eq!(
            t.get("schema").and_then(|v| v.as_integer()),
            Some(1),
            "C-40: schema = 1"
        );
        let want = if script == Script::Simplified {
            "simplified"
        } else {
            "traditional"
        };
        assert_eq!(
            t.get("script").and_then(|v| v.as_str()),
            Some(want),
            "C-40: script value"
        );
    }
}

#[test]
fn c40_state_fixture() {
    let text = std::fs::read_to_string(fixture("state_traditional.toml")).unwrap();
    assert_eq!(must(parse_state(&text), "parse_state").script, Script::Traditional);
    assert_eq!(
        must(parse_state("schema = 1\nscript = \"simplified\"\n"), "parse_state").script,
        Script::Simplified
    );
}

#[test]
fn e15_invalid_state() {
    let fixture_text = std::fs::read_to_string(fixture("state_invalid.toml")).unwrap();
    for text in [
        fixture_text.as_str(),
        "schema = 2\nscript = \"simplified\"\n",
        "schema = 1\nscript = 1\n",
        "script = [\n",
        "\u{0}\u{1}garbage",
        "schema = 1\nscript = \"Traditional \"\n",
    ] {
        expect_err(parse_state(text), "E-15", &format!("E-15: {text:?}"));
    }
}
