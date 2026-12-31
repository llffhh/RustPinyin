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
        share: 10_000,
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
fn essay_word_with_two_common_readings_gets_one_entry_per_combination() {
    // C-96 (revision 5): both readings of 长 have a share of 100%, so both are common and the word is not dropped.
    let pairs = vec![
        pair("长", &["chang"], 1),
        pair("长", &["zhang"], 1),
        pair("大", &["da"], 1),
    ];
    let (entries, dropped) = rime_entries(&pairs, &essay(&[("长大", 3)]));
    assert_eq!(dropped, 0);
    let mut got: Vec<(String, u32)> = entries
        .iter()
        .filter(|e| e.text == "长大")
        .map(|e| {
            (
                e.syllables
                    .iter()
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>()
                    .join(" "),
                e.weight,
            )
        })
        .collect();
    got.sort();
    assert_eq!(
        got,
        vec![("chang da".to_string(), 3), ("zhang da".to_string(), 3)]
    );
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

fn syl(s: &str) -> Syllable {
    Syllable::parse(s).expect("inventory")
}

fn table(rows: &[(char, &[(&str, u32)])]) -> BTreeMap<char, Vec<(Syllable, u32)>> {
    rows.iter()
        .map(|(c, list)| (*c, list.iter().map(|(s, sh)| (syl(s), *sh)).collect()))
        .collect()
}

#[test]
fn a_char_with_no_common_reading_keeps_its_highest_share_reading() {
    // C-96 step 1: when no reading reaches 5%, the readings with the highest share are the common ones.
    let kept = common_readings(&[(syl("ba"), 300), (syl("bo"), 200)]);
    assert_eq!(kept, vec![(syl("ba"), 300)]);
}

#[test]
fn equal_shares_keep_every_reading_that_has_the_highest_share() {
    let kept = common_readings(&[(syl("ba"), 300), (syl("bo"), 300), (syl("bu"), 100)]);
    assert_eq!(kept, vec![(syl("ba"), 300), (syl("bo"), 300)]);
}

#[test]
fn a_reading_at_exactly_five_percent_is_common_and_one_below_is_not() {
    let kept = common_readings(&[(syl("ba"), 500), (syl("bo"), 499)]);
    assert_eq!(kept, vec![(syl("ba"), 500)]);
}

#[test]
fn zhu_is_the_only_reading_of_zhu_and_zhe_is_the_common_reading_of_zhe() {
    // C-96 step 2: 著 has the single reading zhu. 着 keeps its common readings other than zhu.
    let t = table(&[
        ('著', &[("zhe", 5000)]),
        ('着', &[("zhe", 6000), ("zhu", 4000)]),
    ]);
    assert_eq!(kept_readings('著', &t), vec![(syl("zhu"), 10_000)]);
    assert_eq!(kept_readings('着', &t), vec![(syl("zhe"), 6000)]);
}

#[test]
fn a_word_with_a_char_that_has_no_kept_reading_is_not_derived() {
    let t = table(&[('甲', &[("ba", 10_000)])]);
    assert!(
        derive_readings("甲乙", 10, &t).is_none(),
        "乙 has no reading"
    );
    assert!(
        derive_readings("甲", 10, &t).is_none(),
        "a single char is never derived here"
    );
}

#[test]
fn each_combination_weight_is_scaled_by_its_share_and_rounded_down() {
    // Step 4: the weight is multiplied by the share and divided by the highest share kept for that char.
    let t = table(&[
        ('甲', &[("ba", 10_000)]),
        ('乙', &[("bo", 5000), ("bu", 2500)]),
    ]);
    let mut got = derive_readings("甲乙", 100, &t).expect("derived");
    got.sort_by(|a, b| a.0.cmp(&b.0));
    let mut want = vec![
        (vec![syl("ba"), syl("bo")], 100),
        (vec![syl("ba"), syl("bu")], 50),
    ];
    want.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(got, want);
}

#[test]
fn at_most_eight_combinations_are_kept_for_one_word() {
    // Step 5: 3 readings for each of 3 chars make 27 combinations; the beam keeps the best 8.
    let three = [("ba", 5000), ("bo", 5000), ("bu", 5000)];
    let t = table(&[('甲', &three), ('乙', &three), ('丙', &three)]);
    let got = derive_readings("甲乙丙", 27, &t).expect("derived");
    assert_eq!(got.len(), 8);
    assert!(got.iter().all(|(syls, _)| syls.len() == 3));
}

#[test]
fn zero_essay_weight_gives_zero_weight_combinations() {
    let t = table(&[('甲', &[("ba", 10_000)]), ('乙', &[("bo", 10_000)])]);
    let got = derive_readings("甲乙", 0, &t).expect("derived");
    assert!(got.iter().all(|(_, w)| *w == 0), "{got:?}");
}

#[test]
fn the_tie_rule_raises_the_traditional_word_when_the_simplified_word_is_essay_only() {
    // C-97 tie rule: 后面 (essay only, S(后面) = 后面) raises 後面 (S(後面) = 后面, same essay weight) by one.
    let conv = MemoryConverter::new(vec![], vec![('後', '后')]);
    let mut essay_map = HashMap::new();
    essay_map.insert("後面".to_string(), 5);
    essay_map.insert("后面".to_string(), 5);
    let only = "后面".to_string();
    let eff = tie_adjusted_essay(&essay_map, &[&only], &conv);
    assert_eq!(eff.get("後面"), Some(&6));
    assert_eq!(eff.get("后面"), Some(&5));
}

#[test]
fn the_tie_rule_leaves_words_with_different_essay_weights_alone() {
    let conv = MemoryConverter::new(vec![], vec![('後', '后')]);
    let mut essay_map = HashMap::new();
    essay_map.insert("後面".to_string(), 4);
    essay_map.insert("后面".to_string(), 5);
    let only = "后面".to_string();
    let eff = tie_adjusted_essay(&essay_map, &[&only], &conv);
    assert_eq!(eff.get("後面"), Some(&4));
}

#[test]
fn a_normalised_key_is_added_only_when_the_table_has_no_row_for_it() {
    let normalise = |k: &String| k.replace('後', "后");
    let rows = vec![
        ("後面".to_string(), 1),
        ("后面".to_string(), 2),
        ("後天".to_string(), 3),
    ];
    let out = with_normalised_keys(rows, normalise);
    // 後面 gains no row: 后面 already has one. 後天 gains 后天 with 後天's value.
    assert_eq!(out.iter().filter(|(k, _)| k == "后面").count(), 1);
    assert!(out.contains(&("后天".to_string(), 3)));
    assert_eq!(out.len(), 4);
}
