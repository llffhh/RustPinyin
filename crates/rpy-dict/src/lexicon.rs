//! The compact in-memory lexicon (design.md C-101, D-13, INV-23).
//!
//! The file is read once and checked (C-27). Its records are then sorted by their syllable sequence and copied into
//! a compact store: one varint-coded record per entry, and one `u32` start per entry. The file buffer is dropped
//! afterwards, so no copy of the file is kept. Lookups walk the sorted records by binary search, one syllable
//! position at a time, so the search cost follows the matching prefixes and not the size of the lexicon.
//!
//! Compact record: syllable count as `u16` LE; each syllable as `u16` LE; varint text length and the UTF-8 text;
//! varint weight; one flag byte, then a varint `last_used` when the flag is 1. The fixed-width count and syllables
//! let the binary searches read an entry's syllables without decoding varints (this layout is in memory only).

use std::cmp::Ordering;

use rpy_engine::{LexEntry, Syllable, SyllablePattern};

use crate::format::Reader;
use crate::{DictError, DictErrorKind};

fn corrupt(detail: &str) -> DictError {
    DictError::new(DictErrorKind::DataCorrupt, detail)
}

/// One record of the file layout (C-26), read in place. Every field has been checked.
struct FileRec<'a> {
    /// UTF-8 bytes of the text (checked as UTF-8 by `read_file_rec`).
    text: &'a [u8],
    /// Two bytes per syllable, little-endian inventory indices.
    syls: &'a [u8],
    weight: u32,
    last_used: Option<u64>,
}

impl FileRec<'_> {
    fn count(&self) -> usize {
        self.syls.len() / 2
    }
}

fn syl_index(bytes: &[u8], k: usize) -> u16 {
    match (bytes.get(2 * k), bytes.get(2 * k + 1)) {
        (Some(lo), Some(hi)) => u16::from_le_bytes([*lo, *hi]),
        _ => u16::MAX,
    }
}

/// Reads and checks one record of the file layout: the text is not empty, there is at least one syllable and every
/// syllable is in the inventory, and the `last_used` flag is 0 or 1.
fn read_file_rec<'a>(r: &mut Reader<'a>) -> Result<FileRec<'a>, DictError> {
    let text = r.str16()?.as_bytes();
    if text.is_empty() {
        return Err(corrupt("empty entry text"));
    }
    let count = usize::from(r.u16()?);
    if count == 0 {
        return Err(corrupt("entry without syllables"));
    }
    let syls = r.bytes(2 * count)?;
    for pair in syls.as_chunks::<2>().0 {
        let idx = u16::from_le_bytes(*pair);
        if Syllable::from_index(idx).is_none() {
            return Err(corrupt("syllable index out of range"));
        }
    }
    let weight = r.u32()?;
    let flag = r.u8()?;
    let last = r.u64()?;
    let last_used = match flag {
        0 => None,
        1 => Some(last),
        _ => return Err(corrupt("bad last_used flag")),
    };
    Ok(FileRec {
        text,
        syls,
        weight,
        last_used,
    })
}

/// The record at `off`, read without the checks of `read_file_rec`. It is only used on bytes that
/// `read_file_rec` has already accepted, so the checks are not repeated on every comparison. A failure here cannot
/// happen; it is treated as absent.
fn file_rec_at(file: &[u8], off: u32) -> Option<FileRec<'_>> {
    let mut r = Reader::at(file, off as usize);
    let text_len = usize::from(r.u16().ok()?);
    let text = r.bytes(text_len).ok()?;
    let count = usize::from(r.u16().ok()?);
    let syls = r.bytes(2 * count).ok()?;
    let weight = r.u32().ok()?;
    let flag = r.u8().ok()?;
    let last = r.u64().ok()?;
    let last_used = match flag {
        0 => None,
        _ => Some(last),
    };
    Some(FileRec {
        text,
        syls,
        weight,
        last_used,
    })
}

/// Sort order of the store: syllables first (a proper prefix sorts first), then text, weight and `last_used`.
fn cmp_recs(a: &FileRec<'_>, b: &FileRec<'_>) -> Ordering {
    for (x, y) in a
        .syls
        .as_chunks::<2>()
        .0
        .iter()
        .zip(b.syls.as_chunks::<2>().0)
    {
        let ox = u16::from_le_bytes(*x);
        let oy = u16::from_le_bytes(*y);
        match ox.cmp(&oy) {
            Ordering::Equal => {}
            other => return other,
        }
    }
    a.syls
        .len()
        .cmp(&b.syls.len())
        .then_with(|| a.text.cmp(b.text))
        .then_with(|| a.weight.cmp(&b.weight))
        .then_with(|| a.last_used.cmp(&b.last_used))
}

fn put_varint(out: &mut Vec<u8>, mut v: u64) {
    loop {
        let low = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            out.push(low);
            return;
        }
        out.push(low | 0x80);
    }
}

fn varint_len(mut v: u64) -> usize {
    let mut n = 1;
    while v >= 0x80 {
        v >>= 7;
        n += 1;
    }
    n
}

/// Reads a varint at `pos`. Returns the value and the position after it, or `None` past the end.
fn varint_at(data: &[u8], pos: usize) -> Option<(u64, usize)> {
    let mut value = 0u64;
    let mut shift = 0u32;
    let mut p = pos;
    loop {
        let b = *data.get(p)?;
        p += 1;
        if shift < 64 {
            value |= u64::from(b & 0x7f) << shift;
        }
        if b & 0x80 == 0 {
            return Some((value, p));
        }
        shift += 7;
        if shift > 63 {
            return None;
        }
    }
}

/// The `u16` stored at `p` (little-endian), or `None` past the end.
fn u16_at(data: &[u8], p: usize) -> Option<u16> {
    let b = data.get(p..p.checked_add(2)?)?;
    Some(u16::from_le_bytes([b[0], b[1]]))
}

fn compact_len(rec: &FileRec<'_>) -> usize {
    let mut n = 2
        + rec.syls.len()
        + varint_len(rec.text.len() as u64)
        + rec.text.len()
        + varint_len(u64::from(rec.weight))
        + 1;
    if let Some(t) = rec.last_used {
        n += varint_len(t);
    }
    n
}

fn put_compact(out: &mut Vec<u8>, rec: &FileRec<'_>) {
    // The file count is a `u16`, so it fits.
    out.extend_from_slice(&(rec.count() as u16).to_le_bytes());
    out.extend_from_slice(rec.syls);
    put_varint(out, rec.text.len() as u64);
    out.extend_from_slice(rec.text);
    put_varint(out, u64::from(rec.weight));
    match rec.last_used {
        None => out.push(0),
        Some(t) => {
            out.push(1);
            put_varint(out, t);
        }
    }
}

/// The sorted, compact entries of one lexicon.
pub(crate) struct Store {
    data: Vec<u8>,
    /// Start of each record in `data`, in sorted order.
    starts: Vec<u32>,
    /// For each distinct first syllable, in ascending order, the sorted range `[lo, hi)` of the entries that begin
    /// with it. Entries sort by their syllables, so each first syllable forms one contiguous range.
    firsts: Vec<(u16, u32, u32)>,
}

impl Store {
    /// Checks every record of the body (`count` records from `body_start`) and builds the sorted store. The file
    /// bytes are only borrowed here; the caller drops them afterwards.
    pub(crate) fn build(file: &[u8], count: usize, body_start: usize) -> Result<Store, DictError> {
        // Every record takes at least 9 bytes, so a larger count cannot be right.
        if count > file.len() {
            return Err(corrupt("entry count exceeds the file size"));
        }
        let mut r = Reader::at(file, body_start);
        let mut offs: Vec<u32> = Vec::with_capacity(count);
        for _ in 0..count {
            let off = r.pos();
            read_file_rec(&mut r)?;
            offs.push(u32::try_from(off).map_err(|_| corrupt("file too large"))?);
        }
        if !r.is_done() {
            return Err(corrupt("trailing bytes"));
        }
        offs.sort_unstable_by(
            |&a, &b| match (file_rec_at(file, a), file_rec_at(file, b)) {
                (Some(x), Some(y)) => cmp_recs(&x, &y),
                _ => Ordering::Equal,
            },
        );
        let total: usize = offs
            .iter()
            .map(|&o| file_rec_at(file, o).map_or(0, |rec| compact_len(&rec)))
            .sum();
        let mut data = Vec::with_capacity(total);
        let mut starts = Vec::with_capacity(count);
        for &o in &offs {
            let rec = file_rec_at(file, o).ok_or_else(|| corrupt("record unreadable"))?;
            starts.push(u32::try_from(data.len()).map_err(|_| corrupt("file too large"))?);
            put_compact(&mut data, &rec);
        }
        let mut store = Store {
            data,
            starts,
            firsts: Vec::new(),
        };
        store.firsts = store.first_ranges();
        Ok(store)
    }

    fn first_ranges(&self) -> Vec<(u16, u32, u32)> {
        let mut out: Vec<(u16, u32, u32)> = Vec::new();
        for i in 0..self.len() {
            let s = self.syl(i, 0);
            let i = i as u32;
            match out.last_mut() {
                Some(last) if last.0 == s => last.2 = i + 1,
                _ => out.push((s, i, i + 1)),
            }
        }
        out
    }

    pub(crate) fn len(&self) -> usize {
        self.starts.len()
    }

    /// Number of syllables of entry `i`; 0 when the record cannot be read.
    fn count(&self, i: usize) -> usize {
        self.starts
            .get(i)
            .and_then(|&p| u16_at(&self.data, p as usize))
            .map_or(0, usize::from)
    }

    /// Syllable `k` of entry `i`; `u16::MAX` past its end.
    fn syl(&self, i: usize, k: usize) -> u16 {
        let Some(&p) = self.starts.get(i) else {
            return u16::MAX;
        };
        let p = p as usize;
        match u16_at(&self.data, p) {
            Some(c) if k < usize::from(c) => u16_at(&self.data, p + 2 + 2 * k).unwrap_or(u16::MAX),
            _ => u16::MAX,
        }
    }

    fn head(&self, i: usize) -> Option<Head> {
        let p = *self.starts.get(i)? as usize;
        let count = usize::from(u16_at(&self.data, p)?);
        let syl_at = p + 2;
        let (text_len, text_at) = varint_at(&self.data, syl_at.checked_add(2 * count)?)?;
        let text_len = usize::try_from(text_len).ok()?;
        Some(Head {
            count,
            syl_at,
            text_at,
            tail: text_at.checked_add(text_len)?,
        })
    }

    /// Decodes entry `i` into a `LexEntry`. `None` only if the store is damaged, which `build` rules out.
    pub(crate) fn entry(&self, i: usize) -> Option<LexEntry> {
        let h = self.head(i)?;
        let text = std::str::from_utf8(self.data.get(h.text_at..h.tail)?).ok()?;
        let mut syllables = Vec::with_capacity(h.count);
        for k in 0..h.count {
            syllables.push(Syllable::from_index(syl_index(&self.data[h.syl_at..], k))?);
        }
        let (weight, after_weight) = varint_at(&self.data, h.tail)?;
        let flag = *self.data.get(after_weight)?;
        let last_used = if flag == 0 {
            None
        } else {
            Some(varint_at(&self.data, after_weight + 1)?.0)
        };
        Some(LexEntry {
            text: text.to_string(),
            syllables,
            weight: u32::try_from(weight).ok()?,
            last_used,
        })
    }

    /// The first index in `[lo, hi)` where `pred` holds. `pred` must be false and then true.
    fn lower(lo: usize, hi: usize, pred: impl Fn(usize) -> bool) -> usize {
        let (mut a, mut b) = (lo, hi);
        while a < b {
            let mid = a + (b - a) / 2;
            if pred(mid) {
                b = mid;
            } else {
                a = mid + 1;
            }
        }
        a
    }

    /// Calls `visit(lo, hi)` for every sorted range of entries whose first `pattern.len()` syllables match the pattern,
    /// once for each range. Every entry of a range has at least `pattern.len()` syllables. Returns true when `visit`
    /// asks to stop.
    pub(crate) fn search(
        &self,
        pattern: &[SyllablePattern],
        visit: &mut dyn FnMut(usize, usize) -> bool,
    ) -> bool {
        let hi = self.len();
        self.descend(pattern, 0, 0, hi, visit)
    }

    /// The first syllable of the pattern, over the whole store. Visits the same ranges, in the same order, as the
    /// general case, but reads the first-syllable table instead of searching the whole store.
    fn descend_first(
        &self,
        pattern: &[SyllablePattern],
        visit: &mut dyn FnMut(usize, usize) -> bool,
    ) -> bool {
        match &pattern[0] {
            SyllablePattern::AnyOf(list) => {
                let mut wanted: Vec<u16> = list.iter().map(|s| s.index()).collect();
                wanted.sort_unstable();
                wanted.dedup();
                for s in wanted {
                    if let Ok(k) = self.firsts.binary_search_by_key(&s, |f| f.0) {
                        let (_, a, b) = self.firsts[k];
                        if self.descend(pattern, 1, a as usize, b as usize, visit) {
                            return true;
                        }
                    }
                }
                false
            }
            SyllablePattern::Initial(ini) => {
                for &(s, a, b) in &self.firsts {
                    let matches = Syllable::from_index(s).is_some_and(|x| x.initial() == *ini);
                    if matches && self.descend(pattern, 1, a as usize, b as usize, visit) {
                        return true;
                    }
                }
                false
            }
        }
    }

    fn descend(
        &self,
        pattern: &[SyllablePattern],
        depth: usize,
        lo: usize,
        hi: usize,
        visit: &mut dyn FnMut(usize, usize) -> bool,
    ) -> bool {
        if lo >= hi {
            return false;
        }
        if depth == pattern.len() {
            return visit(lo, hi);
        }
        if depth == 0 {
            return self.descend_first(pattern, visit);
        }
        // Entries with exactly `depth` syllables sort first in the range; the rest have a syllable at `depth`.
        let split = Self::lower(lo, hi, |i| self.count(i) > depth);
        match &pattern[depth] {
            SyllablePattern::AnyOf(list) => {
                let mut wanted: Vec<u16> = list.iter().map(|s| s.index()).collect();
                wanted.sort_unstable();
                wanted.dedup();
                for s in wanted {
                    let a = Self::lower(split, hi, |i| self.syl(i, depth) >= s);
                    let b = Self::lower(a, hi, |i| self.syl(i, depth) > s);
                    if self.descend(pattern, depth + 1, a, b, visit) {
                        return true;
                    }
                }
                false
            }
            SyllablePattern::Initial(ini) => {
                let mut i = split;
                while i < hi {
                    let s = self.syl(i, depth);
                    let j = Self::lower(i, hi, |k| self.syl(k, depth) > s);
                    let matches = Syllable::from_index(s).is_some_and(|x| x.initial() == *ini);
                    if matches && self.descend(pattern, depth + 1, i, j, visit) {
                        return true;
                    }
                    i = j;
                }
                false
            }
        }
    }

    /// End of the entries with exactly `n` syllables in a range `[lo, hi)` that came from `search` with a pattern of
    /// length `n`: those entries sort first in the range.
    pub(crate) fn exact_end(&self, lo: usize, hi: usize, n: usize) -> usize {
        Self::lower(lo, hi, |i| self.count(i) > n)
    }
}

struct Head {
    count: usize,
    syl_at: usize,
    text_at: usize,
    tail: usize,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::{LEX_MAGIC, Writer, finish, write_meta};
    use crate::{CompiledLexicon, DataKind, LexiconMeta, compile_lexicon};
    use rpy_engine::{LexiconSource, SyllablePattern};

    fn meta(kind: DataKind) -> LexiconMeta {
        LexiconMeta {
            kind,
            id: "test".into(),
            license: "MIT OR Apache-2.0".into(),
            source: "unit test".into(),
        }
    }

    fn entry(text: &str, pinyin: &str, weight: u32, last_used: Option<u64>) -> LexEntry {
        let mut e = LexEntry::parse(text, pinyin, weight).unwrap();
        e.last_used = last_used;
        e
    }

    fn one(s: &str) -> SyllablePattern {
        SyllablePattern::AnyOf(vec![Syllable::parse(s).unwrap()])
    }

    fn lookup(l: &CompiledLexicon, pattern: &[SyllablePattern]) -> Vec<LexEntry> {
        let mut out = Vec::new();
        l.lookup(pattern, &mut out);
        out
    }

    fn open(kind: DataKind, entries: &[LexEntry]) -> CompiledLexicon {
        let bytes = compile_lexicon(&meta(kind), entries).unwrap();
        CompiledLexicon::from_bytes(bytes).unwrap()
    }

    #[test]
    fn varints_round_trip_from_zero_to_the_largest_value() {
        for v in [
            0u64,
            1,
            127,
            128,
            300,
            1 << 32,
            u64::from(u32::MAX),
            u64::MAX,
        ] {
            let mut buf = Vec::new();
            put_varint(&mut buf, v);
            assert_eq!(buf.len(), varint_len(v), "length of {v}");
            assert_eq!(varint_at(&buf, 0), Some((v, buf.len())), "value {v}");
        }
        assert_eq!(
            varint_at(&[0x80], 0),
            None,
            "a varint cut off by the end is not read"
        );
    }

    #[test]
    fn an_empty_lexicon_has_no_entries_and_no_prefix() {
        let l = open(DataKind::SystemLexicon, &[]);
        assert_eq!(l.len(), 0);
        assert!(l.is_empty());
        assert!(!l.has_prefix(&[one("ni")]));
        assert!(lookup(&l, &[one("ni")]).is_empty());
        assert!(
            !l.has_prefix(&[]),
            "no entry, so not even the empty pattern is a prefix"
        );
    }

    #[test]
    fn unsorted_and_duplicate_entries_come_back_as_given() {
        let v = vec![
            entry("北京", "bei jing", 5, Some(10)),
            entry("你好", "ni hao", 7, None),
            entry("你好", "ni hao", 7, None),
            entry("背景", "bei jing", 3, Some(20)),
            entry("你", "ni", 1, Some(30)),
            entry("你好", "ni hao", 9, Some(40)),
        ];
        let l = open(DataKind::UserLayer, &v);
        assert_eq!(l.len(), v.len());
        let got = lookup(&l, &[one("ni"), one("hao")]);
        let mut texts: Vec<(String, u32, Option<u64>)> = got
            .iter()
            .map(|e| (e.text.clone(), e.weight, e.last_used))
            .collect();
        texts.sort();
        let mut want: Vec<(String, u32, Option<u64>)> = v
            .iter()
            .filter(|e| e.text == "你好")
            .map(|e| (e.text.clone(), e.weight, e.last_used))
            .collect();
        want.sort();
        assert_eq!(
            texts, want,
            "each duplicate is returned, with its own weight and last_used"
        );
        assert_eq!(lookup(&l, &[one("bei"), one("jing")]).len(), 2);
        assert_eq!(lookup(&l, &[one("ni")]).len(), 1);
        assert_eq!(
            lookup(&l, &[one("ni"), one("hao")]),
            lookup(&l, &[one("ni"), one("hao")]),
            "same order twice"
        );
    }

    #[test]
    fn long_texts_and_the_first_and_last_entry_are_found() {
        let long: String = std::iter::repeat_n('测', 20_000).collect();
        let first = Syllable::all()[0];
        let last = *Syllable::all().last().unwrap();
        let v = vec![
            LexEntry {
                text: long.clone(),
                syllables: vec![last],
                weight: 4,
                last_used: None,
            },
            LexEntry {
                text: "甲".into(),
                syllables: vec![first],
                weight: 2,
                last_used: Some(u64::MAX),
            },
            entry("乙", "ni", 1, None),
        ];
        let l = open(DataKind::SystemLexicon, &v);
        let got = lookup(&l, &[SyllablePattern::AnyOf(vec![last])]);
        assert_eq!(got.len(), 1);
        assert_eq!(
            got[0].text, long,
            "a text near the 64 KiB record limit round-trips"
        );
        assert_eq!(got[0].weight, 4);
        let got = lookup(&l, &[SyllablePattern::AnyOf(vec![first])]);
        assert_eq!(got.len(), 1);
        assert_eq!(
            got[0].last_used,
            Some(u64::MAX),
            "last_used round-trips at its largest value"
        );
        assert!(l.has_prefix(&[SyllablePattern::Initial(first.initial())]));
    }

    #[test]
    fn last_used_is_kept_for_the_user_layer_and_absent_for_the_system_lexicon() {
        let v = vec![entry("北京", "bei jing", 0, Some(1_700_000_000))];
        let user = open(DataKind::UserLayer, &v);
        assert_eq!(
            lookup(&user, &[one("bei"), one("jing")])[0].last_used,
            Some(1_700_000_000)
        );
        let sys = open(
            DataKind::SystemLexicon,
            &[entry("北京", "bei jing", 0, None)],
        );
        assert_eq!(lookup(&sys, &[one("bei"), one("jing")])[0].last_used, None);
    }

    #[test]
    fn a_syllable_index_outside_the_inventory_is_refused_with_e05() {
        let mut w = Writer::new();
        write_meta(&mut w, &meta(DataKind::SystemLexicon)).unwrap();
        w.u32(1);
        w.str16("坏").unwrap();
        w.u16(1);
        w.u16(u16::MAX);
        w.u32(1);
        w.u8(0);
        w.u64(0);
        let bytes = finish(LEX_MAGIC, w.into_inner());
        let err = CompiledLexicon::from_bytes(bytes).err().unwrap();
        assert_eq!(err.code(), "E-05");
    }

    #[test]
    fn an_entry_count_larger_than_the_file_is_refused_with_e05() {
        let mut w = Writer::new();
        write_meta(&mut w, &meta(DataKind::SystemLexicon)).unwrap();
        w.u32(u32::MAX);
        let bytes = finish(LEX_MAGIC, w.into_inner());
        assert_eq!(
            CompiledLexicon::from_bytes(bytes).err().unwrap().code(),
            "E-05"
        );
    }

    /// The first-syllable fast path (`descend_first`) must return exactly the entries that a plain filter over all
    /// entries returns, for single-syllable and multi-syllable patterns and for initials.
    #[test]
    fn the_first_syllable_fast_path_finds_what_a_full_scan_finds() {
        let rows = [
            ("庄", "zhuang", 5),
            ("状", "zhuang", 2),
            ("床", "chuang", 4),
            ("双", "shuang", 3),
            ("中", "zhong", 8),
            ("中国", "zhong guo", 9),
            ("你", "ni", 6),
            ("你好", "ni hao", 7),
            ("呢", "ne", 6),
            ("啊", "a", 1),
        ];
        let entries: Vec<LexEntry> = rows.iter().map(|(t, p, w)| entry(t, p, *w, None)).collect();
        let lex = open(DataKind::SystemLexicon, &entries);
        let texts = |pattern: &[SyllablePattern]| {
            let mut got: Vec<String> = lookup(&lex, pattern).into_iter().map(|e| e.text).collect();
            got.sort();
            got
        };
        let full_scan = |keep: &dyn Fn(&[Syllable]) -> bool| {
            let mut want: Vec<String> = entries
                .iter()
                .filter(|e| keep(&e.syllables))
                .map(|e| e.text.clone())
                .collect();
            want.sort();
            want
        };
        let zhuang = Syllable::parse("zhuang").unwrap();
        assert_eq!(
            texts(&[one("zhuang")]),
            full_scan(&|s: &[Syllable]| s.len() == 1 && s[0] == zhuang),
        );
        let two = SyllablePattern::AnyOf(vec![
            Syllable::parse("zhong").unwrap(),
            Syllable::parse("ni").unwrap(),
        ]);
        assert_eq!(
            texts(&[two]),
            full_scan(&|s: &[Syllable]| s.len() == 1
                && (s[0] == Syllable::parse("zhong").unwrap()
                    || s[0] == Syllable::parse("ni").unwrap())),
        );
        let zh = zhuang.initial();
        assert_eq!(
            texts(&[SyllablePattern::Initial(zh)]),
            full_scan(&|s: &[Syllable]| s.len() == 1 && s[0].initial() == zh),
        );
        let ch = Syllable::parse("chuang").unwrap().initial();
        assert_eq!(
            texts(&[SyllablePattern::Initial(ch)]),
            full_scan(&|s: &[Syllable]| s.len() == 1 && s[0].initial() == ch),
        );
        assert_eq!(texts(&[one("ni"), one("hao")]), vec!["你好".to_string()]);
        assert!(
            lex.has_prefix(&[one("zhong")]),
            "a prefix of a longer entry is found"
        );
        assert!(
            !lex.has_prefix(&[one("xi")]),
            "a syllable that starts no entry is not found"
        );
    }
}
