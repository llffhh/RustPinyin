//! Acceptance tests: syllable inventory and syllable graph.
//! Covers C-01, C-02, C-03, C-04, C-05, C-06. Portable.

use std::collections::HashSet;

use proptest::prelude::*;
use rpy_acceptance::*;
use rpy_engine::{FuzzyPair, Initial, Syllable, SyllableEdge, SyllablePattern, syllable_graph};

/// Syllables that every standard toneless Hanyu Pinyin table contains (C-01).
const CORE_SYLLABLES: &str = "a o e ai ei ao ou an en ang eng er \
ba bo bai bei bao ban ben bang beng bi bie biao bian bin bing bu \
pa po pai pei pao pou pan pen pang peng pi pie piao pian pin ping pu \
ma mo me mai mei mao mou man men mang meng mi mie miao miu mian min ming mu \
fa fo fei fou fan fen fang feng fu \
da de dai dei dao dou dan dang deng di die diao diu dian ding dong du duo dui duan dun \
ta te tai tao tou tan tang teng ti tie tiao tian ting tong tu tuo tui tuan tun \
na ne nai nei nao nou nan nen nang neng ni nie niao niu nian nin niang ning nong nu nuo nuan nv nve \
la le lai lei lao lou lan lang leng li lia lie liao liu lian lin liang ling long lu luo luan lun lv lve \
ga ge gai gei gao gou gan gen gang geng gong gu gua guo guai gui guan gun guang \
ka ke kai kao kou kan ken kang keng kong ku kua kuo kuai kui kuan kun kuang \
ha he hai hei hao hou han hen hang heng hong hu hua huo huai hui huan hun huang \
ji jia jie jiao jiu jian jin jiang jing jiong ju jue juan jun \
qi qia qie qiao qiu qian qin qiang qing qiong qu que quan qun \
xi xia xie xiao xiu xian xin xiang xing xiong xu xue xuan xun \
zhi zha zhe zhai zhao zhou zhan zhen zhang zheng zhong zhu zhua zhuo zhuai zhui zhuan zhun zhuang \
chi cha che chai chao chou chan chen chang cheng chong chu chuo chuai chui chuan chun chuang \
shi sha she shai shao shou shan shen shang sheng shu shua shuo shuai shui shuan shun shuang \
ri re rao rou ran ren rang reng rong ru ruo rui ruan run \
zi za ze zai zei zao zou zan zen zang zeng zong zu zuo zui zuan zun \
ci ca ce cai cao cou can cen cang ceng cong cu cuo cui cuan cun \
si sa se sai sao sou san sen sang seng song su suo sui suan sun \
ya yo ye yao you yan yin yang ying yong yi yu yue yuan yun \
wa wo wai wei wan wen wang weng wu";

fn all_strs() -> HashSet<&'static str> {
    Syllable::all().iter().map(|s| s.as_str()).collect()
}

fn anyof_contains(e: &SyllableEdge, s: &str) -> bool {
    matches!(&e.pattern, SyllablePattern::AnyOf(v) if v.contains(&syl(s)))
}

fn anyof_strs(e: &SyllableEdge) -> Option<HashSet<&'static str>> {
    match &e.pattern {
        SyllablePattern::AnyOf(v) => Some(v.iter().map(|s| s.as_str()).collect()),
        SyllablePattern::Initial(_) => None,
    }
}

fn is_initial(e: &SyllableEdge, want: Initial) -> bool {
    matches!(&e.pattern, SyllablePattern::Initial(i) if *i == want)
}

fn edges_at(g: &[SyllableEdge], start: usize, end: usize) -> Vec<&SyllableEdge> {
    g.iter().filter(|e| e.start == start && e.end == end).collect()
}

// ----------------------------------------------------------------------------- C-01

#[test]
fn c01_inventory_contains_every_core_syllable_and_er() {
    let all = all_strs();
    for s in CORE_SYLLABLES.split_whitespace() {
        assert!(all.contains(s), "C-01: Syllable::all() is missing {s:?}");
    }
}

#[test]
fn c01_inventory_excludes_interjections() {
    let all = all_strs();
    for s in ["m", "n", "ng", "hm", "hng", "ê", "ea"] {
        assert!(!all.contains(s), "C-01: {s:?} must not be in the inventory");
        assert!(Syllable::parse(s).is_none(), "C-01: parse({s:?}) must be None");
    }
}

#[test]
fn c01_inventory_is_unique_lowercase_and_round_trips() {
    let all = Syllable::all();
    let mut seen = HashSet::new();
    for s in all {
        let text = s.as_str();
        assert!(seen.insert(text), "C-01: duplicate syllable {text:?}");
        assert!(
            !text.is_empty() && text.chars().all(|c| c.is_ascii_lowercase()),
            "C-01: bad spelling {text:?}"
        );
        assert_eq!(
            Syllable::parse(text),
            Some(*s),
            "C-01: parse(as_str) must round-trip for {text:?}"
        );
    }
}

#[test]
fn c01_u_umlaut_spelling_rules() {
    for s in [
        "lv", "lve", "nv", "nve", "ju", "jue", "qu", "que", "xu", "xue", "yu", "yue",
    ] {
        assert!(Syllable::parse(s).is_some(), "C-01: {s:?} must parse");
    }
    for s in ["jv", "qv", "xv", "yv", "jve", "lü", "nü", "lüe"] {
        assert!(Syllable::parse(s).is_none(), "C-01: {s:?} must not parse");
    }
    assert_eq!(
        Syllable::parse("lue"),
        Syllable::parse("lve"),
        "C-01: lue is another spelling of lve"
    );
    assert_eq!(
        Syllable::parse("nue"),
        Syllable::parse("nve"),
        "C-01: nue is another spelling of nve"
    );
    assert_eq!(syl("lue").as_str(), "lve", "C-01: the canonical spelling is lve");
}

#[test]
fn c01_parse_rejects_uppercase_tones_and_junk() {
    for s in [
        "", "Ni", "NI", "ni3", "ni ", " ni", "nǐ", "xyz", "zhang1", "'", "ni'hao",
    ] {
        assert!(Syllable::parse(s).is_none(), "C-01: parse({s:?}) must be None");
    }
}

#[test]
fn c01_initials() {
    let cases: &[(&str, Initial)] = &[
        ("ba", Initial::B),
        ("pa", Initial::P),
        ("ma", Initial::M),
        ("fa", Initial::F),
        ("da", Initial::D),
        ("ta", Initial::T),
        ("na", Initial::N),
        ("la", Initial::L),
        ("ga", Initial::G),
        ("ka", Initial::K),
        ("ha", Initial::H),
        ("ji", Initial::J),
        ("qi", Initial::Q),
        ("xi", Initial::X),
        ("zhang", Initial::Zh),
        ("chi", Initial::Ch),
        ("shi", Initial::Sh),
        ("ri", Initial::R),
        ("zi", Initial::Z),
        ("ci", Initial::C),
        ("si", Initial::S),
        ("yi", Initial::Y),
        ("wu", Initial::W),
        ("an", Initial::Zero),
        ("er", Initial::Zero),
        ("a", Initial::Zero),
    ];
    for (s, i) in cases {
        assert_eq!(syl(s).initial(), *i, "C-01: initial of {s:?}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, .. ProptestConfig::default() })]

    /// C-01: parse accepts exactly the inventory plus lue/nue.
    #[test]
    fn c01_parse_accepts_only_inventory(s in "[a-z]{1,7}|.{0,8}") {
        if let Some(x) = Syllable::parse(&s) {
            prop_assert!(x.as_str() == s || s == "lue" || s == "nue", "C-01: parse({:?}) gave {:?}", s, x.as_str());
            prop_assert!(Syllable::all().contains(&x));
        }
    }
}

// ----------------------------------------------------------------------------- C-02

#[test]
fn c02_every_syllable_span_has_an_exact_edge() {
    let g = syllable_graph("xian", &[], false);
    let e = edges_at(&g, 0, 4);
    assert!(
        e.iter().any(|e| anyof_contains(e, "xian") && !e.fuzzy && !e.partial),
        "C-02: xian 0..4"
    );
    let e = edges_at(&g, 0, 2);
    assert!(
        e.iter().any(|e| anyof_contains(e, "xi") && !e.fuzzy && !e.partial),
        "C-02: xi 0..2"
    );
    let e = edges_at(&g, 2, 4);
    assert!(
        e.iter().any(|e| anyof_contains(e, "an") && !e.fuzzy && !e.partial),
        "C-02: an 2..4"
    );
    let e = edges_at(&g, 2, 3);
    assert!(
        e.iter().any(|e| anyof_contains(e, "a") && !e.fuzzy && !e.partial),
        "C-02: a 2..3"
    );
}

#[test]
fn c02_exact_edge_holds_exactly_that_syllable() {
    let g = syllable_graph("xian", &[], false);
    let e = edges_at(&g, 0, 4);
    let exact: Vec<_> = e.iter().filter(|e| !e.partial).collect();
    assert_eq!(exact.len(), 1, "C-02: one non-partial edge for 0..4");
    assert_eq!(
        anyof_strs(exact[0]),
        Some(HashSet::from(["xian"])),
        "C-02: AnyOf([xian]) with no fuzzy pairs"
    );
}

#[test]
fn c02_no_initial_edges_without_abbreviation() {
    let g = syllable_graph("xian", &[], false);
    assert!(
        g.iter().all(|e| matches!(e.pattern, SyllablePattern::AnyOf(_))),
        "C-02: no Initial edges when abbreviation is false"
    );
    // `n` is excluded from the inventory, so 3..4 has no exact (non-partial) edge.
    assert!(
        edges_at(&g, 3, 4).iter().all(|e| e.partial),
        "C-02: n is not a syllable"
    );
}

#[test]
fn c02_initial_edges_with_abbreviation() {
    let g = syllable_graph("bj", &[], true);
    assert!(
        edges_at(&g, 0, 1).iter().any(|e| is_initial(e, Initial::B)),
        "C-02: Initial(B) 0..1"
    );
    assert!(
        edges_at(&g, 1, 2).iter().any(|e| is_initial(e, Initial::J)),
        "C-02: Initial(J) 1..2"
    );

    let g = syllable_graph("zhsh", &[], true);
    assert!(
        edges_at(&g, 0, 2).iter().any(|e| is_initial(e, Initial::Zh)),
        "C-02: Initial(Zh)"
    );
    assert!(
        edges_at(&g, 2, 4).iter().any(|e| is_initial(e, Initial::Sh)),
        "C-02: Initial(Sh)"
    );
    assert!(
        edges_at(&g, 0, 1).iter().any(|e| is_initial(e, Initial::Z)),
        "C-02: Initial(Z) for the single letter"
    );

    let g = syllable_graph("chi", &[], true);
    assert!(
        edges_at(&g, 0, 2).iter().any(|e| is_initial(e, Initial::Ch)),
        "C-02: Initial(Ch)"
    );
    assert!(
        edges_at(&g, 0, 3).iter().any(|e| anyof_contains(e, "chi")),
        "C-02: chi still has its exact edge"
    );

    let g = syllable_graph("xian", &[], true);
    assert!(
        edges_at(&g, 3, 4).iter().any(|e| is_initial(e, Initial::N)),
        "C-02: n is an initial"
    );
    assert!(
        edges_at(&g, 0, 1).iter().any(|e| is_initial(e, Initial::X)),
        "C-02: Initial(X)"
    );
}

#[test]
fn c02_vowels_are_not_initials() {
    let g = syllable_graph("aeiouv", &[], true);
    assert!(
        g.iter().all(|e| !matches!(e.pattern, SyllablePattern::Initial(_))),
        "C-02: only bpmfdtnlgkhjqxrzcsyw, zh, ch, sh are initials"
    );
}

// ----------------------------------------------------------------------------- C-03

#[test]
fn c03_partial_last_syllable() {
    let g = syllable_graph("zhon", &[], false);
    let partial: Vec<_> = edges_at(&g, 0, 4).into_iter().filter(|e| e.partial).collect();
    assert_eq!(partial.len(), 1, "C-03: one partial edge for zhon");
    let got = anyof_strs(partial[0]).expect("C-03: partial edge is AnyOf");
    let want: HashSet<&str> = all_strs().into_iter().filter(|s| s.starts_with("zhon")).collect();
    assert!(got.contains("zhong"), "C-03: zhon gives zhong");
    assert_eq!(got, want, "C-03: AnyOf holds every syllable starting with the prefix");
}

#[test]
fn c03_partial_edge_reaches_the_end() {
    let g = syllable_graph("nihaoxia", &[], false);
    // "xia" is a syllable, so no partial edge from 5; "xi" is a syllable too.
    assert!(
        edges_at(&g, 5, 8)
            .iter()
            .any(|e| anyof_contains(e, "xia") && !e.partial)
    );
    let g = syllable_graph("nihaoxian", &[], false);
    assert!(
        edges_at(&g, 5, 9)
            .iter()
            .any(|e| anyof_contains(e, "xian") && !e.partial)
    );
    let g = syllable_graph("nihaoqio", &[], false);
    let p: Vec<_> = g.iter().filter(|e| e.partial).collect();
    assert!(!p.is_empty(), "C-03: qio is a proper prefix of qiong");
    for e in p {
        assert_eq!(e.end, 8, "C-03: partial edges end at the end of the input");
        let strs = anyof_strs(e).expect("AnyOf");
        let prefix = "nihaoqio"[e.start..].to_string();
        assert!(
            strs.iter().all(|s| s.starts_with(&prefix) && s.len() > prefix.len()),
            "C-03: {prefix} -> {strs:?}"
        );
    }
}

#[test]
fn c03_no_partial_edge_for_complete_syllables_or_non_prefixes() {
    let g = syllable_graph("zhong", &[], false);
    assert!(
        edges_at(&g, 0, 5).iter().all(|e| !e.partial),
        "C-03: zhong is itself a syllable"
    );
    let g = syllable_graph("niv", &[], false);
    assert!(
        g.iter().filter(|e| e.start == 2).all(|e| !e.partial),
        "C-03: v is not a prefix of any syllable"
    );
}

// ----------------------------------------------------------------------------- C-04

#[test]
fn c04_separator_is_a_forced_boundary() {
    let g = syllable_graph("xi'an", &[], false);
    for e in &g {
        assert!(
            !(e.start <= 2 && e.end > 2),
            "C-04: no edge may span the ' at 2: {}..{}",
            e.start,
            e.end
        );
    }
    assert!(
        edges_at(&g, 0, 2).iter().any(|e| anyof_contains(e, "xi")),
        "C-04: xi before '"
    );
    assert!(
        edges_at(&g, 3, 5).iter().any(|e| anyof_contains(e, "an")),
        "C-04: an after '"
    );
    assert!(!g.iter().any(|e| anyof_contains(e, "xian")), "C-04: no xian edge");
}

#[test]
fn c04_leading_and_repeated_separators_are_ignored() {
    let g = syllable_graph("'ni''hao", &[], false);
    assert!(
        edges_at(&g, 1, 3).iter().any(|e| anyof_contains(e, "ni")),
        "C-04: leading ' accepted"
    );
    assert!(
        edges_at(&g, 5, 8).iter().any(|e| anyof_contains(e, "hao")),
        "C-04: repeated ' accepted"
    );
    for e in &g {
        for apos in [0usize, 3, 4] {
            assert!(
                !(e.start <= apos && e.end > apos),
                "C-04: no edge spans a ' ({}..{})",
                e.start,
                e.end
            );
        }
    }
}

#[test]
fn c04_separator_stays_in_inline_text() {
    let mut e = fixture_engine();
    type_str(&mut e, "xi'an");
    assert_eq!(e.view().inline_text, "xi'an", "C-04: ' stays in inline_text");
    let mut e = fixture_engine();
    type_str(&mut e, "ni''hao");
    assert_eq!(e.view().inline_text, "ni''hao", "C-04: each ' stays in inline_text");
}

// ----------------------------------------------------------------------------- C-05

fn fuzzy_edge(input: &str, pair: FuzzyPair) -> HashSet<&'static str> {
    let g = syllable_graph(input, &[pair], false);
    let e: Vec<_> = edges_at(&g, 0, input.len())
        .into_iter()
        .filter(|e| !e.partial)
        .collect();
    assert_eq!(e.len(), 1, "C-05: one edge for the span {input:?}");
    anyof_strs(e[0]).expect("AnyOf")
}

#[test]
fn c05_initial_pairs_both_directions() {
    let cases: &[(&str, FuzzyPair, &str)] = &[
        ("zi", FuzzyPair::ZZh, "zhi"),
        ("zhi", FuzzyPair::ZZh, "zi"),
        ("ci", FuzzyPair::CCh, "chi"),
        ("chi", FuzzyPair::CCh, "ci"),
        ("si", FuzzyPair::SSh, "shi"),
        ("shi", FuzzyPair::SSh, "si"),
        ("lan", FuzzyPair::LN, "nan"),
        ("nan", FuzzyPair::LN, "lan"),
        ("fan", FuzzyPair::FH, "han"),
        ("han", FuzzyPair::FH, "fan"),
        ("ri", FuzzyPair::RL, "li"),
        ("lu", FuzzyPair::RL, "ru"),
    ];
    for (input, pair, other) in cases {
        let got = fuzzy_edge(input, *pair);
        assert!(
            got.contains(input) && got.contains(other),
            "C-05: {input} with {pair:?} must also match {other}: {got:?}"
        );
        let g = syllable_graph(input, &[*pair], false);
        assert!(
            edges_at(&g, 0, input.len()).iter().any(|e| !e.partial && e.fuzzy),
            "C-05: fuzzy=true"
        );
    }
}

#[test]
fn c05_final_pairs_both_directions() {
    let cases: &[(&str, FuzzyPair, &str)] = &[
        ("shan", FuzzyPair::AnAng, "shang"),
        ("shang", FuzzyPair::AnAng, "shan"),
        ("chen", FuzzyPair::EnEng, "cheng"),
        ("cheng", FuzzyPair::EnEng, "chen"),
        ("lin", FuzzyPair::InIng, "ling"),
        ("ling", FuzzyPair::InIng, "lin"),
        ("xian", FuzzyPair::IanIang, "xiang"),
        ("xiang", FuzzyPair::IanIang, "xian"),
        ("guan", FuzzyPair::UanUang, "guang"),
        ("guang", FuzzyPair::UanUang, "guan"),
    ];
    for (input, pair, other) in cases {
        let got = fuzzy_edge(input, *pair);
        assert!(
            got.contains(input) && got.contains(other),
            "C-05: {input} with {pair:?} must also match {other}: {got:?}"
        );
    }
}

#[test]
fn c05_no_fuzzy_without_pair_and_only_inventory_results() {
    let g = syllable_graph("zi", &[], false);
    let e: Vec<_> = edges_at(&g, 0, 2).into_iter().filter(|e| !e.partial).collect();
    assert_eq!(
        anyof_strs(e[0]),
        Some(HashSet::from(["zi"])),
        "C-05: no extra syllable without the pair"
    );
    assert!(!e[0].fuzzy, "C-05: fuzzy=false without the pair");

    // zhua -> zua is not in the inventory, so nothing joins and fuzzy stays false.
    let g = syllable_graph("zhua", &[FuzzyPair::ZZh], false);
    let e: Vec<_> = edges_at(&g, 0, 4).into_iter().filter(|e| !e.partial).collect();
    assert_eq!(e.len(), 1);
    assert_eq!(
        anyof_strs(e[0]),
        Some(HashSet::from(["zhua"])),
        "C-05: only results in the inventory join"
    );
    assert!(!e[0].fuzzy, "C-05: fuzzy=false when nothing joins");

    // Every syllable in any fuzzy edge is in the inventory.
    let all = all_strs();
    let pairs = [
        FuzzyPair::ZZh,
        FuzzyPair::CCh,
        FuzzyPair::SSh,
        FuzzyPair::LN,
        FuzzyPair::FH,
        FuzzyPair::RL,
        FuzzyPair::AnAng,
        FuzzyPair::EnEng,
        FuzzyPair::InIng,
        FuzzyPair::IanIang,
        FuzzyPair::UanUang,
    ];
    let g = syllable_graph("zhuangshuanglianrenfenghuanglinzicisi", &pairs, false);
    for e in &g {
        if let Some(s) = anyof_strs(e) {
            assert!(s.is_subset(&all), "C-05: {s:?} must be in the inventory");
        }
    }
}

// ----------------------------------------------------------------------------- C-06

#[test]
fn c06_non_pinyin_chars_produce_no_edges() {
    let input = "ni1HAO hao";
    let g = syllable_graph(input, &[], true);
    for e in &g {
        for (i, c) in input.char_indices() {
            if !(c.is_ascii_lowercase() || c == '\'') {
                assert!(
                    !(e.start <= i && e.end > i),
                    "C-06: edge {}..{} covers {c:?}",
                    e.start,
                    e.end
                );
            }
        }
    }
    assert!(
        edges_at(&g, 0, 2).iter().any(|e| anyof_contains(e, "ni")),
        "C-06: ni still has an edge"
    );
    assert!(
        edges_at(&g, 7, 10).iter().any(|e| anyof_contains(e, "hao")),
        "C-06: hao still has an edge"
    );
}

#[test]
fn c06_accepts_64_chars() {
    let input = "zhuang".repeat(10) + "zhua";
    assert_eq!(input.len(), 64);
    let g = syllable_graph(&input, &[], true);
    assert!(g.iter().any(|e| e.end == 64), "C-06: 64-char input is accepted");
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 512, failure_persistence: None, .. ProptestConfig::default() })]

    /// C-06: never panics, edges sorted by (start, end), inside the input.
    #[test]
    fn c06_graph_bounds_ascii(input in "[a-z']{0,64}", abbr in any::<bool>(), nf in 0usize..11) {
        let pairs = [FuzzyPair::ZZh, FuzzyPair::CCh, FuzzyPair::SSh, FuzzyPair::LN, FuzzyPair::FH, FuzzyPair::RL,
                     FuzzyPair::AnAng, FuzzyPair::EnEng, FuzzyPair::InIng, FuzzyPair::IanIang, FuzzyPair::UanUang];
        let g = syllable_graph(&input, &pairs[..nf], abbr);
        for w in g.windows(2) {
            prop_assert!((w[0].start, w[0].end) <= (w[1].start, w[1].end), "C-06: edges sorted by (start, end)");
        }
        for e in &g {
            prop_assert!(e.start < e.end && e.end <= input.len(), "C-06: edge inside the input");
            prop_assert!(!input[e.start..e.end].contains('\''), "C-04: no edge spans a separator");
        }
    }

    /// C-06: never panics on arbitrary text up to 64 chars.
    #[test]
    fn c06_graph_never_panics(input in ".{0,64}", abbr in any::<bool>()) {
        let _ = syllable_graph(&input, &[FuzzyPair::ZZh, FuzzyPair::AnAng], abbr);
    }
}
