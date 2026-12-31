//! The compact converter (design.md C-25, C-27, C-95, C-101). One reader serves both directions: the file's `id`
//! (`s2t` or `t2s`) says which one it is, and the caller checks it (C-66).
//!
//! Phrases are kept sorted by key in one string pool, with the first value of each row. Characters are kept sorted
//! by code point with every value of each row, because C-95 asks whether a char is one of its row's values.

use std::collections::BTreeMap;
use std::path::Path;

use rpy_engine::{ScriptConverter, SimplifiedConverter};

use crate::format::{self, Reader};
use crate::{DataKind, DictError, DictErrorKind, LexiconMeta, MAX_DICT_FILE_BYTES, read_bounded};

fn corrupt(detail: &str) -> DictError {
    DictError::new(DictErrorKind::DataCorrupt, detail)
}

/// One phrase row: the key and the first value, as byte ranges of the pool.
#[derive(Clone, Copy)]
struct Row {
    key_at: u32,
    key_len: u16,
    val_at: u32,
    val_len: u16,
}

/// Implements `rpy_engine::ScriptConverter` and `SimplifiedConverter`. The file decides the direction (A.3).
pub struct CompiledConverter {
    meta: LexiconMeta,
    pool: String,
    phrases: Vec<Row>,
    max_phrase_chars: usize,
    char_keys: Vec<u32>,
    /// `char_vals[char_starts[i]..char_starts[i + 1]]` are the values of `char_keys[i]`; the first is used.
    char_starts: Vec<u32>,
    char_vals: Vec<u32>,
}

impl CompiledConverter {
    pub fn open(path: &Path) -> Result<CompiledConverter, DictError> {
        let bytes = read_bounded(path, MAX_DICT_FILE_BYTES)?;
        Self::from_bytes(bytes)
    }

    pub fn from_bytes(bytes: Vec<u8>) -> Result<CompiledConverter, DictError> {
        let data = bytes.as_slice();
        let (meta, body_start) = format::read_cnv_header(data)?;
        if meta.kind != DataKind::Converter {
            return Err(DictError::new(
                DictErrorKind::DataFormat,
                "not a converter file",
            ));
        }
        format::verify_checksum(data)?;
        let mut r = Reader::at(data, body_start);

        // Phrases: a later row with the same key replaces an earlier one, as a map insert does.
        let phrase_count = r.u32()?;
        let mut phrase_map: BTreeMap<&str, &str> = BTreeMap::new();
        for _ in 0..phrase_count {
            let key = r.str16()?;
            let n = r.u8()?;
            let mut first = None;
            for _ in 0..n {
                let v = r.str16()?;
                first.get_or_insert(v);
            }
            let value = first.ok_or_else(|| corrupt("phrase without a value"))?;
            phrase_map.insert(key, value);
        }

        // Characters: every value of a row is kept.
        let char_count = r.u32()?;
        let mut char_map: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for _ in 0..char_count {
            let key = r.u32()?;
            char::from_u32(key).ok_or_else(|| corrupt("bad character"))?;
            let n = r.u8()?;
            let mut values = Vec::with_capacity(usize::from(n));
            for _ in 0..n {
                let v = r.u32()?;
                char::from_u32(v).ok_or_else(|| corrupt("bad character"))?;
                values.push(v);
            }
            if values.is_empty() {
                return Err(corrupt("character without a value"));
            }
            char_map.insert(key, values);
        }
        if !r.is_done() {
            return Err(corrupt("trailing bytes"));
        }

        let mut pool = String::new();
        let mut phrases = Vec::with_capacity(phrase_map.len());
        let mut max_phrase_chars = 0usize;
        for (key, value) in &phrase_map {
            let key_at = u32::try_from(pool.len()).map_err(|_| corrupt("pool too large"))?;
            pool.push_str(key);
            let val_at = u32::try_from(pool.len()).map_err(|_| corrupt("pool too large"))?;
            pool.push_str(value);
            max_phrase_chars = max_phrase_chars.max(key.chars().count());
            phrases.push(Row {
                key_at,
                key_len: u16::try_from(key.len()).map_err(|_| corrupt("key too long"))?,
                val_at,
                val_len: u16::try_from(value.len()).map_err(|_| corrupt("value too long"))?,
            });
        }

        let mut char_keys = Vec::with_capacity(char_map.len());
        let mut char_starts = Vec::with_capacity(char_map.len() + 1);
        let mut char_vals = Vec::new();
        for (key, values) in &char_map {
            char_keys.push(*key);
            char_starts
                .push(u32::try_from(char_vals.len()).map_err(|_| corrupt("table too large"))?);
            char_vals.extend_from_slice(values);
        }
        char_starts.push(u32::try_from(char_vals.len()).map_err(|_| corrupt("table too large"))?);

        Ok(CompiledConverter {
            meta,
            pool,
            phrases,
            max_phrase_chars,
            char_keys,
            char_starts,
            char_vals,
        })
    }

    /// The file's metadata. `id` is `"s2t"` or `"t2s"` (C-27, C-66).
    pub fn meta(&self) -> &LexiconMeta {
        &self.meta
    }

    fn phrase_key(&self, row: &Row) -> &str {
        let at = row.key_at as usize;
        self.pool
            .get(at..at + usize::from(row.key_len))
            .unwrap_or("")
    }

    fn phrase_value(&self, key: &str) -> Option<&str> {
        let i = self
            .phrases
            .binary_search_by(|row| self.phrase_key(row).cmp(key))
            .ok()?;
        let row = &self.phrases[i];
        let at = row.val_at as usize;
        self.pool.get(at..at + usize::from(row.val_len))
    }

    fn row_of(&self, c: char) -> Option<usize> {
        self.char_keys.binary_search(&u32::from(c)).ok()
    }

    fn char_values(&self, i: usize) -> &[u32] {
        let (a, b) = (
            self.char_starts[i] as usize,
            self.char_starts[i + 1] as usize,
        );
        self.char_vals.get(a..b).unwrap_or(&[])
    }

    /// C-25: at each position the longest phrase that matches, then the character table (first value), else the
    /// character itself.
    fn convert(&self, text: &str) -> String {
        let idx: Vec<(usize, char)> = text.char_indices().collect();
        let n = idx.len();
        let end_of = |i: usize| if i < n { idx[i].0 } else { text.len() };
        let mut out = String::with_capacity(text.len());
        let mut i = 0;
        while i < n {
            let longest = self.max_phrase_chars.min(n - i);
            let mut advanced = false;
            for len in (1..=longest).rev() {
                let key = &text[idx[i].0..end_of(i + len)];
                if let Some(v) = self.phrase_value(key) {
                    out.push_str(v);
                    i += len;
                    advanced = true;
                    break;
                }
            }
            if !advanced {
                let c = idx[i].1;
                let mapped = self
                    .row_of(c)
                    .and_then(|r| self.char_values(r).first().copied())
                    .and_then(char::from_u32)
                    .unwrap_or(c);
                out.push(mapped);
                i += 1;
            }
        }
        out
    }
}

impl SimplifiedConverter for CompiledConverter {
    fn to_simplified(&self, traditional: &str) -> String {
        self.convert(traditional)
    }
}

impl ScriptConverter for CompiledConverter {
    fn to_traditional(&self, simplified: &str) -> String {
        self.convert(simplified)
    }

    /// C-95: true when the text holds a char that has a row in the character table and is not one of its values.
    fn is_simplified(&self, text: &str) -> bool {
        text.chars().any(|c| {
            self.row_of(c)
                .is_some_and(|r| !self.char_values(r).contains(&u32::from(c)))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DataKind, compile_converter};

    fn meta(id: &str) -> LexiconMeta {
        LexiconMeta {
            kind: DataKind::Converter,
            id: id.into(),
            license: "Apache-2.0".into(),
            source: "unit test".into(),
        }
    }

    fn build(
        id: &str,
        phrases: &[(&str, &[&str])],
        chars: &[(char, &[char])],
    ) -> CompiledConverter {
        let phrases: Vec<(String, Vec<String>)> = phrases
            .iter()
            .map(|(k, v)| (k.to_string(), v.iter().map(|s| s.to_string()).collect()))
            .collect();
        let chars: Vec<(char, Vec<char>)> = chars.iter().map(|(k, v)| (*k, v.to_vec())).collect();
        let bytes = compile_converter(&meta(id), &phrases, &chars).unwrap();
        CompiledConverter::from_bytes(bytes).unwrap()
    }

    #[test]
    fn meta_is_the_file_metadata_and_the_id_decides_the_direction() {
        let c = build("t2s", &[], &[]);
        assert_eq!(c.meta(), &meta("t2s"));
        assert_eq!(c.meta().kind, DataKind::Converter);
    }

    #[test]
    fn the_longest_phrase_wins_and_the_first_value_is_used() {
        let c = build(
            "t2s",
            &[
                ("乾坤", &["乾坤"]),
                ("乾坤大", &["乾坤大!", "other"]),
                ("發展", &["发展"]),
            ],
            &[('乾', &['干', '乾']), ('發', &['发'])],
        );
        assert_eq!(
            c.to_simplified("乾坤大"),
            "乾坤大!",
            "the longest key matches"
        );
        assert_eq!(
            c.to_simplified("乾坤"),
            "乾坤",
            "the phrase beats the character table"
        );
        assert_eq!(c.to_simplified("乾淨"), "干淨", "the first character value");
        assert_eq!(c.to_simplified("發展x"), "发展x");
        assert_eq!(
            c.to_simplified("x好"),
            "x好",
            "characters in neither table are kept"
        );
        assert_eq!(c.to_simplified(""), "");
    }

    #[test]
    fn is_simplified_is_true_for_a_char_that_is_not_one_of_its_row_values() {
        let c = build(
            "s2t",
            &[],
            &[
                ('发', &['發', '髮']),
                ('霉', &['黴']),
                ('干', &['幹', '干']),
            ],
        );
        assert!(c.is_simplified("发"));
        assert!(
            c.is_simplified("霉"),
            "霉 has a row and is not its own value"
        );
        assert!(!c.is_simplified("干"), "干 is one of its row's values");
        assert!(
            !c.is_simplified("發"),
            "a char without a row of its own is not Simplified-only"
        );
        assert!(!c.is_simplified("abc"));
        assert!(!c.is_simplified(""));
    }

    #[test]
    fn a_later_row_with_the_same_key_replaces_an_earlier_one() {
        let c = build("t2s", &[("重复", &["甲"]), ("重复", &["乙"])], &[]);
        assert_eq!(
            c.to_simplified("重复"),
            "乙",
            "the last row wins, as a map insert does"
        );
    }
}
