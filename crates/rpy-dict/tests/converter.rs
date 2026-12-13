//! Unit tests for the compiled converter (C-25 matching, C-26 encoding, C-27 totality). They build the data with
//! `compile_converter` and read it back with `CompiledConverter::from_bytes`, so no file system is needed.

use rpy_dict::{CompiledConverter, DataKind, LexiconMeta, compile_converter};
use rpy_engine::ScriptConverter;

fn meta() -> LexiconMeta {
    LexiconMeta {
        kind: DataKind::Converter,
        id: "test-converter".to_string(),
        license: "Apache-2.0".to_string(),
        source: "unit test".to_string(),
    }
}

fn build(phrases: &[(&str, &[&str])], chars: &[(char, &[char])]) -> CompiledConverter {
    let phrases: Vec<(String, Vec<String>)> = phrases
        .iter()
        .map(|(k, vs)| {
            (
                (*k).to_string(),
                vs.iter().map(|v| (*v).to_string()).collect(),
            )
        })
        .collect();
    let chars: Vec<(char, Vec<char>)> = chars.iter().map(|(k, vs)| (*k, vs.to_vec())).collect();
    let bytes = compile_converter(&meta(), &phrases, &chars).expect("valid converter data");
    CompiledConverter::from_bytes(bytes).expect("round trip")
}

#[test]
fn a_phrase_match_wins_over_the_character_table() {
    let conv = build(&[("你好", &["妳好"])], &[('你', &['妳']), ('好', &['好'])]);
    assert_eq!(conv.to_traditional("你好"), "妳好");
}

#[test]
fn the_longest_phrase_at_each_position_is_used() {
    let conv = build(
        &[("一个", &["一個"]), ("一个人", &["一個人"])],
        &[('个', &['個'])],
    );
    assert_eq!(conv.to_traditional("一个人"), "一個人");
    assert_eq!(conv.to_traditional("一个"), "一個");
}

#[test]
fn a_shorter_phrase_is_used_when_the_longer_one_does_not_fit() {
    let conv = build(&[("一个人", &["一個人"]), ("的", &["的"])], &[]);
    // The text ends before the three-character phrase, so the scan falls back to shorter matches.
    assert_eq!(conv.to_traditional("一个"), "一个");
    assert_eq!(conv.to_traditional("的一个人"), "的一個人");
}

#[test]
fn characters_without_a_phrase_use_the_character_table() {
    let conv = build(&[], &[('头', &['頭']), ('发', &['發'])]);
    assert_eq!(conv.to_traditional("头发"), "頭發");
}

#[test]
fn a_character_with_no_entry_passes_through_unchanged() {
    let conv = build(&[], &[('你', &['妳'])]);
    assert_eq!(conv.to_traditional("你们"), "妳们");
    assert_eq!(conv.to_traditional("abc!"), "abc!");
}

#[test]
fn the_first_value_of_a_character_is_used() {
    let conv = build(&[], &[('发', &['發', '髮'])]);
    assert_eq!(conv.to_traditional("发"), "發");
}

#[test]
fn the_first_value_of_a_phrase_is_used() {
    let conv = build(&[("头发", &["頭髮", "頭發"])], &[]);
    assert_eq!(conv.to_traditional("头发"), "頭髮");
}

#[test]
fn empty_and_non_bmp_text_convert_without_panicking() {
    let conv = build(&[], &[('头', &['頭'])]);
    assert_eq!(conv.to_traditional(""), "");
    // A supplementary-plane character has no entry and must be copied as one character.
    assert_eq!(conv.to_traditional("𠀀头"), "𠀀頭");
}

#[test]
fn a_value_with_no_entries_is_rejected_at_compile_time() {
    let phrases = vec![("头".to_string(), Vec::<String>::new())];
    let err = compile_converter(&meta(), &phrases, &[]).expect_err("empty value list");
    assert_eq!(err.code(), "E-04");
}

#[test]
fn a_lexicon_kind_is_rejected_as_a_converter_on_read() {
    let mut lex_meta = meta();
    lex_meta.kind = DataKind::SystemLexicon;
    let bytes = rpy_dict::compile_lexicon(&lex_meta, &[]).expect("empty lexicon");
    let err = match CompiledConverter::from_bytes(bytes) {
        Ok(_) => panic!("a lexicon must be refused as a converter"),
        Err(e) => e,
    };
    assert_eq!(err.code(), "E-04");
}

#[test]
fn a_truncated_converter_is_rejected_and_never_panics() {
    let phrases = vec![("你好".to_string(), vec!["妳好".to_string()])];
    let full = compile_converter(&meta(), &phrases, &[('头', vec!['頭'])]).expect("valid");
    for cut in [0, 1, 8, full.len() / 2, full.len() - 1] {
        let truncated = full[..cut].to_vec();
        assert!(
            CompiledConverter::from_bytes(truncated).is_err(),
            "a file cut at {cut} bytes must be rejected"
        );
    }
}

#[test]
fn a_converter_with_a_bad_magic_is_rejected() {
    let mut bytes = compile_converter(&meta(), &[], &[]).expect("valid");
    bytes[0] ^= 0xFF;
    assert!(CompiledConverter::from_bytes(bytes).is_err());
}

#[test]
fn compilation_is_deterministic_for_the_same_inputs() {
    let phrases = vec![("你好".to_string(), vec!["妳好".to_string()])];
    let a = compile_converter(&meta(), &phrases, &[]).expect("valid");
    let b = compile_converter(&meta(), &phrases, &[]).expect("valid");
    assert_eq!(a, b);
}
