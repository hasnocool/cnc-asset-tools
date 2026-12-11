//! Reader for C&C Remastered MEG archives (`MAPS.MEG`, `MOVIES.MEG`).
//!
//! Layout (all integers little-endian), proven against a real `MAPS.MEG`:
//!
//! - 24-byte header: `u32` magic0 (`0xFFFFFFFF`), `u32` magic1
//!   (`0x3F7D70A4`), `u32` data_start, `u32` count, `u32` count duplicate,
//!   `u32` name_table_bytes.
//! - Name table at offset 24, `name_table_bytes` long: `count` entries of
//!   `u16` length followed by that many ASCII bytes (backslash paths such
//!   as `DATA\ART\MAPS\MOBIUS_BASE_MAP.TED`).
//! - Metadata at offset `24 + name_table_bytes`: `count` records of 20
//!   bytes — `u16` lead, `u32` hash, `u32` index, `u32` size, `u32`
//!   offset, `u16` trail. The lead/hash/trail fields are preserved raw
//!   and not interpreted.
//! - Entry blobs at their absolute file `offset`, `size` bytes long.
//!   `data_start` is where the first blob normally begins (right after
//!   the metadata); blob offsets are authoritative.
//!
//! Entry payloads are returned raw by [`MegArchive::read`]. CH payloads
//! can additionally be byte-decoded with [`decode_ch`], and MOBIUS-class
//! TED files structurally parsed with [`parse_ted`] (chunk 1 records,
//! chunk 2 records and unnamed planes, chunks 3-5 raw or as `u32` pairs).
//! TED semantics (what the decoded chunk payloads and planes mean) are
//! not interpreted here.

use std::path::Path;

/// One entry in a MEG archive. `lead`, `hash` and `trail` are the raw
/// metadata fields whose meaning is unknown; they are preserved verbatim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MegEntry {
    pub name: String,
    pub size: u32,
    pub offset: u32,
    pub index: u32,
    /// Raw first metadata field (u16), not interpreted.
    pub lead: u16,
    /// Raw second metadata field (u32), not interpreted.
    pub hash: u32,
    /// Raw last metadata field (u16), not interpreted.
    pub trail: u16,
}

#[derive(Debug)]
pub enum MegError {
    /// A section extends past the end of the input. `section` names the
    /// part that was truncated (header, name table, metadata, or an
    /// entry's blob).
    Truncated {
        section: String,
        offset: usize,
        needed: usize,
        len: usize,
    },
    /// Header magic fields differ from `0xFFFFFFFF` / `0x3F7D70A4`.
    BadMagic { first: u32, second: u32 },
    /// The duplicated entry-count header field disagrees with the count.
    CountMismatch { count: u32, duplicate: u32 },
    /// A name-table entry is not valid UTF-8 (names are ASCII).
    InvalidName { index: usize, offset: usize },
    /// Reading the file failed.
    Io(std::io::Error),
    /// CH input extends past the end of the buffer: a header or segment
    /// at `offset` needs `needed` bytes but the input is `len` bytes.
    /// Also used for a trailing remainder shorter than a chunk header.
    ChTruncated {
        offset: usize,
        needed: usize,
        len: usize,
    },
    /// CH input does not start with the `CH` magic.
    ChBadMagic { magic: [u8; 2] },
    /// A CH segment failed to inflate.
    ChInflate { offset: usize, message: String },
    /// TED chunk count is not the supported MOBIUS-class layout
    /// (exactly 5 chunks, as produced by [`decode_ch`]).
    UnsupportedTedLayout { chunks: usize },
    /// A TED chunk extends past its end: chunk `chunk` (1-based, in
    /// [`decode_ch`] order) at `offset` needs `needed` bytes but the
    /// chunk is `len` bytes.
    TedTruncated {
        chunk: usize,
        offset: usize,
        needed: usize,
        len: usize,
    },
    /// ALO input extends past its end: at `offset` needs `needed`
    /// bytes but the input is `len` bytes.
    AloTruncated {
        offset: usize,
        needed: usize,
        len: usize,
    },
    /// ALO nesting exceeds [`MAX_ALO_DEPTH`]: a node was found at
    /// `depth` (root depth is 0).
    AloTooDeep { depth: usize },
    /// ALO node count exceeds [`MAX_ALO_NODES`].
    AloTooManyNodes { count: usize },
}

impl std::fmt::Display for MegError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            MegError::Truncated {
                section,
                offset,
                needed,
                len,
            } => write!(
                f,
                "MEG {section} truncated: need {needed} bytes at offset {offset}, file is {len} bytes"
            ),
            MegError::BadMagic { first, second } => write!(
                f,
                "bad MEG magic: header fields 0x{first:08X} 0x{second:08X} (expected 0xFFFFFFFF 0x3F7D70A4)"
            ),
            MegError::CountMismatch { count, duplicate } => write!(
                f,
                "MEG entry count mismatch: count {count}, duplicate {duplicate}"
            ),
            MegError::InvalidName { index, offset } => {
                write!(f, "MEG entry {index} name at offset {offset} is not valid UTF-8")
            }
            MegError::Io(e) => write!(f, "MEG io error: {e}"),
            MegError::ChTruncated { offset, needed, len } => write!(
                f,
                "CH truncated: need {needed} bytes at offset {offset}, input is {len} bytes"
            ),
            MegError::ChBadMagic { magic } => write!(
                f,
                "bad CH magic: 0x{:02X} 0x{:02X} (expected 'CH')",
                magic[0], magic[1]
            ),
            MegError::ChInflate { offset, message } => {
                write!(f, "CH inflate failed at offset {offset}: {message}")
            }
            MegError::UnsupportedTedLayout { chunks } => write!(
                f,
                "unsupported TED layout: {chunks} chunks (expected 5, MOBIUS-class)"
            ),
            MegError::TedTruncated {
                chunk,
                offset,
                needed,
                len,
            } => write!(
                f,
                "TED chunk {chunk} truncated: need {needed} bytes at offset {offset}, chunk is {len} bytes"
            ),
            MegError::AloTruncated { offset, needed, len } => write!(
                f,
                "ALO truncated: need {needed} bytes at offset {offset}, input is {len} bytes"
            ),
            MegError::AloTooDeep { depth } => write!(
                f,
                "ALO nesting too deep: depth {depth} (max {MAX_ALO_DEPTH})"
            ),
            MegError::AloTooManyNodes { count } => write!(
                f,
                "ALO too many nodes: {count} (max {MAX_ALO_NODES})"
            ),
        }
    }
}

impl std::error::Error for MegError {}

/// A parsed MEG archive: the raw file bytes plus the entry table.
/// Entry blobs are borrowed from `bytes` by [`MegArchive::read`] and
/// [`MegArchive::read_index`]; payloads are returned undecoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MegArchive {
    bytes: Vec<u8>,
    entries: Vec<MegEntry>,
}
const HEADER_LEN: usize = 24;
const METADATA_LEN: usize = 20;

/// Maximum decoded bytes accepted from a single CH segment.
pub const MAX_CH_SEGMENT_OUTPUT: usize = 64 * 1024 * 1024;

/// Maximum total decoded bytes accepted from a whole CH payload
/// (all chunks and segments combined).
pub const MAX_CH_TOTAL_OUTPUT: usize = 256 * 1024 * 1024;

fn truncated(section: impl Into<String>, offset: usize, needed: usize, len: usize) -> MegError {
    MegError::Truncated {
        section: section.into(),
        offset,
        needed,
        len,
    }
}

fn u16le(bytes: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([bytes[off], bytes[off + 1]])
}

fn u32le(bytes: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
}

impl MegArchive {
    /// Read and parse the MEG archive at `path`.
    pub fn open(path: &Path) -> Result<Self, MegError> {
        let bytes = std::fs::read(path).map_err(MegError::Io)?;
        Self::from_bytes(bytes)
    }

    /// Parse a MEG archive from in-memory bytes.
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self, MegError> {
        let len = bytes.len();
        if len < HEADER_LEN {
            return Err(truncated("header", 0, HEADER_LEN, len));
        }
        let first = u32le(&bytes, 0);
        let second = u32le(&bytes, 4);
        if first != 0xFFFF_FFFF || second != 0x3F7D_70A4 {
            return Err(MegError::BadMagic { first, second });
        }
        let data_start = u32le(&bytes, 8) as usize;
        let count = u32le(&bytes, 12);
        let duplicate = u32le(&bytes, 16);
        let name_table_bytes = u32le(&bytes, 20) as usize;
        if count != duplicate {
            return Err(MegError::CountMismatch { count, duplicate });
        }
        if data_start > len {
            return Err(truncated("data start", data_start, 0, len));
        }
        let name_table_start = HEADER_LEN;
        let name_table_end = name_table_start
            .checked_add(name_table_bytes)
            .ok_or_else(|| truncated("name table", name_table_start, name_table_bytes, len))?;
        if name_table_end > len {
            return Err(truncated(
                "name table",
                name_table_start,
                name_table_bytes,
                len,
            ));
        }
        let mut names: Vec<String> = Vec::new();
        let mut pos = name_table_start;
        for index in 0..count as usize {
            if pos + 2 > name_table_end {
                return Err(truncated(
                    format!("name table entry {index} length"),
                    pos,
                    2,
                    len,
                ));
            }
            let name_len = u16le(&bytes, pos) as usize;
            let name_start = pos + 2;
            let name_end = name_start.checked_add(name_len).ok_or_else(|| {
                truncated(
                    format!("name table entry {index}"),
                    name_start,
                    name_len,
                    len,
                )
            })?;
            if name_end > name_table_end {
                return Err(truncated(
                    format!("name table entry {index}"),
                    name_start,
                    name_len,
                    len,
                ));
            }
            let name = std::str::from_utf8(&bytes[name_start..name_end])
                .map_err(|_| MegError::InvalidName {
                    index,
                    offset: name_start,
                })?
                .to_string();
            names.push(name);
            pos = name_end;
        }
        let metadata_start = name_table_end;
        let metadata_bytes = (count as usize)
            .checked_mul(METADATA_LEN)
            .ok_or_else(|| truncated("metadata", metadata_start, METADATA_LEN, len))?;
        let metadata_end = metadata_start
            .checked_add(metadata_bytes)
            .ok_or_else(|| truncated("metadata", metadata_start, metadata_bytes, len))?;
        if metadata_end > len {
            return Err(truncated("metadata", metadata_start, metadata_bytes, len));
        }
        let mut entries: Vec<MegEntry> = Vec::with_capacity(names.len());
        for (i, name) in names.into_iter().enumerate() {
            let m = metadata_start + i * METADATA_LEN;
            let lead = u16le(&bytes, m);
            let hash = u32le(&bytes, m + 2);
            let index = u32le(&bytes, m + 6);
            let size = u32le(&bytes, m + 10);
            let offset = u32le(&bytes, m + 14);
            let trail = u16le(&bytes, m + 18);
            let end = (offset as usize)
                .checked_add(size as usize)
                .ok_or_else(|| {
                    truncated(
                        format!("entry '{name}' data"),
                        offset as usize,
                        size as usize,
                        len,
                    )
                })?;
            if end > len {
                return Err(truncated(
                    format!("entry '{name}' data"),
                    offset as usize,
                    size as usize,
                    len,
                ));
            }
            entries.push(MegEntry {
                name,
                size,
                offset,
                index,
                lead,
                hash,
                trail,
            });
        }
        Ok(Self { bytes, entries })
    }

    /// All entries, in name-table/metadata order.
    pub fn entries(&self) -> &[MegEntry] {
        &self.entries
    }

    /// Raw blob for `name`: exact match first, then ASCII
    /// case-insensitive match. Names are backslash paths; no separator
    /// normalization is done, so `DATA\X.TED` and `DATA/X.TED` differ.
    /// Returns `None` when no entry matches.
    pub fn read(&self, name: &str) -> Option<&[u8]> {
        let entry = self.entries.iter().find(|e| e.name == name).or_else(|| {
            self.entries
                .iter()
                .find(|e| e.name.eq_ignore_ascii_case(name))
        })?;
        self.read_entry(entry)
    }

    /// Raw blob for the entry at position `i` in [`Self::entries`].
    /// Returns `None` when `i` is out of range.
    pub fn read_index(&self, i: usize) -> Option<&[u8]> {
        self.entries.get(i).and_then(|e| self.read_entry(e))
    }

    fn read_entry(&self, entry: &MegEntry) -> Option<&[u8]> {
        let start = entry.offset as usize;
        let end = start.checked_add(entry.size as usize)?;
        self.bytes.get(start..end)
    }
}

/// Byte-level decoder for CH payloads (e.g. `.TED` map data and `.CH`
/// movie data extracted from a MEG archive).
///
/// This decodes bytes only: the meaning of the decoded chunk payloads
/// (TED semantics) is not interpreted and remains blocked on further
/// format work.
///
/// Layout (all integers little-endian), proven against a real MOBIUS
/// `.TED` (3525 bytes) and a real MODELS `.ALO` blob (238 bytes):
///
/// - First chunk: 36-byte header starting with magic `CH` and version
///   bytes `02 01`. The `u32` fields at offsets 16, 24 and 32 are the
///   compressed lengths of up to three segments stored sequentially
///   from offset 36 (MOBIUS: 48 and 15, third absent; MODELS: 202,
///   others absent). The fields at offsets 12, 20 and 28 (8; 56 or 0;
///   0 in the samples) are consistent with segment start offsets
///   relative to byte 28 but are not relied on. Each segment is an
///   independent zlib stream (`78 9C` header, sync-flush terminated
///   with `00 00 FF FF`, no Adler-32 and no final block); the header
///   is stripped and the rest raw-inflated. The first chunk's decoded
///   payload is the concatenation of its segments.
/// - Following chunks: 20-byte header of five `u32` fields
///   `[hash, 0, seg_a_len, seg_a_len_dup, seg_b_len]`, followed by
///   segment A (`seg_a_len` bytes) and segment B (`seg_b_len` bytes),
///   each a raw DEFLATE stream (no zlib header), sync-flush
///   terminated. The fourth field repeats the third in every observed
///   chunk and is not interpreted. Either segment may be absent
///   (length 0). The chunk's decoded payload is A concatenated
///   with B.
/// - An all-zero 20-byte header terminates the chunk sequence
///   (observed in MOBIUS after its fifth chunk, followed by 12
///   trailing bytes); any bytes after it are ignored.
///
/// Decoded output is capped per segment ([`MAX_CH_SEGMENT_OUTPUT`])
/// and in total ([`MAX_CH_TOTAL_OUTPUT`]); exceeding either is
/// [`MegError::ChInflate`]. A segment is accepted only if inflation
/// ends at stream end or with the sync-flush terminator
/// `00 00 FF FF` as its last consumed bytes; otherwise it is a
/// truncated-segment `ChInflate` error. The zlib header is stripped
/// only from first-chunk segments.
///
/// Returns one decoded payload per chunk, in file order.
pub fn decode_ch(bytes: &[u8]) -> Result<Vec<Vec<u8>>, MegError> {
    decode_ch_capped(bytes, MAX_CH_SEGMENT_OUTPUT, MAX_CH_TOTAL_OUTPUT)
}

fn decode_ch_capped(
    bytes: &[u8],
    segment_cap: usize,
    total_cap: usize,
) -> Result<Vec<Vec<u8>>, MegError> {
    if bytes.len() < 2 {
        return Err(MegError::ChTruncated {
            offset: 0,
            needed: 2,
            len: bytes.len(),
        });
    }
    if bytes[0] != b'C' || bytes[1] != b'H' {
        return Err(MegError::ChBadMagic {
            magic: [bytes[0], bytes[1]],
        });
    }
    if bytes.len() < CH_FIRST_HEADER_LEN {
        return Err(MegError::ChTruncated {
            offset: 0,
            needed: CH_FIRST_HEADER_LEN,
            len: bytes.len(),
        });
    }
    let mut chunks: Vec<Vec<u8>> = Vec::new();
    let mut pos = CH_FIRST_HEADER_LEN;
    let mut total_output: usize = 0;
    let mut first: Vec<u8> = Vec::new();
    for len_offset in [16usize, 24, 32] {
        let seg_len = u32le(bytes, len_offset) as usize;
        if seg_len == 0 {
            continue;
        }
        let seg = take_segment(bytes, pos, seg_len)?;
        let cap = segment_cap.min(total_cap - total_output);
        let decoded = inflate_segment(seg, pos, true, cap)?;
        total_output += decoded.len();
        first.extend(decoded);
        pos += seg_len;
    }
    chunks.push(first);
    while pos < bytes.len() {
        let remaining = bytes.len() - pos;
        if remaining < CH_FOLLOWING_HEADER_LEN {
            return Err(MegError::ChTruncated {
                offset: pos,
                needed: CH_FOLLOWING_HEADER_LEN,
                len: bytes.len(),
            });
        }
        if bytes[pos..pos + CH_FOLLOWING_HEADER_LEN]
            .iter()
            .all(|b| *b == 0)
        {
            break;
        }
        let seg_a_len = u32le(bytes, pos + 8) as usize;
        let seg_b_len = u32le(bytes, pos + 16) as usize;
        pos += CH_FOLLOWING_HEADER_LEN;
        let mut chunk: Vec<u8> = Vec::new();
        for seg_len in [seg_a_len, seg_b_len] {
            if seg_len == 0 {
                continue;
            }
            let seg = take_segment(bytes, pos, seg_len)?;
            let cap = segment_cap.min(total_cap - total_output);
            let decoded = inflate_segment(seg, pos, false, cap)?;
            total_output += decoded.len();
            chunk.extend(decoded);
            pos += seg_len;
        }
        chunks.push(chunk);
    }
    Ok(chunks)
}

/// One variable-length record in a TED chunk: `u8 id`, `u8 len`, then
/// `len` payload bytes. Ids are preserved raw; their meanings are not
/// interpreted here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TedRecord {
    pub id: u8,
    pub payload: Vec<u8>,
}

/// One plane in TED chunk 2: `width * height` raw bytes following a
/// plane descriptor (see [`parse_ted`]). Planes are unnamed: which
/// plane carries height or any other meaning is not known (see
/// [`parse_ted`]). `fill` is `Some(b)` when every byte equals `b`,
/// else `None`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TedPlane {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
    pub fill: Option<u8>,
}

/// Structural parse of a MOBIUS-class TED file. See [`parse_ted`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TedFile {
    /// Chunk 1 records, excluding the `(0, 0)` terminator. Bytes after
    /// the terminator (the trailer) are ignored.
    pub header_records: Vec<TedRecord>,
    /// Chunk 2 planes, in file order, across all plane descriptors.
    pub planes: Vec<TedPlane>,
    /// Chunk 3 as two little-endian `u32`s.
    pub chunk3: [u32; 2],
    /// Chunk 4 preserved raw.
    pub chunk4_raw: Vec<u8>,
    /// Chunk 5 as two little-endian `u32`s.
    pub chunk5: [u32; 2],
    /// Chunk 2 variable-length records outside planes (including the
    /// records before the first descriptor and after the last plane),
    /// in file order. Plane descriptor records are not included.
    pub objects: Vec<TedRecord>,
}

/// Record at `pos`: `(id, end)` where `end` is just past the payload.
/// `None` when the header or payload extends past `bytes`.
fn ted_record_at(bytes: &[u8], pos: usize) -> Option<(u8, usize)> {
    let header = bytes.get(pos..pos.checked_add(2)?)?;
    let end = pos.checked_add(2)?.checked_add(header[1] as usize)?;
    if end > bytes.len() {
        return None;
    }
    Some((header[0], end))
}

/// Plane descriptor at `pos`: five records with ids 0, 1, 2, 3, 4, each
/// `len` 4, payloads `[1, width, height, 40.0f32 bits,
/// 0.048828125f32 bits]` as little-endian `u32`s. Width and height are
/// taken from records 1 and 2 generically; the other fields must match
/// exactly. Returns `(width, height, end)`; `None` when the bytes at
/// `pos` are not a descriptor (including zero dimensions or a
/// `width * height` that overflows `usize`).
fn ted_descriptor_at(bytes: &[u8], pos: usize) -> Option<(u32, u32, usize)> {
    let mut values = [0u32; 5];
    let mut cur = pos;
    for (expected_id, value) in values.iter_mut().enumerate() {
        let (id, end) = ted_record_at(bytes, cur)?;
        if id != expected_id as u8 || end - cur != 6 {
            return None;
        }
        *value = u32le(bytes, cur + 2);
        cur = end;
    }
    if values[0] != 1
        || values[3] != 40.0f32.to_bits()
        || values[4] != 0.048828125f32.to_bits()
        || values[1] == 0
        || values[2] == 0
        || (values[1] as usize)
            .checked_mul(values[2] as usize)
            .is_none()
    {
        return None;
    }
    Some((values[1], values[2], cur))
}

/// Whether a variable-record block resumes at `start`: records parse
/// from `start` exactly to the end of `bytes`. The first record must
/// not be the empty `(0, 0)` record, so a zero-filled plane is not
/// mistaken for a block of empty records. Used only at plane
/// boundaries (see [`parse_ted`]).
///
/// Memoized suffix DP: `memo[pos]` is whether records parse from
/// `pos` exactly to the end of `bytes`. Each record-boundary offset
/// is resolved once, so repeated plane-boundary checks in chunk 2
/// stay linear overall instead of rescanning to the chunk end at
/// every boundary. The empty-first-record exclusion applies only
/// at `start`, not at suffix offsets.
fn ted_var_block_resumes_memo(
    bytes: &[u8],
    start: usize,
    memo: &mut std::collections::HashMap<usize, bool>,
) -> bool {
    if start >= bytes.len() {
        return false;
    }
    let mut path: Vec<usize> = Vec::new();
    let mut pos = start;
    let result = loop {
        if pos == bytes.len() {
            break true;
        }
        if let Some(&v) = memo.get(&pos) {
            break v;
        }
        path.push(pos);
        let Some((_, end)) = ted_record_at(bytes, pos) else {
            break false;
        };
        pos = end;
    };
    for p in path {
        memo.insert(p, result);
    }
    if !result {
        return false;
    }
    match ted_record_at(bytes, start) {
        Some((id, end)) => !(id == 0 && end == start + 2),
        None => false,
    }
}

/// Chunk 1: variable records until the `(0, 0)` terminator (excluded).
/// Bytes after the terminator are the trailer and are ignored (in
/// MOBIUS: `u16` 0 and `u32` 49). A record extending past the chunk is
/// [`MegError::TedTruncated`].
fn parse_ted_chunk1(bytes: &[u8]) -> Result<Vec<TedRecord>, MegError> {
    let mut records = Vec::new();
    let mut pos = 0;
    while pos < bytes.len() {
        let Some((id, end)) = ted_record_at(bytes, pos) else {
            let needed = if pos + 2 > bytes.len() {
                2
            } else {
                2 + bytes[pos + 1] as usize
            };
            return Err(MegError::TedTruncated {
                chunk: 1,
                offset: pos,
                needed,
                len: bytes.len(),
            });
        };
        if id == 0 && end == pos + 2 {
            break;
        }
        records.push(TedRecord {
            id,
            payload: bytes[pos + 2..end].to_vec(),
        });
        pos = end;
    }
    Ok(records)
}

/// Chunk 2: scan variable records in order, collecting them into
/// `objects`, except that a plane descriptor switches to plane mode:
/// repeatedly take `width * height` bytes as one plane. Plane mode
/// ends at a plane boundary when a descriptor parses there, when a
/// variable-record block resumes there ([`ted_var_block_resumes_memo`]), or
/// when fewer than `width * height` bytes remain. Descriptor records
/// themselves are not collected. Scanning stops at the first record
/// whose header or payload extends past the chunk; remaining bytes are
/// not represented (in MOBIUS the tail after the last plane contains
/// non-record data, so record framing eventually overruns). In chunk 2
/// `(0, 0)` is an ordinary empty record, not a terminator: MOBIUS has
/// a long zero run there followed by more records.
fn parse_ted_chunk2(bytes: &[u8], planes: &mut Vec<TedPlane>, objects: &mut Vec<TedRecord>) {
    let mut resumes_memo: std::collections::HashMap<usize, bool> = std::collections::HashMap::new();
    let mut pos = 0;
    while pos < bytes.len() {
        if let Some((width, height, end)) = ted_descriptor_at(bytes, pos) {
            pos = end;
            let plane_size = width as usize * height as usize;
            let mut group_planes = 0;
            while plane_size <= bytes.len() - pos {
                if ted_descriptor_at(bytes, pos).is_some()
                    || (group_planes > 0
                        && ted_var_block_resumes_memo(bytes, pos, &mut resumes_memo))
                {
                    break;
                }
                let data = bytes[pos..pos + plane_size].to_vec();
                let fill = if data.iter().all(|&b| b == data[0]) {
                    Some(data[0])
                } else {
                    None
                };
                planes.push(TedPlane {
                    width,
                    height,
                    data,
                    fill,
                });
                pos += plane_size;
                group_planes += 1;
            }
            continue;
        }
        let Some((id, end)) = ted_record_at(bytes, pos) else {
            break;
        };
        objects.push(TedRecord {
            id,
            payload: bytes[pos + 2..end].to_vec(),
        });
        pos = end;
    }
}

/// Two little-endian `u32`s from the start of a chunk; extra bytes are
/// ignored. Fewer than 8 bytes is [`MegError::TedTruncated`].
fn ted_two_u32(chunk: &[u8], chunk_no: usize) -> Result<[u32; 2], MegError> {
    if chunk.len() < 8 {
        return Err(MegError::TedTruncated {
            chunk: chunk_no,
            offset: 0,
            needed: 8,
            len: chunk.len(),
        });
    }
    Ok([u32le(chunk, 0), u32le(chunk, 4)])
}

/// Structural parse of TED chunks as returned by [`decode_ch`].
///
/// Only the MOBIUS-class layout is supported: exactly 5 chunks
/// (MOBIUS decoded sizes `[57, 1954686, 8, 376, 8]`). Any other chunk
/// count is [`MegError::UnsupportedTedLayout`].
///
/// Structure measured on MOBIUS, semantics blocked: chunk 1 is
/// variable records ending at a `(0, 0)` terminator (trailer ignored);
/// chunk 2 interleaves variable records with plane descriptors
/// (MOBIUS: 4 descriptors, each 311x311, followed by 10, 4, 3 and 3
/// planes respectively, 20 planes total, every plane uniform fill 0
/// or 255 in this file) and a final record block; chunk 3 is
/// `[140, 0]` and chunk 5 is `[8000, 0]` as `u32` pairs; chunk 4 is
/// preserved raw. Because the MOBIUS planes are uniform, which plane
/// is height or anything else cannot be determined from this file, so
/// planes are returned unnamed and in file order only.
///
/// Plane-count rule and limitation: after a descriptor, the first
/// plane is always consumed (unless a descriptor follows immediately).
/// Further planes of `width * height` bytes are consumed until, at a
/// plane boundary, a descriptor parses, a variable-record block
/// resumes (records parse exactly to the end of the chunk), or fewer
/// than `width * height` bytes remain. Plane
/// data that happens to frame as records ending exactly at the chunk
/// end would be misread as a record block, and a record block of at
/// least `width * height` bytes that does not frame exactly to the
/// chunk end would be misread as plane data. This ambiguity is
/// inherent in the format as
/// measured; no semantic naming is attempted.
pub fn parse_ted_chunks(chunks: &[Vec<u8>]) -> Result<TedFile, MegError> {
    if chunks.len() != 5 {
        return Err(MegError::UnsupportedTedLayout {
            chunks: chunks.len(),
        });
    }
    let header_records = parse_ted_chunk1(&chunks[0])?;
    let mut planes = Vec::new();
    let mut objects = Vec::new();
    parse_ted_chunk2(&chunks[1], &mut planes, &mut objects);
    Ok(TedFile {
        header_records,
        planes,
        chunk3: ted_two_u32(&chunks[2], 3)?,
        chunk4_raw: chunks[3].clone(),
        chunk5: ted_two_u32(&chunks[4], 5)?,
        objects,
    })
}

/// Structural parse of a TED file: [`decode_ch`] then
/// [`parse_ted_chunks`]. See [`parse_ted_chunks`] for the measured
/// structure, the plane-count rule, and why planes are unnamed.
pub fn parse_ted(bytes: &[u8]) -> Result<TedFile, MegError> {
    parse_ted_chunks(&decode_ch(bytes)?)
}

/// Maximum ALO nesting depth accepted by [`parse_alo`] (root depth 0).
pub const MAX_ALO_DEPTH: usize = 64;

/// Maximum total ALO nodes accepted by [`parse_alo`].
pub const MAX_ALO_NODES: usize = 100_000;

/// Kind of an ALO node: a leaf carrying raw payload bytes, or a
/// container carrying child nodes inline. See [`parse_alo`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AloKind {
    Leaf(Vec<u8>),
    Container(Vec<AloNode>),
}

/// One ALO node: a `u32` id plus its leaf payload or container
/// children. Id semantics beyond the names readable via
/// [`alo_node_name`] are not interpreted (see [`parse_alo`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AloNode {
    pub id: u32,
    pub kind: AloKind,
}

/// Structural parse of a CH-decoded ALO payload (e.g. from
/// [`decode_ch`] on a MODELS `.ALO` entry).
///
/// Framing measured on a real 629-byte decoded ALO sample, which
/// parses exactly to EOF: each node is `u32` id followed by `u32`
/// word (both little-endian). If `word & 0x8000_0000` is set the
/// node is a container whose child count is `word & 0x7FFF_FFFF`,
/// with that many child nodes stored inline immediately after the
/// header. Otherwise the node is a leaf and `word & 0x7FFF_FFFF`
/// payload bytes follow the header. The sample has two top-level
/// containers: id 512 with 5 children (513 leaf of 128 bytes, then
/// four id-514 containers each holding a 515 name leaf and a 518
/// leaf of 60 bytes) and id 1536 with 1 child (1537 leaf of 83
/// bytes). The file is therefore parsed as a forest: top-level
/// nodes are returned in file order until EOF (empty input yields
/// an empty forest).
///
/// Node-id semantics beyond the names readable via
/// [`alo_node_name`] are blocked: ids are preserved raw and not
/// interpreted, and leaf payloads other than name leaves are
/// returned undecoded.
///
/// Errors: a header or payload extending past the input is
/// [`MegError::AloTruncated`]; nesting at or beyond
/// [`MAX_ALO_DEPTH`] is [`MegError::AloTooDeep`]; more than
/// [`MAX_ALO_NODES`] total nodes is [`MegError::AloTooManyNodes`].
pub fn parse_alo(bytes: &[u8]) -> Result<Vec<AloNode>, MegError> {
    let mut roots = Vec::new();
    let mut pos = 0usize;
    let mut count = 0usize;
    while pos < bytes.len() {
        roots.push(parse_alo_node(bytes, &mut pos, 0, &mut count)?);
    }
    Ok(roots)
}

fn parse_alo_node(
    bytes: &[u8],
    pos: &mut usize,
    depth: usize,
    count: &mut usize,
) -> Result<AloNode, MegError> {
    if depth >= MAX_ALO_DEPTH {
        return Err(MegError::AloTooDeep { depth });
    }
    *count += 1;
    if *count > MAX_ALO_NODES {
        return Err(MegError::AloTooManyNodes { count: *count });
    }
    let header_offset = *pos;
    if bytes.len() - *pos < 8 {
        return Err(MegError::AloTruncated {
            offset: header_offset,
            needed: 8,
            len: bytes.len(),
        });
    }
    let id = u32le(bytes, *pos);
    let word = u32le(bytes, *pos + 4);
    *pos += 8;
    let low = (word & 0x7FFF_FFFF) as usize;
    if word & 0x8000_0000 != 0 {
        let mut children = Vec::new();
        for _ in 0..low {
            children.push(parse_alo_node(bytes, pos, depth + 1, count)?);
        }
        Ok(AloNode {
            id,
            kind: AloKind::Container(children),
        })
    } else {
        let payload_offset = *pos;
        if bytes.len() - *pos < low {
            return Err(MegError::AloTruncated {
                offset: payload_offset,
                needed: low,
                len: bytes.len(),
            });
        }
        let payload = bytes[*pos..*pos + low].to_vec();
        *pos += low;
        Ok(AloNode {
            id,
            kind: AloKind::Leaf(payload),
        })
    }
}

/// Name carried by an ALO leaf, if any: payloads shaped as `u16`
/// little-endian length followed by that many bytes, where the
/// length equals `payload.len() - 2` and the bytes are valid UTF-8.
/// Returns `None` for containers and for every other leaf.
pub fn alo_node_name(node: &AloNode) -> Option<String> {
    let AloKind::Leaf(payload) = &node.kind else {
        return None;
    };
    if payload.len() < 2 {
        return None;
    }
    let name_len = u16le(payload, 0) as usize;
    if name_len != payload.len() - 2 {
        return None;
    }
    std::str::from_utf8(&payload[2..]).ok().map(str::to_owned)
}

const CH_FIRST_HEADER_LEN: usize = 36;
const CH_FOLLOWING_HEADER_LEN: usize = 20;

fn take_segment(bytes: &[u8], offset: usize, needed: usize) -> Result<&[u8], MegError> {
    let end = offset.checked_add(needed).ok_or(MegError::ChTruncated {
        offset,
        needed,
        len: bytes.len(),
    })?;
    bytes.get(offset..end).ok_or(MegError::ChTruncated {
        offset,
        needed,
        len: bytes.len(),
    })
}

fn inflate_segment(
    seg: &[u8],
    offset: usize,
    strip_zlib: bool,
    cap: usize,
) -> Result<Vec<u8>, MegError> {
    use miniz_oxide::inflate::stream::{inflate, InflateState};
    use miniz_oxide::{DataFormat, MZFlush, MZStatus};

    // Only first-chunk segments carry a zlib header; following-chunk
    // segments are raw DEFLATE and may legitimately start with the
    // bytes 78 9C, which must not be stripped.
    let input: &[u8] = if strip_zlib && seg.len() >= 2 && seg[0] == 0x78 && seg[1] == 0x9C {
        &seg[2..]
    } else {
        seg
    };
    let mut state = InflateState::new_boxed(DataFormat::Raw);
    let mut out: Vec<u8> = Vec::new();
    let mut buf = [0u8; 8192];
    let mut inp = input;
    let mut consumed: usize = 0;
    let mut stream_end = false;
    loop {
        let r = inflate(&mut state, inp, &mut buf, MZFlush::None);
        if r.bytes_written > cap - out.len() {
            return Err(MegError::ChInflate {
                offset,
                message: format!("segment output exceeds cap of {cap} bytes"),
            });
        }
        out.extend_from_slice(&buf[..r.bytes_written]);
        consumed += r.bytes_consumed;
        inp = &inp[r.bytes_consumed..];
        match r.status {
            Ok(MZStatus::StreamEnd) => {
                stream_end = true;
                break;
            }
            Ok(_) => {
                if r.bytes_consumed == 0 && r.bytes_written == 0 {
                    if inp.is_empty() {
                        break;
                    }
                    return Err(MegError::ChInflate {
                        offset,
                        message: "inflate made no progress".to_string(),
                    });
                }
            }
            Err(e) => {
                if inp.is_empty() {
                    // Input exhausted (sync-flush terminator reached or
                    // truncated stream): terminator check below decides.
                    break;
                }
                return Err(MegError::ChInflate {
                    offset,
                    message: format!("{e:?}"),
                });
            }
        }
    }
    if !stream_end {
        let marker_ok = consumed >= 4 && input[consumed - 4..consumed] == [0x00, 0x00, 0xFF, 0xFF];
        if !marker_ok {
            return Err(MegError::ChInflate {
                offset,
                message: "truncated segment: missing sync-flush terminator (00 00 FF FF)"
                    .to_string(),
            });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a synthetic MEG with the given (name, blob) entries.
    /// Metadata lead/hash/trail get distinctive raw values so tests can
    /// prove they are preserved uninterpreted.
    fn build(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut name_table: Vec<u8> = Vec::new();
        for (name, _) in entries {
            name_table.extend_from_slice(&(name.len() as u16).to_le_bytes());
            name_table.extend_from_slice(name.as_bytes());
        }
        let count = entries.len() as u32;
        let data_start = (HEADER_LEN + name_table.len() + entries.len() * METADATA_LEN) as u32;
        let mut out: Vec<u8> = Vec::new();
        out.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
        out.extend_from_slice(&0x3F7D_70A4u32.to_le_bytes());
        out.extend_from_slice(&data_start.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&(name_table.len() as u32).to_le_bytes());
        out.extend_from_slice(&name_table);
        let mut offset = data_start;
        for (i, (_, blob)) in entries.iter().enumerate() {
            out.extend_from_slice(&((0xA000 + i as u16).to_le_bytes()));
            out.extend_from_slice(&(0xB000_0000u32.wrapping_add(i as u32)).to_le_bytes());
            out.extend_from_slice(&(i as u32).to_le_bytes());
            out.extend_from_slice(&(blob.len() as u32).to_le_bytes());
            out.extend_from_slice(&offset.to_le_bytes());
            out.extend_from_slice(&((0xC000 + i as u16).to_le_bytes()));
            offset += blob.len() as u32;
        }
        for (_, blob) in entries {
            out.extend_from_slice(blob);
        }
        out
    }

    fn sample() -> Vec<u8> {
        build(&[
            ("DATA\\ART\\MAPS\\MOBIUS_BASE_MAP.TED", b"ted-bytes"),
            ("DATA\\MOVIES\\INTRO.CH", b"ch-bytes-longer"),
        ])
    }

    #[test]
    fn list_and_read_roundtrip() {
        let archive = MegArchive::from_bytes(sample()).unwrap();
        assert_eq!(archive.entries().len(), 2);
        let first = &archive.entries()[0];
        assert_eq!(first.name, "DATA\\ART\\MAPS\\MOBIUS_BASE_MAP.TED");
        assert_eq!(first.size, 9);
        assert_eq!(first.index, 0);
        assert_eq!(first.lead, 0xA000);
        assert_eq!(first.hash, 0xB000_0000);
        assert_eq!(first.trail, 0xC000);
        let second = &archive.entries()[1];
        assert_eq!(second.name, "DATA\\MOVIES\\INTRO.CH");
        assert_eq!(second.size, 15);
        assert_eq!(second.offset, first.offset + first.size);
        assert_eq!(
            archive.read("DATA\\ART\\MAPS\\MOBIUS_BASE_MAP.TED"),
            Some(&b"ted-bytes"[..])
        );
        assert_eq!(archive.read_index(1), Some(&b"ch-bytes-longer"[..]));
        assert_eq!(archive.read_index(2), None);
        assert_eq!(archive.read("NOPE.TED"), None);
    }

    #[test]
    fn read_falls_back_to_case_insensitive() {
        let archive = MegArchive::from_bytes(sample()).unwrap();
        assert_eq!(
            archive.read("data\\art\\maps\\mobius_base_map.ted"),
            Some(&b"ted-bytes"[..])
        );
        // No separator normalization: forward slashes do not match.
        assert_eq!(archive.read("DATA/ART/MAPS/MOBIUS_BASE_MAP.TED"), None);
    }

    #[test]
    fn bad_magic_is_err_naming_values() {
        let mut bytes = sample();
        bytes[4] = 0x00;
        match MegArchive::from_bytes(bytes) {
            Err(MegError::BadMagic { first, second }) => {
                assert_eq!(first, 0xFFFF_FFFF);
                assert_eq!(second, 0x3F7D_7000);
            }
            other => panic!("expected BadMagic, got {other:?}"),
        }
    }

    #[test]
    fn count_mismatch_is_err() {
        let mut bytes = sample();
        bytes[16] = 99;
        match MegArchive::from_bytes(bytes) {
            Err(MegError::CountMismatch { count, duplicate }) => {
                assert_eq!(count, 2);
                assert_eq!(duplicate, 99);
            }
            other => panic!("expected CountMismatch, got {other:?}"),
        }
    }

    #[test]
    fn truncated_inputs_are_err_not_panic() {
        let good = sample();
        for cut in [0usize, 10, 23, 24, 30, 40, 60, good.len() - 1] {
            let result = MegArchive::from_bytes(good[..cut].to_vec());
            assert!(result.is_err(), "cut {cut} unexpectedly parsed");
            match result {
                Err(MegError::Truncated { section, .. }) => {
                    assert!(!section.is_empty(), "cut {cut}: unnamed section");
                }
                other => panic!("cut {cut}: expected Truncated, got {other:?}"),
            }
        }
    }

    #[test]
    fn blob_past_eof_is_truncated_naming_entry() {
        let mut bytes = sample();
        // Inflate first entry size in metadata (offset 24+name_table+10).
        let name_table_bytes = u32le(&bytes, 20) as usize;
        let size_at = HEADER_LEN + name_table_bytes + 10;
        bytes[size_at..size_at + 4].copy_from_slice(&9999u32.to_le_bytes());
        match MegArchive::from_bytes(bytes) {
            Err(MegError::Truncated { section, .. }) => {
                assert!(section.contains("MOBIUS_BASE_MAP.TED"), "{section}");
            }
            other => panic!("expected Truncated, got {other:?}"),
        }
    }

    #[test]
    fn empty_archive_parses() {
        let archive = MegArchive::from_bytes(build(&[])).unwrap();
        assert!(archive.entries().is_empty());
        assert_eq!(archive.read_index(0), None);
    }

    fn raw_deflate(data: &[u8]) -> Vec<u8> {
        // Sync-flush terminated raw DEFLATE, like real CH segments:
        // no final block, ends with 00 00 FF FF.
        use miniz_oxide::deflate::core::CompressorOxide;
        use miniz_oxide::deflate::stream::deflate;
        use miniz_oxide::MZFlush;
        let flags = miniz_oxide::deflate::core::create_comp_flags_from_zip_params(6, 0, 0);
        let mut compressor = CompressorOxide::new(flags);
        let mut out = vec![0u8; data.len() * 2 + 1024];
        let r = deflate(&mut compressor, data, &mut out, MZFlush::Sync);
        r.status.expect("sync-flush compress");
        assert_eq!(r.bytes_consumed, data.len());
        out.truncate(r.bytes_written);
        assert!(
            out.ends_with(&[0x00, 0x00, 0xFF, 0xFF]),
            "sync-flush marker missing: {out:?}"
        );
        out
    }

    fn zlib_segment(data: &[u8]) -> Vec<u8> {
        let mut seg = vec![0x78u8, 0x9C];
        seg.extend_from_slice(&raw_deflate(data));
        seg
    }

    fn ch_first_header(seg_lens: [u32; 3]) -> Vec<u8> {
        let mut h = vec![0u8; 36];
        h[0] = b'C';
        h[1] = b'H';
        h[2] = 0x02;
        h[3] = 0x01;
        h[12..16].copy_from_slice(&8u32.to_le_bytes());
        h[16..20].copy_from_slice(&seg_lens[0].to_le_bytes());
        let second_off = if seg_lens[1] > 0 { seg_lens[0] + 8 } else { 0 };
        h[20..24].copy_from_slice(&second_off.to_le_bytes());
        h[24..28].copy_from_slice(&seg_lens[1].to_le_bytes());
        h[32..36].copy_from_slice(&seg_lens[2].to_le_bytes());
        h
    }

    fn ch_following_header(hash: u32, seg_a_len: u32, seg_b_len: u32) -> Vec<u8> {
        let mut h: Vec<u8> = Vec::new();
        h.extend_from_slice(&hash.to_le_bytes());
        h.extend_from_slice(&0u32.to_le_bytes());
        h.extend_from_slice(&seg_a_len.to_le_bytes());
        h.extend_from_slice(&seg_a_len.to_le_bytes());
        h.extend_from_slice(&seg_b_len.to_le_bytes());
        h
    }

    #[test]
    fn ch_first_chunk_two_zlib_segments() {
        let seg1 = zlib_segment(b"hello ");
        let seg2 = zlib_segment(b"world");
        let mut bytes = ch_first_header([seg1.len() as u32, seg2.len() as u32, 0]);
        bytes.extend_from_slice(&seg1);
        bytes.extend_from_slice(&seg2);
        let chunks = decode_ch(&bytes).unwrap();
        assert_eq!(chunks, vec![b"hello world".to_vec()]);
    }

    #[test]
    fn ch_following_chunk_roundtrip() {
        let first_seg = zlib_segment(b"first");
        let mut bytes = ch_first_header([first_seg.len() as u32, 0, 0]);
        bytes.extend_from_slice(&first_seg);
        let seg_a = raw_deflate(b"alpha-");
        let seg_b = raw_deflate(b"beta");
        bytes.extend_from_slice(&ch_following_header(
            0x1122_3344,
            seg_a.len() as u32,
            seg_b.len() as u32,
        ));
        bytes.extend_from_slice(&seg_a);
        bytes.extend_from_slice(&seg_b);
        // Following chunk with absent segment A, like real MOBIUS chunks 3 and 5.
        let seg_b2 = raw_deflate(b"only-b");
        bytes.extend_from_slice(&ch_following_header(0x5566_7788, 0, seg_b2.len() as u32));
        bytes.extend_from_slice(&seg_b2);
        let chunks = decode_ch(&bytes).unwrap();
        assert_eq!(chunks.len(), 3);
        assert_eq!(chunks[0], b"first".to_vec());
        assert_eq!(chunks[1], b"alpha-beta".to_vec());
        assert_eq!(chunks[2], b"only-b".to_vec());
    }

    #[test]
    fn ch_zero_header_terminates() {
        let seg = zlib_segment(b"data");
        let mut bytes = ch_first_header([seg.len() as u32, 0, 0]);
        bytes.extend_from_slice(&seg);
        bytes.extend_from_slice(&[0u8; 20]);
        bytes.extend_from_slice(&[0xAAu8; 12]);
        let chunks = decode_ch(&bytes).unwrap();
        assert_eq!(chunks, vec![b"data".to_vec()]);
    }

    #[test]
    fn ch_bad_magic_is_err() {
        match decode_ch(b"XX\x02\x01rest") {
            Err(MegError::ChBadMagic { magic }) => assert_eq!(magic, [b'X', b'X']),
            other => panic!("expected ChBadMagic, got {other:?}"),
        }
    }

    #[test]
    fn ch_truncated_is_err_not_panic() {
        assert!(matches!(decode_ch(b""), Err(MegError::ChTruncated { .. })));
        assert!(matches!(decode_ch(b"C"), Err(MegError::ChTruncated { .. })));
        assert!(matches!(
            decode_ch(b"CH\x02"),
            Err(MegError::ChTruncated { .. })
        ));
        // Segment length past EOF.
        let seg = zlib_segment(b"hello");
        let mut bytes = ch_first_header([seg.len() as u32 + 10, 0, 0]);
        bytes.extend_from_slice(&seg);
        match decode_ch(&bytes) {
            Err(MegError::ChTruncated { offset, .. }) => assert_eq!(offset, 36),
            other => panic!("expected ChTruncated, got {other:?}"),
        }
        // Trailing remainder shorter than a following-chunk header.
        let mut bytes = ch_first_header([seg.len() as u32, 0, 0]);
        bytes.extend_from_slice(&seg);
        bytes.extend_from_slice(&[1u8, 2, 3]);
        match decode_ch(&bytes) {
            Err(MegError::ChTruncated { offset, needed, .. }) => {
                assert_eq!(offset, 36 + seg.len());
                assert_eq!(needed, 20);
            }
            other => panic!("expected ChTruncated, got {other:?}"),
        }
    }

    #[test]
    fn ch_bad_segment_data_is_inflate_err() {
        let garbage = [0xFFu8; 8];
        let mut bytes = ch_first_header([garbage.len() as u32, 0, 0]);
        bytes.extend_from_slice(&garbage);
        match decode_ch(&bytes) {
            Err(MegError::ChInflate { offset, .. }) => assert_eq!(offset, 36),
            other => panic!("expected ChInflate, got {other:?}"),
        }
    }

    #[test]
    fn ch_segment_cap_exceeded_is_err() {
        // Highly compressible: 100_000 zero bytes in a tiny segment.
        let seg = raw_deflate(&vec![0u8; 100_000]);
        assert!(
            seg.len() < 10_000,
            "segment unexpectedly large: {}",
            seg.len()
        );
        match inflate_segment(&seg, 36, false, 1024) {
            Err(MegError::ChInflate { offset, message }) => {
                assert_eq!(offset, 36);
                assert!(message.contains("cap"), "{message}");
                assert!(message.contains("1024"), "{message}");
            }
            other => panic!("expected ChInflate cap err, got {other:?}"),
        }
    }

    #[test]
    fn ch_total_cap_exceeded_is_err() {
        let seg1 = zlib_segment(&vec![b'A'; 600]);
        let seg2 = zlib_segment(&vec![b'B'; 600]);
        let mut bytes = ch_first_header([seg1.len() as u32, seg2.len() as u32, 0]);
        bytes.extend_from_slice(&seg1);
        bytes.extend_from_slice(&seg2);
        // Each segment is under the segment cap; together they exceed total.
        match decode_ch_capped(&bytes, 10_000, 1000) {
            Err(MegError::ChInflate { message, .. }) => {
                assert!(message.contains("cap"), "{message}");
            }
            other => panic!("expected ChInflate total cap err, got {other:?}"),
        }
        // Same input under the real caps decodes fine.
        assert_eq!(decode_ch(&bytes).unwrap()[0].len(), 1200);
    }

    #[test]
    fn ch_truncated_segment_missing_sync_flush_is_err() {
        let mut seg = raw_deflate(b"hello world hello world");
        seg.truncate(seg.len() - 4); // cut the 00 00 FF FF marker
        let mut bytes = ch_first_header([seg.len() as u32, 0, 0]);
        bytes.extend_from_slice(&seg);
        match decode_ch(&bytes) {
            Err(MegError::ChInflate { message, .. }) => {
                assert!(message.contains("truncated"), "{message}");
            }
            other => panic!("expected ChInflate truncated err, got {other:?}"),
        }
    }

    #[test]
    fn ch_following_segment_starting_789c_is_not_stripped() {
        // Raw stored DEFLATE block whose first two bytes are 78 9C:
        // 0x78 = BFINAL=0, BTYPE=stored; LEN=0x009C=156, NLEN=0xFF63.
        let payload: Vec<u8> = (0u16..156).map(|i| i as u8).collect();
        let mut seg = vec![0x78u8, 0x9C, 0x00, 0x63, 0xFF];
        seg.extend_from_slice(&payload);
        seg.extend_from_slice(&[0x00, 0x00, 0xFF, 0xFF]);
        assert_eq!(&seg[..2], &[0x78, 0x9C]);
        let first_seg = zlib_segment(b"first");
        let mut bytes = ch_first_header([first_seg.len() as u32, 0, 0]);
        bytes.extend_from_slice(&first_seg);
        bytes.extend_from_slice(&ch_following_header(0x99, seg.len() as u32, 0));
        bytes.extend_from_slice(&seg);
        let chunks = decode_ch(&bytes).unwrap();
        assert_eq!(chunks[0], b"first".to_vec());
        assert_eq!(chunks[1], payload);
    }

    fn ted_record(id: u8, payload: &[u8]) -> Vec<u8> {
        let mut v = vec![id, payload.len() as u8];
        v.extend_from_slice(payload);
        v
    }

    fn ted_descriptor(w: u32, h: u32) -> Vec<u8> {
        let mut v = Vec::new();
        for (id, value) in [
            (0u8, 1u32),
            (1, w),
            (2, h),
            (3, 40.0f32.to_bits()),
            (4, 0.048828125f32.to_bits()),
        ] {
            v.extend(ted_record(id, &value.to_le_bytes()));
        }
        v
    }

    fn ted_u32_pair(a: u32, b: u32) -> Vec<u8> {
        [a, b].iter().flat_map(|v| v.to_le_bytes()).collect()
    }

    fn ted_synthetic_chunks() -> Vec<Vec<u8>> {
        let mut c1 = ted_record(0, &[1, 2, 0, 0]);
        c1.extend(ted_record(1, &[7]));
        c1.extend(ted_record(0, &[]));
        c1.extend([0, 0, 49, 0, 0, 0]);
        let mut c2 = ted_record(10, &[1, 2, 3, 4]);
        c2.extend(ted_record(20, b"hi"));
        c2.extend(ted_descriptor(4, 3));
        c2.extend([0xAAu8; 12]);
        c2.extend((200u8..212).collect::<Vec<u8>>());
        c2.extend(ted_record(9, &[5, 6, 7, 8]));
        c2.extend(ted_record(11, &[]));
        vec![
            c1,
            c2,
            ted_u32_pair(140, 0),
            vec![1, 2, 3, 4],
            ted_u32_pair(8000, 0),
        ]
    }

    #[test]
    fn ted_chunks_structure() {
        let ted = parse_ted_chunks(&ted_synthetic_chunks()).unwrap();
        let header_ids: Vec<u8> = ted.header_records.iter().map(|r| r.id).collect();
        assert_eq!(header_ids, vec![0, 1]);
        assert_eq!(ted.header_records[0].payload, vec![1, 2, 0, 0]);
        assert_eq!(ted.header_records[1].payload, vec![7]);
        assert_eq!(ted.planes.len(), 2);
        assert_eq!((ted.planes[0].width, ted.planes[0].height), (4, 3));
        assert_eq!(ted.planes[0].fill, Some(0xAA));
        assert_eq!(ted.planes[0].data, vec![0xAAu8; 12]);
        assert_eq!((ted.planes[1].width, ted.planes[1].height), (4, 3));
        assert_eq!(ted.planes[1].fill, None);
        assert_eq!(ted.planes[1].data, (200u8..212).collect::<Vec<u8>>());
        let object_ids: Vec<u8> = ted.objects.iter().map(|r| r.id).collect();
        assert_eq!(object_ids, vec![10, 20, 9, 11]);
        assert_eq!(ted.objects[1].payload, b"hi".to_vec());
        assert_eq!(ted.chunk3, [140, 0]);
        assert_eq!(ted.chunk4_raw, vec![1, 2, 3, 4]);
        assert_eq!(ted.chunk5, [8000, 0]);
    }

    #[test]
    fn ted_second_descriptor_starts_new_planes() {
        let mut chunks = ted_synthetic_chunks();
        let mut c2 = ted_record(10, &[1]);
        c2.extend(ted_descriptor(4, 3));
        c2.extend([1u8; 12]);
        c2.extend(ted_descriptor(2, 2));
        c2.extend([2u8; 4]);
        c2.extend(ted_record(9, &[5]));
        chunks[1] = c2;
        let ted = parse_ted_chunks(&chunks).unwrap();
        assert_eq!(ted.planes.len(), 2);
        assert_eq!(
            (
                ted.planes[0].width,
                ted.planes[0].height,
                ted.planes[0].fill
            ),
            (4, 3, Some(1))
        );
        assert_eq!(
            (
                ted.planes[1].width,
                ted.planes[1].height,
                ted.planes[1].fill
            ),
            (2, 2, Some(2))
        );
        let object_ids: Vec<u8> = ted.objects.iter().map(|r| r.id).collect();
        assert_eq!(object_ids, vec![10, 9]);
    }

    #[test]
    fn ted_wrong_chunk_count_is_err() {
        let chunks = ted_synthetic_chunks();
        match parse_ted_chunks(&chunks[..1]) {
            Err(MegError::UnsupportedTedLayout { chunks: n }) => assert_eq!(n, 1),
            other => panic!("expected UnsupportedTedLayout, got {other:?}"),
        }
        let mut six = chunks.clone();
        six.push(vec![0u8; 8]);
        match parse_ted_chunks(&six) {
            Err(MegError::UnsupportedTedLayout { chunks: n }) => assert_eq!(n, 6),
            other => panic!("expected UnsupportedTedLayout, got {other:?}"),
        }
    }

    #[test]
    fn ted_short_chunk3_and_chunk1_overrun_are_truncated() {
        let mut chunks = ted_synthetic_chunks();
        chunks[2] = vec![1, 2, 3, 4];
        match parse_ted_chunks(&chunks) {
            Err(MegError::TedTruncated {
                chunk: 3,
                needed: 8,
                len: 4,
                ..
            }) => {}
            other => panic!("expected TedTruncated chunk 3, got {other:?}"),
        }
        let mut chunks = ted_synthetic_chunks();
        chunks[0] = vec![5, 10, 1, 2];
        match parse_ted_chunks(&chunks) {
            Err(MegError::TedTruncated {
                chunk: 1,
                offset: 0,
                needed: 12,
                len: 4,
            }) => {}
            other => panic!("expected TedTruncated chunk 1, got {other:?}"),
        }
    }

    #[test]
    fn ted_parse_ted_roundtrip_via_ch() {
        let chunks = ted_synthetic_chunks();
        let seg1 = zlib_segment(&chunks[0]);
        let mut bytes = ch_first_header([seg1.len() as u32, 0, 0]);
        bytes.extend_from_slice(&seg1);
        for (i, chunk) in chunks[1..].iter().enumerate() {
            let seg = raw_deflate(chunk);
            bytes.extend_from_slice(&ch_following_header(0x1000 + i as u32, 0, seg.len() as u32));
            bytes.extend_from_slice(&seg);
        }
        let ted = parse_ted(&bytes).unwrap();
        assert_eq!(ted.planes.len(), 2);
        assert_eq!(ted.planes[0].fill, Some(0xAA));
        let object_ids: Vec<u8> = ted.objects.iter().map(|r| r.id).collect();
        assert_eq!(object_ids, vec![10, 20, 9, 11]);
        assert_eq!(ted.chunk3, [140, 0]);
        assert_eq!(ted.chunk5, [8000, 0]);
    }

    fn alo_leaf(id: u32, payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&id.to_le_bytes());
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        out.extend_from_slice(payload);
        out
    }

    fn alo_container(id: u32, children: &[Vec<u8>]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&id.to_le_bytes());
        out.extend_from_slice(&(0x8000_0000u32 | children.len() as u32).to_le_bytes());
        for child in children {
            out.extend_from_slice(child);
        }
        out
    }

    fn alo_name_payload(name: &str) -> Vec<u8> {
        let mut out = (name.len() as u16).to_le_bytes().to_vec();
        out.extend_from_slice(name.as_bytes());
        out
    }

    #[test]
    fn alo_root_container_and_second_root_leaf() {
        let mut bytes = alo_container(
            512,
            &[
                alo_leaf(513, &[7u8; 128]),
                alo_leaf(514, &alo_name_payload("Root")),
            ],
        );
        bytes.extend_from_slice(&alo_leaf(1536, &[9u8; 4]));
        let roots = parse_alo(&bytes).unwrap();
        assert_eq!(roots.len(), 2);
        assert_eq!(roots[0].id, 512);
        match &roots[0].kind {
            AloKind::Container(children) => {
                assert_eq!(children.len(), 2);
                assert_eq!(children[0].id, 513);
                assert_eq!(children[0].kind, AloKind::Leaf(vec![7u8; 128]));
                assert_eq!(children[1].id, 514);
            }
            other => panic!("expected container, got {other:?}"),
        }
        assert_eq!(roots[1].id, 1536);
        assert_eq!(roots[1].kind, AloKind::Leaf(vec![9u8; 4]));
    }

    #[test]
    fn alo_nested_container_depth() {
        let bytes = alo_container(
            1,
            &[alo_container(
                2,
                &[alo_container(3, &[alo_leaf(4, b"deep")])],
            )],
        );
        let roots = parse_alo(&bytes).unwrap();
        assert_eq!(roots.len(), 1);
        let AloKind::Container(level1) = &roots[0].kind else {
            panic!("expected container at root");
        };
        let AloKind::Container(level2) = &level1[0].kind else {
            panic!("expected container at depth 1");
        };
        let AloKind::Container(level3) = &level2[0].kind else {
            panic!("expected container at depth 2");
        };
        assert_eq!(level3[0].id, 4);
        assert_eq!(level3[0].kind, AloKind::Leaf(b"deep".to_vec()));
    }

    #[test]
    fn alo_truncated_payload_and_header_are_err() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&42u32.to_le_bytes());
        bytes.extend_from_slice(&10u32.to_le_bytes());
        bytes.extend_from_slice(&[1, 2, 3]);
        match parse_alo(&bytes) {
            Err(MegError::AloTruncated {
                offset: 8,
                needed: 10,
                len: 11,
            }) => {}
            other => panic!("expected AloTruncated payload, got {other:?}"),
        }
        match parse_alo(&[1, 2, 3]) {
            Err(MegError::AloTruncated {
                offset: 0,
                needed: 8,
                len: 3,
            }) => {}
            other => panic!("expected AloTruncated header, got {other:?}"),
        }
        assert_eq!(parse_alo(&[]).unwrap(), Vec::<AloNode>::new());
    }

    #[test]
    fn alo_depth_bomb_is_err() {
        let mut bytes = alo_leaf(9999, &[1]);
        for i in 0..100u32 {
            bytes = alo_container(1000 + i, &[bytes]);
        }
        match parse_alo(&bytes) {
            Err(MegError::AloTooDeep { depth }) => assert_eq!(depth, MAX_ALO_DEPTH),
            other => panic!("expected AloTooDeep, got {other:?}"),
        }
    }

    #[test]
    fn alo_node_name_parses_name_leaf_only() {
        let named = AloNode {
            id: 515,
            kind: AloKind::Leaf(alo_name_payload("b_turretA_00")),
        };
        assert_eq!(alo_node_name(&named).as_deref(), Some("b_turretA_00"));
        let plain = AloNode {
            id: 518,
            kind: AloKind::Leaf(vec![0u8; 60]),
        };
        assert_eq!(alo_node_name(&plain), None);
        let container = AloNode {
            id: 512,
            kind: AloKind::Container(vec![named.clone()]),
        };
        assert_eq!(alo_node_name(&container), None);
        let bad_len = AloNode {
            id: 515,
            kind: AloKind::Leaf(vec![9, 0, b'a']),
        };
        assert_eq!(alo_node_name(&bad_len), None);
        let bad_utf8 = AloNode {
            id: 515,
            kind: AloKind::Leaf(vec![1, 0, 0xFF]),
        };
        assert_eq!(alo_node_name(&bad_utf8), None);
    }
}
