//! Unit tests for the Rime reading derivation (C-28): the essay-only words get their readings from the single-character
//! entries of the dict, and a word whose reading is not settled is dropped and counted.

use super::*;

fn pair(text: &str, pinyin: &[&str], weight: u32) -> DictPair {
    DictPair {
        text: text.into(),
        syllables: pinyin
            .iter()
            .map(|s| Syllable::parse(s).expect("inventory"))
            .collect(),
        weight,
    }
}

fn essay(words: &[(&str, u32)]) -> HashMap<String, u32> {
    words.iter().map(|(w, c)| ((*w).to_string(), *c)).collect()
}

#[test]
fn essay_only_word_takes_the_readings_of_its_single_characters() {
    let pairs = vec![pair("头", &["tou"], 1), pair("发", &["fa"], 1)];
    let (entries, dropped) = rime_entries(&pairs, &essay(&[("头发", 7)]));
    assert_eq!(dropped, 0);
    let word = entries
        .iter()
        .find(|e| e.text == "头发")
        .expect("derived word");
    assert_eq!(
        word.syllables,
        vec![
            Syllable::parse("tou").unwrap(),
            Syllable::parse("fa").unwrap()
        ]
    );
    assert_eq!(word.weight, 7);
}

#[test]
fn essay_word_with_an_ambiguous_character_is_dropped_and_counted() {
    let pairs = vec![
        pair("长", &["chang"], 1),
        pair("长", &["zhang"], 1),
        pair("大", &["da"], 1),
    ];
    let (entries, dropped) = rime_entries(&pairs, &essay(&[("长大", 3)]));
    assert_eq!(dropped, 1);
    assert!(entries.iter().all(|e| e.text != "长大"));
}

#[test]
fn essay_word_with_an_unknown_character_is_dropped() {
    let (entries, dropped) = rime_entries(&[], &essay(&[("龘", 1)]));
    assert!(entries.is_empty());
    assert_eq!(dropped, 1);
}

#[test]
fn dict_word_takes_the_essay_count_and_duplicates_keep_the_larger_weight() {
    let pairs = vec![
        pair("你好", &["ni", "hao"], 10),
        pair("你好", &["ni", "hao"], 4),
    ];
    let (entries, dropped) = rime_entries(&pairs, &essay(&[("你好", 42)]));
    assert_eq!(dropped, 0);
    let hits: Vec<&LexEntry> = entries.iter().filter(|e| e.text == "你好").collect();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].weight, 42);
}

#[test]
fn dict_word_without_an_essay_count_keeps_its_dict_weight() {
    let pairs = vec![pair("世界", &["shi", "jie"], 9)];
    let (entries, _) = rime_entries(&pairs, &essay(&[]));
    assert_eq!(
        entries.iter().find(|e| e.text == "世界").map(|e| e.weight),
        Some(9)
    );
}
