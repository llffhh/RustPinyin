//! `rpy-dictc` — build tool that turns upstream data into `.rpylex` and `.rpyconv` (design.md C-28).
//!
//! Exit codes: 0 success; 1 a data or I/O error (E-30 for a malformed line, with its 1-based number,
//! or E-03 for a missing input file); 2 a usage error. No output file is left behind on failure.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use rpy_dict::{DataKind, LexiconMeta, compile_converter, compile_lexicon};
use rpy_engine::{LexEntry, Syllable};

const RIME_DEFAULT_SOURCE: &str = "rime-luna-pinyin + rime-essay (unpinned)";
const OPENCC_DEFAULT_SOURCE: &str = "OpenCC (unpinned)";

/// Why a run failed. Usage errors exit 2, data errors exit 1.
#[derive(Debug)]
enum Failure {
    Usage(String),
    Data(String),
}

type Flags = HashMap<String, String>;

fn usage(msg: impl Into<String>) -> Failure {
    Failure::Usage(msg.into())
}

/// Parses `--flag value` pairs. Only the listed flags are accepted, each once.
fn parse_flags(args: &[String], allowed: &[&str]) -> Result<Flags, Failure> {
    let mut flags = Flags::new();
    let mut i = 0;
    while i < args.len() {
        let name = args[i].as_str();
        if !allowed.contains(&name) {
            return Err(usage(format!("unknown argument {name:?}")));
        }
        let Some(value) = args.get(i + 1) else {
            return Err(usage(format!("{name} needs a value")));
        };
        if value.is_empty() {
            return Err(usage(format!("{name} must not be empty")));
        }
        if flags.insert(name.to_string(), value.clone()).is_some() {
            return Err(usage(format!("{name} given twice")));
        }
        i += 2;
    }
    Ok(flags)
}

fn required<'a>(flags: &'a Flags, name: &str) -> Result<&'a str, Failure> {
    flags
        .get(name)
        .map(String::as_str)
        .ok_or_else(|| usage(format!("missing {name}")))
}

/// E-03: a missing or unreadable input file.
fn read_input(path: &str) -> Result<String, Failure> {
    std::fs::read_to_string(path)
        .map_err(|e| Failure::Data(format!("E-03 cannot read {path}: {e}")))
}

/// E-30: a malformed upstream line, with its 1-based number.
fn bad_line(file: &str, line: usize, detail: &str) -> Failure {
    Failure::Data(format!("E-30 {file} line {line}: {detail}"))
}

/// Writes the output atomically: a unique temporary file, renamed on success, cleaned up on error.
fn write_output(path: &Path, bytes: &[u8]) -> Result<(), Failure> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("output");
    let tmp: PathBuf = path.with_file_name(format!("{name}.{}.rpy-tmp", std::process::id()));
    if let Err(e) = std::fs::write(&tmp, bytes) {
        let _ = std::fs::remove_file(&tmp);
        return Err(Failure::Data(format!(
            "E-03 cannot write {}: {e}",
            tmp.display()
        )));
    }
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        Failure::Data(format!("E-03 cannot write {}: {e}", path.display()))
    })
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(message) => {
            println!("{message}");
            ExitCode::from(0)
        }
        Err(Failure::Usage(msg)) => {
            eprintln!("usage error: {msg}");
            eprintln!(
                "usage: rpy-dictc rime --dict <file> --essay <file> --out <file> [--source <text>]"
            );
            eprintln!(
                "       rpy-dictc opencc --phrases <file> --chars <file> --out <file> [--source <text>]"
            );
            ExitCode::from(2)
        }
        Err(Failure::Data(msg)) => {
            eprintln!("{msg}");
            ExitCode::from(1)
        }
    }
}

fn run(args: &[String]) -> Result<String, Failure> {
    match args.first().map(String::as_str) {
        Some("rime") => {
            let flags = parse_flags(&args[1..], &["--dict", "--essay", "--out", "--source"])?;
            let dict = required(&flags, "--dict")?;
            let essay = required(&flags, "--essay")?;
            let out = required(&flags, "--out")?;
            let source = flags
                .get("--source")
                .map_or(RIME_DEFAULT_SOURCE, String::as_str);
            build_rime(dict, essay, Path::new(out), source)
        }
        Some("opencc") => {
            let flags = parse_flags(&args[1..], &["--phrases", "--chars", "--out", "--source"])?;
            let phrases = required(&flags, "--phrases")?;
            let chars = required(&flags, "--chars")?;
            let out = required(&flags, "--out")?;
            let source = flags
                .get("--source")
                .map_or(OPENCC_DEFAULT_SOURCE, String::as_str);
            build_opencc(phrases, chars, Path::new(out), source)
        }
        Some(other) => Err(usage(format!("unknown subcommand {other:?}"))),
        None => Err(usage("no subcommand")),
    }
}

/// One word/reading pair from the Rime dictionary.
struct DictPair {
    text: String,
    syllables: Vec<Syllable>,
    weight: u32,
}

/// Parses the Rime dictionary body: the header ends at the first `...` line (C-28).
/// Returns the pairs and the number of well-formed lines skipped because a syllable is outside the C-01
/// inventory (for example `eh`, which upstream uses for a Zhuyin symbol). Structural errors are E-30.
fn parse_rime_dict(file: &str, text: &str) -> Result<(Vec<DictPair>, usize), Failure> {
    let lines: Vec<&str> = text.lines().collect();
    let Some(sep) = lines.iter().position(|l| l.trim_end() == "...") else {
        return Err(bad_line(
            file,
            1,
            "missing the '...' line that ends the header",
        ));
    };
    let mut pairs = Vec::new();
    let mut skipped = 0usize;
    for (i, raw) in lines.iter().enumerate().skip(sep + 1) {
        let number = i + 1;
        let line = raw.trim_end_matches('\r');
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() < 2 {
            return Err(bad_line(file, number, "expected word, tab, reading"));
        }
        let text = cols[0].trim();
        if text.is_empty() {
            return Err(bad_line(file, number, "empty word"));
        }
        let tokens: Vec<&str> = cols[1].split_whitespace().collect();
        if tokens.is_empty() {
            return Err(bad_line(file, number, "empty reading"));
        }
        let mut syllables = Vec::with_capacity(tokens.len());
        let mut outside_inventory = false;
        for token in tokens {
            match Syllable::parse(token) {
                Some(s) => syllables.push(s),
                None => {
                    outside_inventory = true;
                    break;
                }
            }
        }
        if outside_inventory {
            skipped += 1;
            continue;
        }
        let weight = match cols.get(2).map(|w| w.trim()) {
            None | Some("") => 1,
            Some(w) => {
                let number_part = w.strip_suffix('%').unwrap_or(w);
                let value: f64 = number_part
                    .parse()
                    .map_err(|_| bad_line(file, number, "weight does not parse"))?;
                if !value.is_finite() || value < 0.0 {
                    return Err(bad_line(file, number, "weight out of range"));
                }
                ((value * 100.0).round() as u32).max(1)
            }
        };
        pairs.push(DictPair {
            text: text.to_string(),
            syllables,
            weight,
        });
    }
    Ok((pairs, skipped))
}

/// Parses the essay frequency list: `word<TAB>count`.
fn parse_essay(file: &str, text: &str) -> Result<HashMap<String, u32>, Failure> {
    let mut out: HashMap<String, u32> = HashMap::new();
    for (i, raw) in text.lines().enumerate() {
        let number = i + 1;
        let line = raw.trim_end_matches('\r');
        if line.trim().is_empty() {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() != 2 {
            return Err(bad_line(file, number, "expected word, tab, count"));
        }
        let count: u32 = cols[1]
            .trim()
            .parse()
            .map_err(|_| bad_line(file, number, "count does not parse"))?;
        let word = cols[0].trim();
        if word.is_empty() {
            return Err(bad_line(file, number, "empty word"));
        }
        let slot = out.entry(word.to_string()).or_insert(0);
        *slot = (*slot).max(count);
    }
    Ok(out)
}

/// Normalizes OpenCC orthodox / legacy Traditional character variants to modern Taiwan standard
/// Traditional forms (e.g., `喫` -> `吃`, `爲` -> `為`, `裏` -> `裡`, `羣` -> `群`).
fn tw_variant(c: char) -> char {
    match c {
        '喫' => '吃',
        '爲' => '為',
        '羣' => '群',
        '啓' => '啟',
        '峯' => '峰',
        '綫' => '線',
        '衞' => '衛',
        '裏' => '裡',
        '衆' => '眾',
        '着' => '著',
        '牀' => '床',
        '祕' => '秘',
        '眞' => '真',
        '麪' => '麵',
        '歎' => '嘆',
        '畧' => '略',
        '敍' => '敘',
        '敎' => '教',
        '靑' => '青',
        '纔' => '才',
        '溼' => '濕',
        '硏' => '研',
        '絶' => '絕',
        '鷄' => '雞',
        '舘' => '館',
        '窓' => '窗',
        '氷' => '冰',
        '册' => '冊',
        '説' => '說',
        '閲' => '閱',
        '脱' => '脫',
        '悦' => '悅',
        '税' => '稅',
        '鋭' => '銳',
        '兑' => '兌',
        '恒' => '恆',
        '却' => '卻',
        '卽' => '即',
        '旣' => '既',
        '槪' => '概',
        '値' => '值',
        '飜' => '翻',
        '鑒' => '鑑',
        '粧' => '妝',
        '户' => '戶',
        '温' => '溫',
        '强' => '強',
        '猪' => '豬',
        '猫' => '貓',
        '脚' => '腳',
        other => other,
    }
}

fn normalize_tw(s: &str) -> String {
    s.chars().map(tw_variant).collect()
}

/// Builds the system lexicon (C-28). Weights come from the essay, or from the dict when the essay has no
/// entry. Essay-only words get their readings from the dict's single-syllable character readings; a word
/// whose reading cannot be settled (unknown or ambiguous character) is dropped and counted.
/// C-28: the system lexicon entries from the dict pairs and the essay counts, and the number of essay-only words
/// whose reading could not be settled (dropped). Readings of essay-only words come from the dict's single-character
/// entries; a character with more than one reading leaves the word unsettled.
fn rime_entries(pairs: &[DictPair], essay: &HashMap<String, u32>) -> (Vec<LexEntry>, usize) {
    // Readings of single characters, from the dict.
    let mut char_readings: HashMap<char, BTreeSet<Syllable>> = HashMap::new();
    for p in pairs {
        let mut chars = p.text.chars();
        if let (Some(c), None, [s]) = (chars.next(), chars.next(), p.syllables.as_slice()) {
            char_readings.entry(c).or_default().insert(*s);
        }
    }

    // Dict pairs, deduplicated by (text, syllables), keeping the larger weight.
    let mut merged: BTreeMap<(String, Vec<Syllable>), u32> = BTreeMap::new();
    let mut dict_texts: HashSet<String> = HashSet::new();
    for p in pairs {
        dict_texts.insert(p.text.clone());
        let weight = essay.get(&p.text).copied().unwrap_or(p.weight);
        let slot = merged
            .entry((normalize_tw(&p.text), p.syllables.clone()))
            .or_insert(0);
        *slot = (*slot).max(weight);
    }

    // Essay-only words.
    let mut dropped = 0usize;
    let mut essay_only: Vec<(&String, &u32)> = essay
        .iter()
        .filter(|(w, _)| !dict_texts.contains(*w))
        .collect();
    essay_only.sort();
    for (word, count) in essay_only {
        let mut syllables = Vec::new();
        let mut settled = true;
        for c in word.chars() {
            match char_readings.get(&c) {
                Some(set) if set.len() == 1 => {
                    syllables.push(*set.iter().next().unwrap_or(&Syllable::all()[0]))
                }
                _ => {
                    settled = false;
                    break;
                }
            }
        }
        if settled && !syllables.is_empty() {
            let slot = merged.entry((normalize_tw(word), syllables)).or_insert(0);
            *slot = (*slot).max(*count);
        } else {
            dropped += 1;
        }
    }

    let entries: Vec<LexEntry> = merged
        .into_iter()
        .map(|((text, syllables), weight)| LexEntry {
            text,
            syllables,
            weight,
            last_used: None,
        })
        .collect();
    (entries, dropped)
}

fn build_rime(
    dict_path: &str,
    essay_path: &str,
    out: &Path,
    source: &str,
) -> Result<String, Failure> {
    let dict_text = read_input(dict_path)?;
    let essay_text = read_input(essay_path)?;
    let (pairs, skipped_lines) = parse_rime_dict(dict_path, &dict_text)?;
    let essay = parse_essay(essay_path, &essay_text)?;

    let (entries, dropped) = rime_entries(&pairs, &essay);
    let meta = LexiconMeta {
        kind: DataKind::SystemLexicon,
        id: "system".into(),
        license: "LGPL-3.0".into(),
        source: source.into(),
    };
    let bytes = compile_lexicon(&meta, &entries).map_err(|e| Failure::Data(e.to_string()))?;
    write_output(out, &bytes)?;
    Ok(format!(
        "rpy-dictc: wrote {} entries to {}; skipped {} dict lines with a syllable outside the inventory; dropped {} essay-only words whose reading is not settled",
        entries.len(),
        out.display(),
        skipped_lines,
        dropped
    ))
}

/// Parses an OpenCC table: `key<TAB>value1 value2 ...` (C-28).
fn parse_opencc(
    file: &str,
    text: &str,
    single_chars: bool,
) -> Result<Vec<(String, Vec<String>)>, Failure> {
    let mut out = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let number = i + 1;
        let line = raw.trim_end_matches('\r');
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, values)) = line.split_once('\t') else {
            return Err(bad_line(file, number, "expected key, tab, values"));
        };
        if key.is_empty() {
            return Err(bad_line(file, number, "empty key"));
        }
        let values: Vec<String> = values
            .split(' ')
            .filter(|v| !v.is_empty())
            .map(str::to_string)
            .collect();
        if values.is_empty() {
            return Err(bad_line(file, number, "no values"));
        }
        if single_chars
            && (key.chars().count() != 1 || values.iter().any(|v| v.chars().count() != 1))
        {
            return Err(bad_line(
                file,
                number,
                "characters must be single characters",
            ));
        }
        out.push((key.to_string(), values));
    }
    Ok(out)
}

/// Builds the Simplified-to-Traditional converter from OpenCC tables (C-28).
fn build_opencc(
    phrases_path: &str,
    chars_path: &str,
    out: &Path,
    source: &str,
) -> Result<String, Failure> {
    let phrases_text = read_input(phrases_path)?;
    let chars_text = read_input(chars_path)?;
    let phrases: Vec<(String, Vec<String>)> = parse_opencc(phrases_path, &phrases_text, false)?
        .into_iter()
        .map(|(k, v)| (k, v.into_iter().map(|s| normalize_tw(&s)).collect()))
        .collect();
    let chars_rows = parse_opencc(chars_path, &chars_text, true)?;
    let chars: Vec<(char, Vec<char>)> = chars_rows
        .into_iter()
        .map(|(k, v)| {
            (
                k.chars().next().unwrap_or('\0'),
                v.iter()
                    .filter_map(|s| s.chars().next())
                    .map(tw_variant)
                    .collect(),
            )
        })
        .collect();
    let meta = LexiconMeta {
        kind: DataKind::Converter,
        id: "s2t".into(),
        license: "Apache-2.0".into(),
        source: source.into(),
    };
    let bytes =
        compile_converter(&meta, &phrases, &chars).map_err(|e| Failure::Data(e.to_string()))?;
    write_output(out, &bytes)?;
    Ok(format!(
        "rpy-dictc: wrote {} phrases and {} characters to {}",
        phrases.len(),
        chars.len(),
        out.display()
    ))
}

#[cfg(test)]
#[path = "derivation_tests.rs"]
mod derivation;

#[cfg(test)]
mod tests {
    use super::*;

    fn syl(s: &str) -> Syllable {
        Syllable::parse(s).unwrap()
    }

    #[test]
    fn essay_keeps_the_highest_count_per_word() {
        let Ok(map) = parse_essay("essay.txt", "你好\t5\n你好\t9\n世界\t3\n") else {
            panic!("essay should parse");
        };
        assert_eq!(map.get("你好"), Some(&9));
        assert_eq!(map.get("世界"), Some(&3));
    }

    #[test]
    fn essay_rejects_malformed_lines() {
        assert!(parse_essay("essay.txt", "只有一列\n").is_err());
        assert!(parse_essay("essay.txt", "你好\tmany\n").is_err());
        assert!(parse_essay("essay.txt", "\t4\n").is_err());
    }

    #[test]
    fn rime_body_follows_the_header_and_reads_syllables_and_weights() {
        let text = "name: luna\n...\n你好\tni hao\t10\n世界\tshi jie\t50%\n却\tque\n";
        let Ok((pairs, skipped)) = parse_rime_dict("dict.yaml", text) else {
            panic!("dict should parse");
        };
        assert_eq!(skipped, 0);
        assert_eq!(pairs.len(), 3);
        assert_eq!(pairs[0].text, "你好");
        assert_eq!(pairs[0].syllables, vec![syl("ni"), syl("hao")]);
        assert_eq!(pairs[0].weight, 1000);
        assert_eq!(
            pairs[1].weight, 5000,
            "a percentage weight is scaled by 100"
        );
        assert_eq!(pairs[2].weight, 1, "a missing weight counts as 1");
    }

    #[test]
    fn rime_lines_with_a_syllable_outside_the_inventory_are_skipped_and_counted() {
        let text = "name: x\n...\n某\teh\t1\n你好\tni hao\n";
        let Ok((pairs, skipped)) = parse_rime_dict("dict.yaml", text) else {
            panic!("dict should parse");
        };
        assert_eq!(skipped, 1);
        assert_eq!(pairs.len(), 1);
    }

    #[test]
    fn rime_structural_errors_are_rejected() {
        assert!(
            parse_rime_dict("dict.yaml", "你好\tni hao\n").is_err(),
            "no header end"
        );
        assert!(parse_rime_dict("dict.yaml", "...\n只有词\n").is_err());
        assert!(parse_rime_dict("dict.yaml", "...\n你好\tni hao\t-1\n").is_err());
    }

    #[test]
    fn opencc_table_reads_key_and_values_and_skips_comments() {
        let Ok(rows) = parse_opencc("STPhrases.txt", "# comment\n头发\t頭髮\n\n", false) else {
            panic!("table should parse");
        };
        assert_eq!(rows, vec![("头发".to_string(), vec!["頭髮".to_string()])]);
    }

    #[test]
    fn opencc_keeps_every_alternative_value() {
        let Ok(rows) = parse_opencc("STCharacters.txt", "发\t發 髮\n", false) else {
            panic!("table should parse");
        };
        assert_eq!(rows[0].1, vec!["發".to_string(), "髮".to_string()]);
    }

    #[test]
    fn opencc_single_character_tables_reject_longer_entries() {
        assert!(parse_opencc("STCharacters.txt", "发\t發\n", true).is_ok());
        assert!(parse_opencc("STCharacters.txt", "头发\t頭\n", true).is_err());
        assert!(parse_opencc("STCharacters.txt", "发\t發髮\n", true).is_err());
    }

    #[test]
    fn opencc_rejects_a_line_without_values_or_key() {
        assert!(parse_opencc("STPhrases.txt", "发\t\n", false).is_err());
        assert!(parse_opencc("STPhrases.txt", "\t發\n", false).is_err());
        assert!(parse_opencc("STPhrases.txt", "没有制表符\n", false).is_err());
    }

    #[test]
    fn taiwan_variants_normalize_orthodox_forms_and_keep_max_weight() {
        assert_eq!(normalize_tw("喫飯"), "吃飯");
        assert_eq!(
            normalize_tw("爲什麼在這裏看羣眾説話"),
            "為什麼在這裡看群眾說話"
        );
        let pairs = vec![
            DictPair {
                text: "吃".into(),
                syllables: vec![syl("chi")],
                weight: 10,
            },
            DictPair {
                text: "喫".into(),
                syllables: vec![syl("chi")],
                weight: 10,
            },
            DictPair {
                text: "飯".into(),
                syllables: vec![syl("fan")],
                weight: 10,
            },
        ];
        let mut essay = HashMap::new();
        essay.insert("吃".into(), 805);
        essay.insert("喫".into(), 65597);
        essay.insert("喫飯".into(), 31690);
        let (entries, dropped) = rime_entries(&pairs, &essay);
        assert_eq!(dropped, 0);
        let chi = entries
            .iter()
            .find(|e| e.text == "吃" && e.syllables == vec![syl("chi")])
            .expect("normalized 吃");
        assert_eq!(chi.weight, 65597);
        let chifan = entries
            .iter()
            .find(|e| e.text == "吃飯" && e.syllables == vec![syl("chi"), syl("fan")])
            .expect("normalized 吃飯");
        assert_eq!(chifan.weight, 31690);
        assert!(!entries.iter().any(|e| e.text.contains('喫')));
    }
}
