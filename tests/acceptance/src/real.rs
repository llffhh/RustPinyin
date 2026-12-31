//! Helpers for the real-data acceptance tests (design.md B.7, revision 5): the compiled data named by
//! `RPY_SYSTEM_LEXICON`, `RPY_S2T_CONVERTER` and `RPY_T2S_CONVERTER`, and the pinned sources vendored in
//! `data/sources/` (B.1a). A missing variable fails the test that needs it.
//!
//! Written by the Phase 1.5 Reviewer. Read-only for the Coder.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use rpy_dict::{CompiledConverter, CompiledLexicon};
use rpy_engine::{LexEntry, LexiconSource, Syllable, SyllablePattern};

use crate::{must, workspace_root};

/// The path in environment variable `var`. Panics when it is not set or the file does not exist.
#[track_caller]
pub fn env_path(var: &str, clause: &str) -> PathBuf {
    match std::env::var_os(var) {
        Some(p) => {
            let p = PathBuf::from(p);
            assert!(
                p.is_file(),
                "{clause}: {var} names {}, which is not a file (design.md B.7)",
                p.display()
            );
            p
        }
        None => panic!("{clause}: {var} is not set; this test needs the real compiled data (design.md B.7)"),
    }
}

#[track_caller]
pub fn open_system(clause: &str) -> CompiledLexicon {
    must(
        CompiledLexicon::open(&env_path("RPY_SYSTEM_LEXICON", clause)),
        "open RPY_SYSTEM_LEXICON",
    )
}

#[track_caller]
pub fn open_s2t(clause: &str) -> CompiledConverter {
    must(
        CompiledConverter::open(&env_path("RPY_S2T_CONVERTER", clause)),
        "open RPY_S2T_CONVERTER",
    )
}

#[track_caller]
pub fn open_t2s(clause: &str) -> CompiledConverter {
    must(
        CompiledConverter::open(&env_path("RPY_T2S_CONVERTER", clause)),
        "open RPY_T2S_CONVERTER",
    )
}

/// A vendored source file, `data/sources/<rel>` (B.1a).
pub fn vendored(rel: &str) -> PathBuf {
    workspace_root().join("data").join("sources").join(rel)
}

fn exact(prefix: &[Syllable]) -> Vec<SyllablePattern> {
    prefix.iter().map(|s| SyllablePattern::AnyOf(vec![*s])).collect()
}

fn children(lex: &dyn LexiconSource, prefix: &[Syllable], cand: &[Syllable], out: &mut Vec<Syllable>) {
    let mut p = exact(prefix);
    p.push(SyllablePattern::AnyOf(cand.to_vec()));
    if !lex.has_prefix(&p) {
        return;
    }
    if cand.len() == 1 {
        out.push(cand[0]);
        return;
    }
    let (a, b) = cand.split_at(cand.len() / 2);
    children(lex, prefix, a, out);
    children(lex, prefix, b, out);
}

fn walk(lex: &dyn LexiconSource, prefix: &mut Vec<Syllable>, out: &mut Vec<LexEntry>) {
    if !prefix.is_empty() {
        let mut v = Vec::new();
        lex.lookup(&exact(prefix), &mut v);
        assert!(
            v.len() < 10_000,
            "real-data helper: {} entries for one reading reach the C-23 lookup bound; the enumeration would be cut",
            v.len()
        );
        out.extend(v.into_iter().filter(|e| e.syllables == *prefix));
    }
    if prefix.len() >= 64 {
        return;
    }
    let mut next = Vec::new();
    children(lex, prefix, Syllable::all(), &mut next);
    for s in next {
        prefix.push(s);
        walk(lex, prefix, out);
        prefix.pop();
    }
}

/// Every entry of a lexicon, found through the A.2 `lookup` and `has_prefix` rules (exact syllables, one reading at a
/// time). The caller checks the count against `len()`.
pub fn all_entries(lex: &dyn LexiconSource) -> Vec<LexEntry> {
    let mut out = Vec::new();
    walk(lex, &mut Vec::new(), &mut out);
    out
}

/// The C-97 Taiwan table: the one-to-one table shipped in 0.1.1 (`rpy-dictc` at tag v0.1.1), plus the six rows of
/// revision 5 (覈→核, 糉→粽, 脣→唇, 癡→痴, 皁→皂, 竈→灶).
pub const TAIWAN_TABLE: &[(char, char)] = &[
    ('喫', '吃'),
    ('爲', '為'),
    ('羣', '群'),
    ('啓', '啟'),
    ('峯', '峰'),
    ('綫', '線'),
    ('衞', '衛'),
    ('裏', '裡'),
    ('衆', '眾'),
    ('着', '著'),
    ('牀', '床'),
    ('祕', '秘'),
    ('眞', '真'),
    ('麪', '麵'),
    ('歎', '嘆'),
    ('畧', '略'),
    ('敍', '敘'),
    ('敎', '教'),
    ('靑', '青'),
    ('纔', '才'),
    ('溼', '濕'),
    ('硏', '研'),
    ('絶', '絕'),
    ('鷄', '雞'),
    ('舘', '館'),
    ('窓', '窗'),
    ('氷', '冰'),
    ('册', '冊'),
    ('説', '說'),
    ('閲', '閱'),
    ('脱', '脫'),
    ('悦', '悅'),
    ('税', '稅'),
    ('鋭', '銳'),
    ('兑', '兌'),
    ('恒', '恆'),
    ('却', '卻'),
    ('卽', '即'),
    ('旣', '既'),
    ('槪', '概'),
    ('値', '值'),
    ('飜', '翻'),
    ('鑒', '鑑'),
    ('粧', '妝'),
    ('户', '戶'),
    ('温', '溫'),
    ('强', '強'),
    ('猪', '豬'),
    ('猫', '貓'),
    ('脚', '腳'),
    // revision 5
    ('覈', '核'),
    ('糉', '粽'),
    ('脣', '唇'),
    ('癡', '痴'),
    ('皁', '皂'),
    ('竈', '灶'),
];

/// Applies the C-97 Taiwan table.
pub fn taiwan(s: &str) -> String {
    s.chars()
        .map(|c| TAIWAN_TABLE.iter().find(|(k, _)| *k == c).map(|(_, v)| *v).unwrap_or(c))
        .collect()
}

/// The pinned essay (`rime-essay/essay.txt`): word → weight, keeping the highest weight of a repeated word.
pub fn essay() -> HashMap<String, u32> {
    let path = vendored("rime-essay/essay.txt");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let mut out: HashMap<String, u32> = HashMap::new();
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut cols = line.split('\t');
        let (Some(w), Some(c)) = (cols.next(), cols.next()) else {
            continue;
        };
        let Ok(c) = c.trim().parse::<u32>() else {
            continue;
        };
        let slot = out.entry(w.to_string()).or_insert(0);
        *slot = (*slot).max(c);
    }
    out
}

/// The `n` multi-character essay words with the highest weights (ties by code-point order), as in the essay.
pub fn top_multichar_essay_words(essay: &HashMap<String, u32>, n: usize) -> Vec<(String, u32)> {
    let mut v: Vec<(String, u32)> = essay
        .iter()
        .filter(|(w, _)| w.chars().count() > 1)
        .map(|(w, c)| (w.clone(), *c))
        .collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    v.truncate(n);
    v
}

/// The pinned Rime dict (`rime-luna-pinyin/luna_pinyin.dict.yaml`): text → readings, for lines whose syllables are
/// all in the C-01 inventory (C-28 note, revision 4).
pub fn dict_readings() -> BTreeMap<String, Vec<Vec<Syllable>>> {
    let path = vendored("rime-luna-pinyin/luna_pinyin.dict.yaml");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let mut body = false;
    let mut out: BTreeMap<String, Vec<Vec<Syllable>>> = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        if !body {
            body = line == "...";
            continue;
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut cols = line.split('\t');
        let (Some(t), Some(code)) = (cols.next(), cols.next()) else {
            continue;
        };
        let syl: Option<Vec<Syllable>> = code.split_whitespace().map(Syllable::parse).collect();
        if let Some(syl) = syl
            && !syl.is_empty()
        {
            let v = out.entry(t.to_string()).or_default();
            if !v.contains(&syl) {
                v.push(syl);
            }
        }
    }
    out
}

/// The rows of the vendored OpenCC `t2s` character table (`opencc/TSCharacters.txt`): key → values.
pub fn ts_char_rows() -> HashMap<char, Vec<char>> {
    let path = vendored("opencc/TSCharacters.txt");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let mut out = HashMap::new();
    for line in text.lines() {
        if line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('\t') else {
            continue;
        };
        let Some(k) = k.chars().next() else {
            continue;
        };
        out.insert(k, v.split(' ').filter_map(|s| s.chars().next()).collect());
    }
    out
}

/// C-94 step 1 on its own: in a word with one syllable per char, each 著 not read `zhu` becomes 着.
pub fn zhe_by_reading(text: &str, syllables: &[Syllable]) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() != syllables.len() {
        return text.to_string();
    }
    chars
        .iter()
        .zip(syllables)
        .map(|(c, s)| if *c == '著' && s.as_str() != "zhu" { '着' } else { *c })
        .collect()
}
