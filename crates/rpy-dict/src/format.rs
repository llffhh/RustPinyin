//! Binary layout of `.rpylex` and `.rpyconv` (design.md C-26, C-27). Little-endian throughout.
//!
//! Header (16 bytes): magic (6 bytes, `RPYLEX` or `RPYCNV`), format version (u16 = 1),
//! xxh3-64 checksum of the body (u64). The body starts with the metadata, then the payload.
//! Every read goes through [`Reader`], which checks bounds, so a damaged file gives E-05.

use rpy_engine::{LexEntry, Syllable};
use xxhash_rust::xxh3::xxh3_64;

use crate::{DataKind, DictError, DictErrorKind, LexiconMeta};

pub const LEX_MAGIC: &[u8; 6] = b"RPYLEX";
pub const CNV_MAGIC: &[u8; 6] = b"RPYCNV";
pub const VERSION: u16 = 1;
pub const HEADER_LEN: usize = 16;

/// One entry record of a lexicon, decoded.
pub struct Record {
    pub text: String,
    pub syllables: Vec<Syllable>,
    pub weight: u32,
    pub last_used: Option<u64>,
}

fn corrupt(detail: &str) -> DictError {
    DictError::new(DictErrorKind::DataCorrupt, detail)
}

fn format_error(detail: &str) -> DictError {
    DictError::new(DictErrorKind::DataFormat, detail)
}

/// Little-endian writer for the body.
pub struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    pub fn new() -> Writer {
        Writer { buf: Vec::new() }
    }

    pub fn u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    pub fn u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn u64(&mut self, v: u64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    /// A string with a u16 length prefix.
    pub fn str16(&mut self, s: &str) -> Result<(), DictError> {
        let len =
            u16::try_from(s.len()).map_err(|_| format_error("string longer than 65535 bytes"))?;
        self.u16(len);
        self.buf.extend_from_slice(s.as_bytes());
        Ok(())
    }

    /// A string with a u32 length prefix.
    pub fn str32(&mut self, s: &str) -> Result<(), DictError> {
        let len = u32::try_from(s.len()).map_err(|_| format_error("string too long"))?;
        self.u32(len);
        self.buf.extend_from_slice(s.as_bytes());
        Ok(())
    }

    pub fn into_inner(self) -> Vec<u8> {
        self.buf
    }
}

impl Default for Writer {
    fn default() -> Self {
        Writer::new()
    }
}

/// Prepends the header to a finished body.
pub fn finish(magic: &[u8; 6], body: Vec<u8>) -> Vec<u8> {
    let sum = xxh3_64(&body);
    let mut out = Vec::with_capacity(HEADER_LEN + body.len());
    out.extend_from_slice(magic);
    out.extend_from_slice(&VERSION.to_le_bytes());
    out.extend_from_slice(&sum.to_le_bytes());
    out.extend_from_slice(&body);
    out
}

/// Bounds-checked little-endian reader over a whole file.
pub struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn at(data: &'a [u8], pos: usize) -> Reader<'a> {
        Reader { data, pos }
    }

    pub fn pos(&self) -> usize {
        self.pos
    }

    pub fn is_done(&self) -> bool {
        self.pos == self.data.len()
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], DictError> {
        let end = self
            .pos
            .checked_add(n)
            .filter(|e| *e <= self.data.len())
            .ok_or_else(|| corrupt("truncated file"))?;
        let s = &self.data[self.pos..end];
        self.pos = end;
        Ok(s)
    }

    pub fn u8(&mut self) -> Result<u8, DictError> {
        Ok(self.take(1)?[0])
    }

    pub fn u16(&mut self) -> Result<u16, DictError> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    pub fn u32(&mut self) -> Result<u32, DictError> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn u64(&mut self) -> Result<u64, DictError> {
        let b = self.take(8)?;
        let mut a = [0u8; 8];
        a.copy_from_slice(b);
        Ok(u64::from_le_bytes(a))
    }

    pub fn str16(&mut self) -> Result<&'a str, DictError> {
        let n = usize::from(self.u16()?);
        let b = self.take(n)?;
        std::str::from_utf8(b).map_err(|_| corrupt("string is not UTF-8"))
    }

    pub fn str32(&mut self) -> Result<&'a str, DictError> {
        let n = self.u32()? as usize;
        let b = self.take(n)?;
        std::str::from_utf8(b).map_err(|_| corrupt("string is not UTF-8"))
    }
}

pub fn write_meta(w: &mut Writer, meta: &LexiconMeta) -> Result<(), DictError> {
    w.u8(meta.kind.code());
    w.str32(&meta.id)?;
    w.str32(&meta.license)?;
    w.str32(&meta.source)
}

fn read_meta(r: &mut Reader<'_>) -> Result<LexiconMeta, DictError> {
    let code = r.u8()?;
    let kind = DataKind::from_code(code).ok_or_else(|| corrupt("unknown data kind"))?;
    Ok(LexiconMeta {
        kind,
        id: r.str32()?.to_string(),
        license: r.str32()?.to_string(),
        source: r.str32()?.to_string(),
    })
}

pub fn write_record(w: &mut Writer, e: &LexEntry) -> Result<(), DictError> {
    if e.syllables.is_empty() {
        return Err(format_error("entry without syllables"));
    }
    let count = u16::try_from(e.syllables.len()).map_err(|_| format_error("too many syllables"))?;
    w.str16(&e.text)?;
    w.u16(count);
    for s in &e.syllables {
        w.u16(s.index());
    }
    w.u32(e.weight);
    w.u8(u8::from(e.last_used.is_some()));
    w.u64(e.last_used.unwrap_or(0));
    Ok(())
}

pub fn read_record(r: &mut Reader<'_>) -> Result<Record, DictError> {
    let text = r.str16()?;
    if text.is_empty() {
        return Err(corrupt("empty entry text"));
    }
    let count = usize::from(r.u16()?);
    if count == 0 {
        return Err(corrupt("entry without syllables"));
    }
    let mut syllables = Vec::with_capacity(count);
    for _ in 0..count {
        let idx = r.u16()?;
        syllables
            .push(Syllable::from_index(idx).ok_or_else(|| corrupt("syllable index out of range"))?);
    }
    let weight = r.u32()?;
    let flag = r.u8()?;
    let last = r.u64()?;
    let last_used = match flag {
        0 => None,
        1 => Some(last),
        _ => return Err(corrupt("bad last_used flag")),
    };
    Ok(Record {
        text: text.to_string(),
        syllables,
        weight,
        last_used,
    })
}

fn check_header(data: &[u8], magic: &[u8; 6]) -> Result<(), DictError> {
    if data.len() < HEADER_LEN || &data[..6] != magic {
        return Err(DictError::new(DictErrorKind::DataFormat, "wrong magic"));
    }
    let version = u16::from_le_bytes([data[6], data[7]]);
    if version != VERSION {
        return Err(DictError::new(
            DictErrorKind::DataFormat,
            format!("unsupported format version {version}"),
        ));
    }
    Ok(())
}

/// Checks the header and reads the lexicon metadata and the entry count.
/// Returns the metadata, the entry count, and the offset of the first record.
pub fn read_lex_header(data: &[u8]) -> Result<(LexiconMeta, usize, usize), DictError> {
    check_header(data, LEX_MAGIC)?;
    let mut r = Reader::at(data, HEADER_LEN);
    let meta = read_meta(&mut r)?;
    let count = r.u32()? as usize;
    Ok((meta, count, r.pos()))
}

/// Checks the header and reads the converter metadata. Returns the metadata and the offset of the payload.
pub fn read_cnv_header(data: &[u8]) -> Result<(LexiconMeta, usize), DictError> {
    check_header(data, CNV_MAGIC)?;
    let mut r = Reader::at(data, HEADER_LEN);
    let meta = read_meta(&mut r)?;
    Ok((meta, r.pos()))
}

/// C-26: recomputes the body checksum and compares it with the header.
pub fn verify_checksum(data: &[u8]) -> Result<(), DictError> {
    if data.len() < HEADER_LEN {
        return Err(corrupt("truncated header"));
    }
    let mut stored = [0u8; 8];
    stored.copy_from_slice(&data[8..16]);
    if u64::from_le_bytes(stored) == xxh3_64(&data[HEADER_LEN..]) {
        Ok(())
    } else {
        Err(corrupt("checksum mismatch"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_body() -> Vec<u8> {
        let mut w = Writer::new();
        w.u8(7);
        w.u16(513);
        w.u32(70_000);
        w.u64(1 << 40);
        w.str16("你好").unwrap();
        w.str32("abc").unwrap();
        w.into_inner()
    }

    #[test]
    fn writer_and_reader_round_trip_every_field() {
        let bytes = sample_body();
        let mut r = Reader::at(&bytes, 0);
        assert_eq!(r.u8().unwrap(), 7);
        assert_eq!(r.u16().unwrap(), 513);
        assert_eq!(r.u32().unwrap(), 70_000);
        assert_eq!(r.u64().unwrap(), 1 << 40);
        assert_eq!(r.str16().unwrap(), "你好");
        assert_eq!(r.str32().unwrap(), "abc");
        assert!(r.is_done());
    }

    #[test]
    fn str16_rejects_a_string_longer_than_its_prefix_allows() {
        let mut w = Writer::new();
        assert!(w.str16(&"a".repeat(65_536)).is_err());
        assert!(w.str16(&"a".repeat(65_535)).is_ok());
    }

    #[test]
    fn reader_refuses_to_read_past_the_end() {
        let mut r = Reader::at(&[1u8], 0);
        assert!(r.u16().is_err());
    }

    #[test]
    fn an_intact_file_passes_the_checksum_and_a_flipped_byte_fails_it() {
        let file = finish(LEX_MAGIC, sample_body());
        assert!(verify_checksum(&file).is_ok());
        let mut damaged = file.clone();
        let last = damaged.len() - 1;
        damaged[last] ^= 0x01;
        let err = verify_checksum(&damaged).unwrap_err();
        assert_eq!(err.code(), "E-05");
    }

    #[test]
    fn a_truncated_header_fails_the_checksum() {
        assert_eq!(verify_checksum(&[0u8; 4]).unwrap_err().code(), "E-05");
    }

    #[test]
    fn headers_must_carry_the_right_magic_and_version() {
        let lex = finish(LEX_MAGIC, Vec::new());
        assert!(
            read_cnv_header(&lex).is_err(),
            "a lexicon is not a converter"
        );

        let mut newer = finish(CNV_MAGIC, Vec::new());
        newer[6..8].copy_from_slice(&(VERSION + 1).to_le_bytes());
        assert_eq!(read_cnv_header(&newer).unwrap_err().code(), "E-04");

        assert!(read_lex_header(&[0u8; 3]).is_err());
    }
}
