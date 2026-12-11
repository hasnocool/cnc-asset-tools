//! Loose scenario map parser for C&C: Tiberian Dawn (TD) and Red Alert (RA).
//!
//! # Format as probed in the Remastered install
//!
//! Maps ship as loose files under `Data/CNCDATA/{TIBERIAN_DAWN,RED_ALERT}/...`,
//! not inside MIX archives (no `.map` MIX entries were found). Each scenario
//! is an INI file (`SC*.INI`); TD scenarios also carry a sibling `.BIN` file,
//! RA scenarios are INI-only.
//!
//! INI structure (section order preserved by this crate):
//!
//! - `[Basic]` — scenario metadata. Keys seen: `Name`, `Player`, `Author`,
//!   plus many flags (`Theme`, `Percent`, `BuildLevel`, `SoloMission`, ...).
//!   Only `Name`/`Player`/`Author` are typed here; the rest stay raw.
//! - `[Map]` — playable rectangle and theater: `X`, `Y`, `Width`, `Height`,
//!   `Theater` (e.g. `temperate`, `desert`, `DESERT`). Key order varies
//!   between files, so lookup is by name, case-insensitive.
//! - Placement sections — raw `key=value` entries, kept verbatim:
//!   - `Terrain`/`TERRAIN`, `Overlay`, `Smudge`/`SMUDGE`: key is a decimal
//!     cell index, value is a tile name (TD terrain values look like
//!     `t09,None`; RA terrain values like `TC03`).
//!   - `Infantry`/`INFANTRY`, `Units`/`UNITS`, `Structures`/`STRUCTURES`,
//!     `Aircraft`/`AIRCRAFT`: key is a zero-padded decimal id (`030`),
//!     value is comma-separated (`owner,type,health,cell,...`).
//!   - `Waypoints`: key is a decimal waypoint id, value is a decimal cell
//!     index.
//!   - House sections (`GoodGuy`, `Spain`, `Multi1`, ...): named keys such
//!     as `Allies`, `Credits`, `Edge`.
//!   - RA-only `MapPack`/`OverlayPack`: numbered keys (`1`, `2`, ...) whose
//!     values are 70-char lines of one joined standard-base64 stream
//!     (alphabet `A-Za-z0-9+/`, `=` padding only at the very end when
//!     present). [`decode_pack`] unpacks that layer; the decoded bytes are
//!     still a compressed payload (see below), not raw cells.
//!
//! # TD `.BIN` layout (probed, then implemented as cropped)
//!
//! All 17 probed TD `.BIN` files are exactly 8192 bytes regardless of the
//! `[Map]` dimensions, i.e. 4096 little-endian `u16` cells. The 64x64
//! fixed-stride hypothesis was tested against the `[Map]` rectangle
//! `(X, Y, Width, Height)` on every file:
//!
//! - `SCG72EA` (X=10, Y=13, 42x42): under 64-stride, all 2332 cells outside
//!   the rectangle are exactly `0x00FF` and the 1764 inside cells use 89
//!   distinct values. Decisive for that file.
//! - `SCG90EA` (X=2, Y=2, 60x60): under 64-stride the cells just outside
//!   the rectangle form an exact one-cell frame of `1`s around it
//!   (columns 1 and 62, rows 1 and 62), with `0x00FF` beyond. A wrong
//!   stride cannot produce that frame.
//! - Most other non-community files: outside-rectangle cells under
//!   64-stride are dominated by `0x00FF` (52-97% modal fraction, far fewer
//!   distinct values outside than inside despite the larger outside area).
//! - Terrain placement keys decode as `x = key % 64`, `y = key / 64` into
//!   the rectangle for ~94-100% of keys in every file, independent
//!   confirmation of the 64 stride.
//! - The contiguous `Width`-stride alternative (first `Width*Height`
//!   cells, rest padding) fits much worse: the trailing cells are varied
//!   (e.g. `SCB60EA` trailing distinct=365 vs outside-64 distinct=38).
//! - Caveat: `SCMC0EA`-`SCMC4EA` outside cells are not a single fill value
//!   but a repeating 4-value cycle (`0x0000, 0x0100, 0x0200, 0x0300` LE) in
//!   places; the rectangle boundary and terrain-key evidence still hold.
//!
//! [`parse_bin_cropped`] therefore crops the `[Map]` rectangle out of the
//! fixed 64x64 grid when the BIN is exactly 8192 bytes and the rectangle
//! fits in 64x64. [`parse_bin`] keeps the clean exact-size case.
//!
//! # RA `MapPack`/`OverlayPack` encoding (probed)
//!
//! Only 3 RA loose INIs ship in the install (all `COMMUNITY/SCMC*EA.INI`).
//! Joined pack lengths are multiples of 4 (MapPack 2820/3960/3740 chars,
//! OverlayPack 420/556/620), charset is exactly the 64-char standard
//! base64 alphabet, and `=` occurs only as final-char padding (at most
//! one in the probed files). Decoding with the standard alphabet order
//! yields structured bytes in all 6 packs (byte 3 is `0x20` in every
//! pack, recurring `81 FF` runs, many zero bytes); decoding with an
//! ASCII-sorted alphabet yields garbage (dominant `0xC3`, almost no zero
//! bytes), so the standard order is confirmed empirically.
//!
//! Decoded lengths (2115/2970/2804 MapPack, 315/416/465 OverlayPack) are
//! well below `Width*Height` cells (2808/4408/7564), so the unpacked bytes
//! are a segmented-LCW payload: repeated `u16LE comp_len, u16LE dest_len`
//! chunks (8192 dest bytes each) of LCW data. [`decode_segmented_lcw`]
//! unpacks it; [`decode_map_pack`] yields the 49152-byte MapPack planes
//! (32768-byte LE `u16` tile plane + 16384-byte `u8` extra plane, both
//! 128x128) and [`decode_overlay_pack`] the 16384-byte overlay plane.
//! [`encode_map_pack`]/[`encode_overlay_pack`] are the inverse encoders:
//! planes are concatenated, split into 8192-byte segmented-LCW chunks,
//! and standard-base64 encoded.
//!
//! # Non-goals
//!
//! No editor, no CLI commands, and no `.ted`/`MAPS.MEG` manifest parsing
//! (those files exist in the install but are out of scope here).

use std::fmt;
use std::path::{Path, PathBuf};

/// Errors returned by the map parser. No input produces a panic.
#[derive(Debug)]
pub enum MapError {
    /// Filesystem read failure (INI text or sibling BIN).
    Io(std::io::Error),
    /// A required section is absent.
    MissingSection(String),
    /// A required key is absent from a section.
    MissingKey { section: String, key: String },
    /// A key's value is not a valid integer.
    InvalidInt {
        section: String,
        key: String,
        value: String,
    },
    /// A key's value is present but unusable (e.g. empty theater).
    InvalidValue {
        section: String,
        key: String,
        value: String,
    },
    /// Width/height are zero (or overflow when combined).
    InvalidDimensions { width: u32, height: u32 },
    /// A line is neither a section header, an entry, blank, nor a comment.
    MalformedLine { line: usize, text: String },
    /// BIN size is not exactly 2 bytes per cell for the given dimensions.
    UnsupportedBinLayout {
        size: usize,
        width: u32,
        height: u32,
    },
    /// RA pack string is not valid standard base64 (bad length, character,
    /// or padding placement). `length` is the whitespace-stripped length.
    UnsupportedPackEncoding { length: usize },
    /// Decoded pack payload length is not the exact RA layout size
    /// (MapPack 49152 bytes, OverlayPack 16384 bytes).
    UnsupportedPackLayout { len: usize },
    /// Segmented-LCW stream ended inside a chunk header or chunk body.
    /// `offset` is the byte offset of the chunk header.
    TruncatedSegmentedLcw { offset: usize },
    /// A segmented-LCW chunk decompressed to a different length than its
    /// header `dest_len`.
    SegmentedLcwMismatch {
        offset: usize,
        expected: usize,
        actual: usize,
    },
    /// Segmented-LCW output would exceed the caller's cap. Checked from
    /// chunk headers before any decompression/allocation for that chunk.
    /// `offset` is the byte offset of the offending chunk header.
    OutputCapExceeded { limit: usize, offset: usize },
    /// A segmented-LCW chunk failed LCW decompression.
    LcwDecode {
        offset: usize,
        source: cnc_lcw_decode::LcwError,
    },
    /// A segmented-LCW chunk failed LCW compression.
    LcwEncode {
        offset: usize,
        source: cnc_lcw_decode::LcwError,
    },
    /// Crop rectangle does not fit inside its fixed grid (128x128 pack
    /// grid, or 64x64 BIN grid for [`parse_bin_cropped`]).
    CropOutOfBounds {
        x: u32,
        y: u32,
        width: u32,
        height: u32,
    },
}

impl fmt::Display for MapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MapError::Io(e) => write!(f, "io error: {e}"),
            MapError::MissingSection(s) => write!(f, "missing section [{s}]"),
            MapError::MissingKey { section, key } => {
                write!(f, "missing key {key} in section [{section}]")
            }
            MapError::InvalidInt {
                section,
                key,
                value,
            } => {
                write!(f, "invalid integer for {key} in [{section}]: {value:?}")
            }
            MapError::InvalidValue {
                section,
                key,
                value,
            } => {
                write!(f, "invalid value for {key} in [{section}]: {value:?}")
            }
            MapError::InvalidDimensions { width, height } => {
                write!(f, "invalid map dimensions {width}x{height}")
            }
            MapError::MalformedLine { line, text } => {
                write!(f, "malformed line {line}: {text:?}")
            }
            MapError::UnsupportedBinLayout {
                size,
                width,
                height,
            } => write!(
                f,
                "unsupported BIN layout: {size} bytes for {width}x{height} \
                 (expected exactly {} bytes at 2 bytes/cell)",
                (*width as u64)
                    .saturating_mul(*height as u64)
                    .saturating_mul(2)
            ),
            MapError::UnsupportedPackEncoding { length } => write!(
                f,
                "unsupported pack encoding: {length} chars is not valid \
                 standard base64 (multiple of 4, alphabet A-Za-z0-9+/, \
                 '=' padding only at the end)"
            ),
            MapError::UnsupportedPackLayout { len } => write!(
                f,
                "unsupported pack layout: {len} decoded bytes \
                 (expected 49152 for MapPack or 16384 for OverlayPack)"
            ),
            MapError::TruncatedSegmentedLcw { offset } => {
                write!(f, "truncated segmented LCW chunk at offset {offset}")
            }
            MapError::SegmentedLcwMismatch {
                offset,
                expected,
                actual,
            } => write!(
                f,
                "segmented LCW chunk at offset {offset} decompressed to \
                 {actual} bytes, expected {expected}"
            ),
            MapError::OutputCapExceeded { limit, offset } => write!(
                f,
                "segmented LCW output exceeds cap of {limit} bytes \
                 at chunk offset {offset}"
            ),
            MapError::LcwDecode { offset, source } => write!(
                f,
                "LCW decode failed for segmented chunk at offset {offset}: {source}"
            ),
            MapError::LcwEncode { offset, source } => write!(
                f,
                "LCW encode failed for segmented chunk at offset {offset}: {source}"
            ),
            MapError::CropOutOfBounds {
                x,
                y,
                width,
                height,
            } => write!(
                f,
                "crop rectangle x={x} y={y} {width}x{height} exceeds \
                 grid bounds"
            ),
        }
    }
}

impl std::error::Error for MapError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            MapError::Io(e) => Some(e),
            MapError::LcwDecode { source, .. } => Some(source),
            MapError::LcwEncode { source, .. } => Some(source),
            _ => None,
        }
    }
}

impl From<std::io::Error> for MapError {
    fn from(e: std::io::Error) -> Self {
        MapError::Io(e)
    }
}

/// One raw `key=value` entry inside a section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub key: String,
    pub value: String,
}

/// One INI section, entries in file order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub name: String,
    pub entries: Vec<Entry>,
}

impl Section {
    /// Case-insensitive key lookup; first match wins.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|e| e.key.eq_ignore_ascii_case(key))
            .map(|e| e.value.as_str())
    }
}

/// Typed subset of `[Basic]`. Absent keys stay `None`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BasicInfo {
    pub name: Option<String>,
    pub player: Option<String>,
    pub author: Option<String>,
}

/// Typed `[Map]` section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapInfo {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub theater: String,
}

/// A parsed scenario INI. Sections keep file order (first occurrence);
/// repeated section headers append to the existing section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Map {
    pub basic: BasicInfo,
    pub info: MapInfo,
    pub sections: Vec<Section>,
}

impl Map {
    /// Case-insensitive section lookup.
    pub fn section(&self, name: &str) -> Option<&Section> {
        self.sections
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case(name))
    }

    /// Entries of a section, or an empty slice when absent.
    pub fn entries(&self, section: &str) -> &[Entry] {
        self.section(section).map_or(&[], |s| &s.entries)
    }

    /// Placement entries whose key is a decimal cell index/id, in file
    /// order. Covers `Terrain`/`Overlay`/`Smudge` (cell index keys),
    /// `Waypoints` (waypoint id keys), and the unit/structure sections
    /// (zero-padded id keys). Non-numeric keys are skipped.
    pub fn cell_placements(&self, section: &str) -> Vec<CellPlacement<'_>> {
        self.entries(section)
            .iter()
            .filter_map(|e| {
                parse_cell_key(&e.key).map(|cell| CellPlacement {
                    cell,
                    key: &e.key,
                    value: &e.value,
                })
            })
            .collect()
    }
}

/// A placement entry with a numeric key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellPlacement<'a> {
    /// Parsed decimal key (cell index or placement id, per section).
    pub cell: u32,
    pub key: &'a str,
    pub value: &'a str,
}

/// Parse a decimal placement key (`"519"`, `"030"`) into its numeric value.
/// Returns `None` for non-numeric or overflowing keys.
pub fn parse_cell_key(key: &str) -> Option<u32> {
    let key = key.trim();
    if key.is_empty() || !key.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    key.parse::<u32>().ok()
}

/// Split a comma-separated placement value (e.g. an `Infantry` entry
/// `GoodGuy,E1,256,123,0,Guard,0,None`) into trimmed fields.
pub fn split_placement_value(value: &str) -> Vec<&str> {
    value.split(',').map(str::trim).collect()
}

/// Parse scenario INI text.
///
/// Requires a `[Map]` section with `X`, `Y`, `Width`, `Height`, `Theater`.
/// `[Basic]` is optional; its `Name`/`Player`/`Author` keys are extracted
/// when present. All sections and entries are preserved raw, in order.
pub fn parse_ini(text: &str) -> Result<Map, MapError> {
    let mut sections: Vec<Section> = Vec::new();
    let mut current: Option<usize> = None;

    for (idx, raw_line) in text.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix('[') {
            let name = rest
                .strip_suffix(']')
                .ok_or_else(|| MapError::MalformedLine {
                    line: line_no,
                    text: raw_line.to_string(),
                })?
                .trim();
            if name.is_empty() {
                return Err(MapError::MalformedLine {
                    line: line_no,
                    text: raw_line.to_string(),
                });
            }
            current = Some(
                match sections
                    .iter()
                    .position(|s| s.name.eq_ignore_ascii_case(name))
                {
                    Some(pos) => pos,
                    None => {
                        sections.push(Section {
                            name: name.to_string(),
                            entries: Vec::new(),
                        });
                        sections.len() - 1
                    }
                },
            );
            continue;
        }
        let Some(eq) = line.find('=') else {
            return Err(MapError::MalformedLine {
                line: line_no,
                text: raw_line.to_string(),
            });
        };
        let key = line[..eq].trim();
        if key.is_empty() {
            return Err(MapError::MalformedLine {
                line: line_no,
                text: raw_line.to_string(),
            });
        }
        let Some(pos) = current else {
            return Err(MapError::MalformedLine {
                line: line_no,
                text: raw_line.to_string(),
            });
        };
        sections[pos].entries.push(Entry {
            key: key.to_string(),
            value: line[eq + 1..].trim().to_string(),
        });
    }

    let map_section = sections
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case("Map"))
        .ok_or_else(|| MapError::MissingSection("Map".to_string()))?;

    let required_u32 = |key: &str| -> Result<u32, MapError> {
        let value = map_section.get(key).ok_or_else(|| MapError::MissingKey {
            section: "Map".to_string(),
            key: key.to_string(),
        })?;
        value
            .trim()
            .parse::<u32>()
            .map_err(|_| MapError::InvalidInt {
                section: "Map".to_string(),
                key: key.to_string(),
                value: value.to_string(),
            })
    };

    let theater = map_section
        .get("Theater")
        .ok_or_else(|| MapError::MissingKey {
            section: "Map".to_string(),
            key: "Theater".to_string(),
        })?
        .trim()
        .to_string();
    if theater.is_empty() {
        return Err(MapError::InvalidValue {
            section: "Map".to_string(),
            key: "Theater".to_string(),
            value: theater,
        });
    }

    let info = MapInfo {
        x: required_u32("X")?,
        y: required_u32("Y")?,
        width: required_u32("Width")?,
        height: required_u32("Height")?,
        theater,
    };
    if info.width == 0 || info.height == 0 {
        return Err(MapError::InvalidDimensions {
            width: info.width,
            height: info.height,
        });
    }

    let basic = sections
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case("Basic"))
        .map(|s| BasicInfo {
            name: s.get("Name").map(str::to_string),
            player: s.get("Player").map(str::to_string),
            author: s.get("Author").map(str::to_string),
        })
        .unwrap_or_default();

    Ok(Map {
        basic,
        info,
        sections,
    })
}

/// Decode a BIN cell grid: exactly 2 bytes per cell, little-endian `u16`,
/// row-major, `width * height` cells.
///
/// Real TD BINs are a fixed 8192 bytes (a 64x64 grid) regardless of `[Map]`
/// dimensions; use [`parse_bin_cropped`] for those. This function only
/// accepts the clean exact-size case. No header offset is assumed.
pub fn parse_bin(bytes: &[u8], width: u32, height: u32) -> Result<Vec<u16>, MapError> {
    if width == 0 || height == 0 {
        return Err(MapError::InvalidDimensions { width, height });
    }
    let cells =
        (width as usize)
            .checked_mul(height as usize)
            .ok_or(MapError::UnsupportedBinLayout {
                size: bytes.len(),
                width,
                height,
            })?;
    let expected = cells.checked_mul(2).ok_or(MapError::UnsupportedBinLayout {
        size: bytes.len(),
        width,
        height,
    })?;
    if bytes.len() != expected {
        return Err(MapError::UnsupportedBinLayout {
            size: bytes.len(),
            width,
            height,
        });
    }
    Ok(bytes
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect())
}

/// Fixed TD BIN grid dimensions: every probed TD `.BIN` is 8192 bytes,
/// i.e. a 64x64 grid of little-endian `u16` cells (see crate docs for the
/// probe evidence).
pub const BIN_GRID_WIDTH: u32 = 64;
/// Fixed TD BIN grid height; see [`BIN_GRID_WIDTH`].
pub const BIN_GRID_HEIGHT: u32 = 64;

/// Crop the `[Map]` rectangle out of a fixed 64x64 TD BIN grid.
///
/// `bytes` must be exactly 8192 bytes (4096 LE `u16` cells, row-major,
/// stride 64) and the rectangle `x..x+width`, `y..y+height` must fit in
/// the grid. Returns `width * height` cells in row-major order.
/// Zero dimensions are [`MapError::InvalidDimensions`]; a wrong total
/// size is [`MapError::UnsupportedBinLayout`]; an overflowing or
/// out-of-grid rectangle is [`MapError::CropOutOfBounds`].
pub fn parse_bin_cropped(bytes: &[u8], map_info: &MapInfo) -> Result<Vec<u16>, MapError> {
    let (width, height) = (map_info.width, map_info.height);
    if width == 0 || height == 0 {
        return Err(MapError::InvalidDimensions { width, height });
    }
    let unsupported = || MapError::UnsupportedBinLayout {
        size: bytes.len(),
        width,
        height,
    };
    let grid_cells = (BIN_GRID_WIDTH as usize)
        .checked_mul(BIN_GRID_HEIGHT as usize)
        .ok_or_else(unsupported)?;
    if bytes.len() != grid_cells.checked_mul(2).ok_or_else(unsupported)? {
        return Err(unsupported());
    }
    let out_of_bounds = || MapError::CropOutOfBounds {
        x: map_info.x,
        y: map_info.y,
        width,
        height,
    };
    let x_end = map_info.x.checked_add(width).ok_or_else(out_of_bounds)?;
    let y_end = map_info.y.checked_add(height).ok_or_else(out_of_bounds)?;
    if x_end > BIN_GRID_WIDTH || y_end > BIN_GRID_HEIGHT {
        return Err(out_of_bounds());
    }
    let mut cells = Vec::with_capacity((width as usize) * (height as usize));
    for row in map_info.y..y_end {
        for col in map_info.x..x_end {
            let idx = ((row * BIN_GRID_WIDTH + col) as usize) * 2;
            cells.push(u16::from_le_bytes([bytes[idx], bytes[idx + 1]]));
        }
    }
    Ok(cells)
}

/// Decode an RA `MapPack`/`OverlayPack` string: standard base64
/// (alphabet `A-Za-z0-9+/`, `=` padding only at the end), as probed in
/// the install (see crate docs). ASCII whitespace anywhere in `s` is
/// ignored, so the numbered 70-char INI lines may be passed joined or
/// with their line breaks.
///
/// The result is the segmented-LCW pack payload (see
/// [`decode_segmented_lcw`]), not raw cells.
/// Malformed input (length not a multiple of 4, character outside the
/// alphabet, or misplaced padding) is
/// [`MapError::UnsupportedPackEncoding`]. Empty input decodes to empty.
pub fn decode_pack(s: &str) -> Result<Vec<u8>, MapError> {
    fn value(b: u8) -> Option<u32> {
        match b {
            b'A'..=b'Z' => Some((b - b'A') as u32),
            b'a'..=b'z' => Some((b - b'a' + 26) as u32),
            b'0'..=b'9' => Some((b - b'0' + 52) as u32),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let bytes: Vec<u8> = s.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    let unsupported = || MapError::UnsupportedPackEncoding {
        length: bytes.len(),
    };
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    if bytes.len() % 4 != 0 {
        return Err(unsupported());
    }
    let pad = bytes.iter().rev().take_while(|&&b| b == b'=').count();
    if pad > 2 || bytes[..bytes.len() - pad].contains(&b'=') {
        return Err(unsupported());
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    for (i, quad) in bytes.chunks_exact(4).enumerate() {
        let last = (i + 1) * 4 == bytes.len();
        let take = if last { 4 - pad } else { 4 };
        let mut vals = [0u32; 4];
        for (j, &b) in quad.iter().take(take).enumerate() {
            vals[j] = value(b).ok_or_else(unsupported)?;
        }
        let n = ((vals[0] << 18) | (vals[1] << 12) | (vals[2] << 6) | vals[3]).to_be_bytes();
        // n holds the 24-bit group big-endian in its low 3 bytes.
        let emit = if last { take - 1 } else { 3 };
        out.extend_from_slice(&n[1..1 + emit]);
    }
    Ok(out)
}

/// Fixed RA pack grid width: MapPack/OverlayPack planes are 128x128.
pub const PACK_GRID_WIDTH: u32 = 128;
/// Fixed RA pack grid height; see [`PACK_GRID_WIDTH`].
pub const PACK_GRID_HEIGHT: u32 = 128;
/// MapPack tile plane size in bytes (128x128 LE `u16` cells).
pub const MAP_PACK_TILE_BYTES: usize = 32768;
/// MapPack extra plane size in bytes (128x128 `u8` cells).
pub const MAP_PACK_EXTRA_BYTES: usize = 16384;
/// Total decoded MapPack size in bytes.
pub const MAP_PACK_TOTAL_BYTES: usize = MAP_PACK_TILE_BYTES + MAP_PACK_EXTRA_BYTES;
/// Total decoded OverlayPack size in bytes (128x128 `u8` cells).
pub const OVERLAY_PACK_BYTES: usize = 16384;

/// Maximum output accepted by [`decode_segmented_lcw`] (64 MiB). Guards
/// against amplification: many chunks each claiming a large `dest_len`
/// from a small compressed input.
pub const MAX_SEGMENTED_LCW_OUTPUT: usize = 64 * 1024 * 1024;

/// Decode a segmented-LCW payload (see [`decode_segmented_lcw`]) with an
/// explicit output cap. Each chunk header's `dest_len` is checked
/// against the remaining cap (`out.len() + dest_len > max_output`)
/// before that chunk is decompressed or allocated, so a crafted stream
/// cannot force allocation beyond `max_output`.
///
/// Bounds-checked: a short header or chunk body is
/// [`MapError::TruncatedSegmentedLcw`], exceeding the cap is
/// [`MapError::OutputCapExceeded`], an LCW failure is
/// [`MapError::LcwDecode`], and a chunk whose decompressed length
/// differs from its header is [`MapError::SegmentedLcwMismatch`].
/// Empty input decodes to empty.
pub fn decode_segmented_lcw_capped(bytes: &[u8], max_output: usize) -> Result<Vec<u8>, MapError> {
    let mut out = Vec::new();
    let mut offset = 0usize;
    while offset < bytes.len() {
        if bytes.len() - offset < 4 {
            return Err(MapError::TruncatedSegmentedLcw { offset });
        }
        let comp_len = u16::from_le_bytes([bytes[offset], bytes[offset + 1]]) as usize;
        let dest_len = u16::from_le_bytes([bytes[offset + 2], bytes[offset + 3]]) as usize;
        if out
            .len()
            .checked_add(dest_len)
            .map_or(true, |total| total > max_output)
        {
            return Err(MapError::OutputCapExceeded {
                limit: max_output,
                offset,
            });
        }
        let start = offset + 4;
        let end = start
            .checked_add(comp_len)
            .ok_or(MapError::TruncatedSegmentedLcw { offset })?;
        if end > bytes.len() {
            return Err(MapError::TruncatedSegmentedLcw { offset });
        }
        let mut dest = vec![0u8; dest_len];
        let written = cnc_lcw_decode::uncompress(&bytes[start..end], &mut dest)
            .map_err(|source| MapError::LcwDecode { offset, source })?;
        if written != dest_len {
            return Err(MapError::SegmentedLcwMismatch {
                offset,
                expected: dest_len,
                actual: written,
            });
        }
        out.extend_from_slice(&dest);
        offset = end;
    }
    Ok(out)
}

/// Decode a segmented-LCW payload: a sequence of chunks, each
/// `u16LE comp_len, u16LE dest_len` followed by `comp_len` bytes of LCW
/// data decompressing to `dest_len` bytes (8192 per chunk in probed RA
/// packs). Chunks are concatenated in order.
///
/// Delegates to [`decode_segmented_lcw_capped`] with
/// [`MAX_SEGMENTED_LCW_OUTPUT`]. Bounds-checked: a short header or
/// chunk body is [`MapError::TruncatedSegmentedLcw`], exceeding the cap
/// is [`MapError::OutputCapExceeded`], an LCW failure is
/// [`MapError::LcwDecode`], and a chunk whose decompressed length
/// differs from its header is [`MapError::SegmentedLcwMismatch`]. Empty
/// input decodes to empty.
pub fn decode_segmented_lcw(bytes: &[u8]) -> Result<Vec<u8>, MapError> {
    decode_segmented_lcw_capped(bytes, MAX_SEGMENTED_LCW_OUTPUT)
}

/// Decoded RA `[MapPack]` planes, each a fixed 128x128 grid (stride 128).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapPackData {
    /// Tile plane: 16384 LE `u16` cells, row-major, stride 128.
    pub tiles: Vec<u16>,
    /// Extra plane: 16384 `u8` cells, row-major, stride 128.
    ///
    /// Semantics: sub-cell index within tile footprint. For a cell in a
    /// connected same-tile component, value is
    /// `(y - minY) * bboxW + (x - minX)` over that component's bounding
    /// box (e.g. 2x2 tile -> 0..=3, 3x2 tile -> 0..=5). Value 255 is the
    /// no-tile/single-cell sentinel: tile `0xFFFF` -> 255 and tile 0 -> 255.
    /// Evidence: formula matches 987/989 (99.8%) SCMC0EA cells inside
    /// non-`0xFFFF`/non-0 cells; cross-checks on other maps match
    /// 81%/72%, consistent with merged-component origin ambiguity
    /// (adjacent same-tile components sharing one bounding-box origin).
    pub extra: Vec<u8>,
}

/// Decode an RA `[MapPack]` string: base64 ([`decode_pack`]) then
/// segmented LCW capped at [`MAP_PACK_TOTAL_BYTES`]
/// ([`decode_segmented_lcw_capped`]). The decoded payload must be
/// exactly [`MAP_PACK_TOTAL_BYTES`] bytes: a 32768-byte LE `u16` tile
/// plane followed by a 16384-byte `u8` extra plane, both 128x128.
/// Extra plane semantics: sub-cell index within tile footprint
/// (`(y - minY) * bboxW + (x - minX)` over connected same-tile
/// component; 2x2 -> 0..=3, 3x2 -> 0..=5); 255 = no-tile/single-cell
/// sentinel (`0xFFFF` tile -> 255, tile 0 -> 255). See [`MapPackData::extra`].
/// Over-cap output is [`MapError::OutputCapExceeded`]; any other
/// wrong length is [`MapError::UnsupportedPackLayout`].
pub fn decode_map_pack(s: &str) -> Result<MapPackData, MapError> {
    let raw = decode_segmented_lcw_capped(&decode_pack(s)?, MAP_PACK_TOTAL_BYTES)?;
    if raw.len() != MAP_PACK_TOTAL_BYTES {
        return Err(MapError::UnsupportedPackLayout { len: raw.len() });
    }
    let tiles = raw[..MAP_PACK_TILE_BYTES]
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    let extra = raw[MAP_PACK_TILE_BYTES..].to_vec();
    Ok(MapPackData { tiles, extra })
}

/// Decode an RA `[OverlayPack]` string: base64 ([`decode_pack`]) then
/// segmented LCW capped at [`OVERLAY_PACK_BYTES`]
/// ([`decode_segmented_lcw_capped`]). The decoded payload must be
/// exactly [`OVERLAY_PACK_BYTES`] bytes (128x128 `u8` cells, stride 128).
/// Over-cap output is [`MapError::OutputCapExceeded`]; any other wrong
/// length is [`MapError::UnsupportedPackLayout`].
pub fn decode_overlay_pack(s: &str) -> Result<Vec<u8>, MapError> {
    let raw = decode_segmented_lcw_capped(&decode_pack(s)?, OVERLAY_PACK_BYTES)?;
    if raw.len() != OVERLAY_PACK_BYTES {
        return Err(MapError::UnsupportedPackLayout { len: raw.len() });
    }
    Ok(raw)
}

/// Bytes per segmented-LCW chunk in RA packs (dest length per chunk).
const SEGMENTED_CHUNK_BYTES: usize = 8192;

/// Encode a segmented-LCW payload: `data` split into 8192-byte chunks,
/// each compressed with [`cnc_lcw_decode::compress`] and framed as
/// `u16LE comp_len, u16LE dest_len` followed by the compressed bytes.
/// Inverse of [`decode_segmented_lcw`].
fn encode_segmented_lcw(data: &[u8]) -> Result<Vec<u8>, MapError> {
    let mut out = Vec::new();
    for chunk in data.chunks(SEGMENTED_CHUNK_BYTES) {
        let mut comp = Vec::new();
        cnc_lcw_decode::compress(chunk, &mut comp).map_err(|source| MapError::LcwEncode {
            offset: out.len(),
            source,
        })?;
        // 8192-byte chunks expand by at most one opcode byte per 63 input
        // bytes plus the terminator, so both lengths always fit `u16`.
        let comp_len = u16::try_from(comp.len())
            .map_err(|_| MapError::UnsupportedPackLayout { len: comp.len() })?;
        let dest_len = u16::try_from(chunk.len())
            .map_err(|_| MapError::UnsupportedPackLayout { len: chunk.len() })?;
        out.extend_from_slice(&comp_len.to_le_bytes());
        out.extend_from_slice(&dest_len.to_le_bytes());
        out.extend_from_slice(&comp);
    }
    Ok(out)
}

/// Standard-base64 encode (alphabet `A-Za-z0-9+/`, `=` padding at the
/// end). Inverse of [`decode_pack`].
fn encode_pack(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for triple in bytes.chunks(3) {
        let n = ((triple[0] as u32) << 16)
            | ((triple.get(1).copied().unwrap_or(0) as u32) << 8)
            | triple.get(2).copied().unwrap_or(0) as u32;
        out.push(ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(ALPHABET[(n >> 12) as usize & 63] as char);
        out.push(if triple.len() > 1 {
            ALPHABET[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if triple.len() > 2 {
            ALPHABET[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// Encode an RA `[MapPack]` string: the 16384 LE `u16` tiles and the
/// 16384-byte extra plane are concatenated (32768 + 16384 bytes), split
/// into 8192-byte segmented-LCW chunks, and standard-base64 encoded.
/// Inverse of [`decode_map_pack`]. Wrong plane lengths are
/// [`MapError::UnsupportedPackLayout`] (tile length in bytes, extra
/// length in bytes, matching [`crop_tiles`]/[`crop_extra`]).
pub fn encode_map_pack(tiles: &[u16], extra: &[u8]) -> Result<String, MapError> {
    let cells = (PACK_GRID_WIDTH * PACK_GRID_HEIGHT) as usize;
    if tiles.len() != cells {
        return Err(MapError::UnsupportedPackLayout {
            len: tiles.len().saturating_mul(2),
        });
    }
    if extra.len() != cells {
        return Err(MapError::UnsupportedPackLayout { len: extra.len() });
    }
    let mut raw = Vec::with_capacity(MAP_PACK_TOTAL_BYTES);
    for tile in tiles {
        raw.extend_from_slice(&tile.to_le_bytes());
    }
    raw.extend_from_slice(extra);
    Ok(encode_pack(&encode_segmented_lcw(&raw)?))
}

/// Encode an RA `[OverlayPack]` string: the 16384-byte overlay plane is
/// split into 8192-byte segmented-LCW chunks and standard-base64
/// encoded. Inverse of [`decode_overlay_pack`]. Any other length is
/// [`MapError::UnsupportedPackLayout`].
pub fn encode_overlay_pack(overlay: &[u8]) -> Result<String, MapError> {
    if overlay.len() != OVERLAY_PACK_BYTES {
        return Err(MapError::UnsupportedPackLayout { len: overlay.len() });
    }
    Ok(encode_pack(&encode_segmented_lcw(overlay)?))
}

fn validate_pack_crop(info: &MapInfo) -> Result<(u32, u32), MapError> {
    let (width, height) = (info.width, info.height);
    if width == 0 || height == 0 {
        return Err(MapError::InvalidDimensions { width, height });
    }
    let out_of_bounds = || MapError::CropOutOfBounds {
        x: info.x,
        y: info.y,
        width,
        height,
    };
    let x_end = info.x.checked_add(width).ok_or_else(out_of_bounds)?;
    let y_end = info.y.checked_add(height).ok_or_else(out_of_bounds)?;
    if x_end > PACK_GRID_WIDTH || y_end > PACK_GRID_HEIGHT {
        return Err(out_of_bounds());
    }
    Ok((x_end, y_end))
}

/// Crop the `[Map]` rectangle out of a decoded MapPack tile plane
/// (fixed 128x128 grid, stride 128). Returns `width * height` cells in
/// row-major order. Zero dimensions are
/// [`MapError::InvalidDimensions`]; a rectangle outside the grid is
/// [`MapError::CropOutOfBounds`]; a wrong-sized plane is
/// [`MapError::UnsupportedPackLayout`].
pub fn crop_tiles(data: &MapPackData, info: &MapInfo) -> Result<Vec<u16>, MapError> {
    let (x_end, y_end) = validate_pack_crop(info)?;
    let expected = (PACK_GRID_WIDTH * PACK_GRID_HEIGHT) as usize;
    if data.tiles.len() != expected {
        return Err(MapError::UnsupportedPackLayout {
            len: data.tiles.len().saturating_mul(2),
        });
    }
    let mut cells = Vec::with_capacity((info.width as usize) * (info.height as usize));
    for row in info.y..y_end {
        for col in info.x..x_end {
            cells.push(data.tiles[(row * PACK_GRID_WIDTH + col) as usize]);
        }
    }
    Ok(cells)
}

/// Crop the `[Map]` rectangle out of a decoded MapPack extra plane
/// (fixed 128x128 grid, stride 128). See [`crop_tiles`] for errors.
pub fn crop_extra(data: &MapPackData, info: &MapInfo) -> Result<Vec<u8>, MapError> {
    let (x_end, y_end) = validate_pack_crop(info)?;
    let expected = (PACK_GRID_WIDTH * PACK_GRID_HEIGHT) as usize;
    if data.extra.len() != expected {
        return Err(MapError::UnsupportedPackLayout {
            len: data.extra.len(),
        });
    }
    let mut cells = Vec::with_capacity((info.width as usize) * (info.height as usize));
    for row in info.y..y_end {
        for col in info.x..x_end {
            cells.push(data.extra[(row * PACK_GRID_WIDTH + col) as usize]);
        }
    }
    Ok(cells)
}

/// Crop the `[Map]` rectangle out of a decoded OverlayPack plane
/// (fixed 128x128 grid, stride 128). See [`crop_tiles`] for errors.
pub fn crop_overlay(overlay: &[u8], info: &MapInfo) -> Result<Vec<u8>, MapError> {
    let (x_end, y_end) = validate_pack_crop(info)?;
    let expected = (PACK_GRID_WIDTH * PACK_GRID_HEIGHT) as usize;
    if overlay.len() != expected {
        return Err(MapError::UnsupportedPackLayout { len: overlay.len() });
    }
    let mut cells = Vec::with_capacity((info.width as usize) * (info.height as usize));
    for row in info.y..y_end {
        for col in info.x..x_end {
            cells.push(overlay[(row * PACK_GRID_WIDTH + col) as usize]);
        }
    }
    Ok(cells)
}

/// Join a pack section's values in numeric key order (`1`, `2`, ...).
/// Returns `None` when the section is absent.
fn joined_pack(map: &Map, section: &str) -> Option<String> {
    let section = map.section(section)?;
    let mut entries: Vec<(u32, &str)> = section
        .entries
        .iter()
        .filter_map(|e| parse_cell_key(&e.key).map(|k| (k, e.value.as_str())))
        .collect();
    entries.sort_by_key(|&(k, _)| k);
    Some(entries.iter().map(|&(_, v)| v).collect())
}

/// A loaded scenario: parsed INI plus decoded BIN cells when a sibling
/// `.BIN` exists and matches a supported layout (clean exact-size, or the
/// fixed 64x64 grid cropped to the `[Map]` rectangle), plus decoded RA
/// pack planes when `[MapPack]`/`[OverlayPack]` sections are present.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapFile {
    pub map: Map,
    /// Decoded cells from the sibling `.BIN`, `None` for INI-only maps.
    pub bin_cells: Option<Vec<u16>>,
    /// Path of the sibling `.BIN` that was read, if any.
    pub bin_path: Option<PathBuf>,
    /// Decoded `[MapPack]` planes, `None` when the section is absent.
    pub map_pack: Option<MapPackData>,
    /// Decoded `[OverlayPack]` plane, `None` when the section is absent.
    pub overlay_pack: Option<Vec<u8>>,
}

/// Load a scenario from an `.INI` path, reading the sibling `.BIN`
/// (same stem, `.BIN` or `.bin`) when present. RA INI-only maps load
/// with `bin_cells: None`. An 8192-byte BIN is cropped from the fixed
/// 64x64 grid via [`parse_bin_cropped`] (an out-of-grid rectangle is
/// [`MapError::CropOutOfBounds`]); other BINs must match the clean
/// exact-size layout of [`parse_bin`]. A present-but-unsupported BIN
/// layout is a [`MapError::UnsupportedBinLayout`] error, not silently
/// skipped. Present `[MapPack]`/`[OverlayPack]` sections are decoded via
/// [`decode_map_pack`]/[`decode_overlay_pack`] (values joined in numeric
/// key order); a decode failure propagates as a named error. Absent
/// sections leave the pack fields `None`.
pub fn load(path: &Path) -> Result<MapFile, MapError> {
    let text = std::fs::read_to_string(path)?;
    let map = parse_ini(&text)?;

    let mut bin_path: Option<PathBuf> = None;
    for ext in ["BIN", "bin"] {
        let candidate = path.with_extension(ext);
        if candidate.exists() {
            bin_path = Some(candidate);
            break;
        }
    }

    let bin_cells = match &bin_path {
        Some(p) => {
            let bytes = std::fs::read(p)?;
            Some(if bytes.len() == 8192 {
                parse_bin_cropped(&bytes, &map.info)?
            } else {
                parse_bin(&bytes, map.info.width, map.info.height)?
            })
        }
        None => None,
    };

    let map_pack = match joined_pack(&map, "MapPack") {
        Some(s) => Some(decode_map_pack(&s)?),
        None => None,
    };
    let overlay_pack = match joined_pack(&map, "OverlayPack") {
        Some(s) => Some(decode_overlay_pack(&s)?),
        None => None,
    };

    Ok(MapFile {
        map,
        bin_cells,
        bin_path,
        map_pack,
        overlay_pack,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Synthetic INI mirroring the probed structure; invented names/values.
    const INI: &str = "\
[Basic]\n\
Name=Invented Canyon\n\
Player=GoodGuy\n\
Author=Somebody\n\
Theme=No Theme\n\
\n\
[Map]\n\
X=2\n\
Y=3\n\
Width=4\n\
Height=3\n\
Theater=temperate\n\
\n\
[Terrain]\n\
11=XX01\n\
7=rock9,None\n\
\n\
[Infantry]\n\
030=GoodGuy,E1,256,123,0,Guard,0,None\n\
\n\
[Waypoints]\n\
0=42\n\
1=43\n\
\n\
[GoodGuy]\n\
Allies=GoodGuy\n\
Credits=500\n\
";

    #[test]
    fn parses_typed_map_and_basic() {
        let map = parse_ini(INI).unwrap();
        assert_eq!(map.info.x, 2);
        assert_eq!(map.info.y, 3);
        assert_eq!(map.info.width, 4);
        assert_eq!(map.info.height, 3);
        assert_eq!(map.info.theater, "temperate");
        assert_eq!(map.basic.name.as_deref(), Some("Invented Canyon"));
        assert_eq!(map.basic.player.as_deref(), Some("GoodGuy"));
        assert_eq!(map.basic.author.as_deref(), Some("Somebody"));
    }

    #[test]
    fn preserves_section_order_and_raw_entries() {
        let map = parse_ini(INI).unwrap();
        let names: Vec<&str> = map.sections.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "Basic",
                "Map",
                "Terrain",
                "Infantry",
                "Waypoints",
                "GoodGuy"
            ]
        );
        assert_eq!(map.section("terrain").unwrap().get("11"), Some("XX01"));
        assert_eq!(map.entries("GoodGuy").len(), 2);
        assert!(map.section("Nope").is_none());
        assert!(map.entries("Nope").is_empty());
    }

    #[test]
    fn map_keys_are_case_and_order_insensitive() {
        let text = "[Map]\nheight=2\nTHEATER=desert\nWidth=5\ny=1\nx=0\n";
        let map = parse_ini(text).unwrap();
        assert_eq!((map.info.width, map.info.height), (5, 2));
        assert_eq!(map.info.theater, "desert");
        assert_eq!(map.basic, BasicInfo::default());
    }

    #[test]
    fn numeric_cell_key_helper() {
        assert_eq!(parse_cell_key("519"), Some(519));
        assert_eq!(parse_cell_key("030"), Some(30));
        assert_eq!(parse_cell_key(" 42 "), Some(42));
        assert_eq!(parse_cell_key("Name"), None);
        assert_eq!(parse_cell_key(""), None);
        assert_eq!(parse_cell_key("-1"), None);
        assert_eq!(parse_cell_key("99999999999999999999"), None);
    }

    #[test]
    fn cell_placements_and_value_split() {
        let map = parse_ini(INI).unwrap();
        let terrain = map.cell_placements("Terrain");
        assert_eq!(terrain.len(), 2);
        assert_eq!(terrain[0].cell, 11);
        assert_eq!(terrain[0].value, "XX01");
        assert_eq!(terrain[1].cell, 7);

        let infantry = map.cell_placements("infantry");
        assert_eq!(infantry.len(), 1);
        assert_eq!(infantry[0].cell, 30);
        assert_eq!(infantry[0].key, "030");
        let fields = split_placement_value(infantry[0].value);
        assert_eq!(
            fields,
            ["GoodGuy", "E1", "256", "123", "0", "Guard", "0", "None"]
        );

        let waypoints = map.cell_placements("Waypoints");
        assert_eq!(waypoints.len(), 2);
        assert_eq!(waypoints[1].value, "43");

        // Named-key sections yield no cell placements.
        assert!(map.cell_placements("GoodGuy").is_empty());
    }

    #[test]
    fn parse_bin_two_bytes_per_cell_le() {
        let cells = [0u16, 1, 255, 256, 4096, 65535];
        let mut bytes = Vec::new();
        for c in cells {
            bytes.extend_from_slice(&c.to_le_bytes());
        }
        let decoded = parse_bin(&bytes, 3, 2).unwrap();
        assert_eq!(decoded, cells);
    }

    #[test]
    fn parse_bin_rejects_wrong_size_and_zero_dims() {
        // Real TD BIN shape: fixed 8192 bytes for a non-64x64 map.
        let err = parse_bin(&vec![0u8; 8192], 52, 54).unwrap_err();
        assert!(matches!(
            err,
            MapError::UnsupportedBinLayout {
                size: 8192,
                width: 52,
                height: 54
            }
        ));
        assert!(matches!(
            parse_bin(&[0u8; 3], 2, 2).unwrap_err(),
            MapError::UnsupportedBinLayout { size: 3, .. }
        ));
        assert!(matches!(
            parse_bin(&[], 0, 4).unwrap_err(),
            MapError::InvalidDimensions {
                width: 0,
                height: 4
            }
        ));
        assert!(matches!(
            parse_bin(&[], 4, 0).unwrap_err(),
            MapError::InvalidDimensions {
                width: 4,
                height: 0
            }
        ));
    }

    #[test]
    fn parse_bin_huge_dims_display_no_panic() {
        let err = parse_bin(&[], u32::MAX, u32::MAX).unwrap_err();
        assert!(matches!(err, MapError::UnsupportedBinLayout { .. }));
        let text = err.to_string();
        assert!(text.contains("4294967295x4294967295"), "{text}");
        assert!(text.contains(&u64::MAX.to_string()), "{text}");
    }

    fn grid64_bytes() -> Vec<u8> {
        // Cell value encodes its own index (y*64+x), so a crop is checkable.
        let mut bytes = Vec::with_capacity(8192);
        for idx in 0..4096u16 {
            bytes.extend_from_slice(&idx.to_le_bytes());
        }
        bytes
    }

    #[test]
    fn parse_bin_cropped_crops_rect_from_64_grid() {
        let info = MapInfo {
            x: 2,
            y: 3,
            width: 4,
            height: 3,
            theater: "temperate".into(),
        };
        let cropped = parse_bin_cropped(&grid64_bytes(), &info).unwrap();
        assert_eq!(
            cropped,
            [194, 195, 196, 197, 258, 259, 260, 261, 322, 323, 324, 325]
        );
        // Full-grid map crops to the whole grid.
        let full = MapInfo {
            x: 0,
            y: 0,
            width: 64,
            height: 64,
            theater: "desert".into(),
        };
        let all = parse_bin_cropped(&grid64_bytes(), &full).unwrap();
        assert_eq!(all.len(), 4096);
        assert_eq!(all[4095], 4095);
    }

    #[test]
    fn parse_bin_cropped_rejects_bad_size_overflow_and_zero_dims() {
        let info = MapInfo {
            x: 2,
            y: 3,
            width: 4,
            height: 3,
            theater: "temperate".into(),
        };
        assert!(matches!(
            parse_bin_cropped(&vec![0u8; 8191], &info).unwrap_err(),
            MapError::UnsupportedBinLayout { size: 8191, .. }
        ));
        assert!(matches!(
            parse_bin_cropped(&[0u8; 24], &info).unwrap_err(),
            MapError::UnsupportedBinLayout { size: 24, .. }
        ));
        let overflow = MapInfo {
            x: 62,
            width: 4,
            ..info.clone()
        };
        assert!(matches!(
            parse_bin_cropped(&grid64_bytes(), &overflow).unwrap_err(),
            MapError::CropOutOfBounds {
                x: 62,
                y: 3,
                width: 4,
                height: 3
            }
        ));
        // u32-overflowing rectangle is also CropOutOfBounds, not Unsupported.
        let u32_overflow = MapInfo {
            x: u32::MAX,
            width: 4,
            ..info.clone()
        };
        assert!(matches!(
            parse_bin_cropped(&grid64_bytes(), &u32_overflow).unwrap_err(),
            MapError::CropOutOfBounds {
                x: u32::MAX,
                y: 3,
                width: 4,
                height: 3
            }
        ));
        let y_overflow = MapInfo {
            y: 62,
            height: 4,
            ..info.clone()
        };
        assert!(matches!(
            parse_bin_cropped(&grid64_bytes(), &y_overflow).unwrap_err(),
            MapError::CropOutOfBounds {
                x: 2,
                y: 62,
                width: 4,
                height: 4
            }
        ));
        let zero = MapInfo { width: 0, ..info };
        assert!(matches!(
            parse_bin_cropped(&grid64_bytes(), &zero).unwrap_err(),
            MapError::InvalidDimensions {
                width: 0,
                height: 3
            }
        ));
    }

    #[test]
    fn decode_pack_standard_base64() {
        assert_eq!(decode_pack("aGVsbG8=").unwrap(), b"hello");
        assert_eq!(decode_pack("AAAA").unwrap(), [0, 0, 0]);
        assert_eq!(decode_pack("////").unwrap(), [0xFF, 0xFF, 0xFF]);
        assert_eq!(decode_pack("AAEC").unwrap(), [0, 1, 2]);
        assert_eq!(decode_pack("AQI=").unwrap(), [1, 2]);
        assert_eq!(decode_pack("AQ==").unwrap(), [1]);
        // Whitespace (70-char INI line breaks) is ignored.
        assert_eq!(decode_pack("aGVs\nbG8=\n").unwrap(), b"hello");
        assert_eq!(decode_pack("").unwrap(), Vec::<u8>::new());
        assert_eq!(decode_pack("  \n").unwrap(), Vec::<u8>::new());
    }

    #[test]
    fn decode_pack_rejects_malformed() {
        for bad in ["ABC", "AB*=", "AB==AAAA", "A===", "====", "AB=C", "aGVsbG8"] {
            assert!(
                matches!(
                    decode_pack(bad).unwrap_err(),
                    MapError::UnsupportedPackEncoding { .. }
                ),
                "{bad:?} must be rejected"
            );
        }
        let err = decode_pack("ABC").unwrap_err();
        assert!(err.to_string().contains("3 chars"), "{err}");
    }

    #[test]
    fn bad_ini_inputs_are_named_errors() {
        assert!(matches!(
            parse_ini("").unwrap_err(),
            MapError::MissingSection(_)
        ));
        assert!(matches!(
            parse_ini("[Basic]\nName=X\n").unwrap_err(),
            MapError::MissingSection(_)
        ));
        assert!(matches!(
            parse_ini("[Map]\nX=1\nY=1\nWidth=4\nHeight=3\n").unwrap_err(),
            MapError::MissingKey { .. }
        ));
        assert!(matches!(
            parse_ini("[Map]\nX=1\nY=1\nWidth=wide\nHeight=3\nTheater=t\n").unwrap_err(),
            MapError::InvalidInt { .. }
        ));
        assert!(matches!(
            parse_ini("[Map]\nX=1\nY=1\nWidth=0\nHeight=3\nTheater=t\n").unwrap_err(),
            MapError::InvalidDimensions {
                width: 0,
                height: 3
            }
        ));
        assert!(matches!(
            parse_ini("[Map]\nX=1\nY=1\nWidth=4\nHeight=3\nTheater=\n").unwrap_err(),
            MapError::InvalidValue { .. }
        ));
        assert!(matches!(
            parse_ini("Name=orphan\n[Map]\nX=1\n").unwrap_err(),
            MapError::MalformedLine { .. }
        ));
        assert!(matches!(
            parse_ini("[Map\nX=1\n").unwrap_err(),
            MapError::MalformedLine { .. }
        ));
        assert!(matches!(
            parse_ini("[Map]\nnot an entry\n").unwrap_err(),
            MapError::MalformedLine { .. }
        ));
        assert!(matches!(
            parse_ini("[Map]\n=novalue\n").unwrap_err(),
            MapError::MalformedLine { .. }
        ));
    }

    #[test]
    fn truncated_inputs_never_panic() {
        // Every prefix of a valid INI and of a valid BIN must either parse
        // or return a named error; a panic fails this test.
        for end in 0..=INI.len() {
            let _ = parse_ini(&INI[..end]);
        }
        let mut bytes = Vec::new();
        for c in [7u16, 8, 9, 10, 11, 12] {
            bytes.extend_from_slice(&c.to_le_bytes());
        }
        for end in 0..=bytes.len() {
            let _ = parse_bin(&bytes[..end], 3, 2);
        }
        // Garbage bytes as BIN at assorted dims.
        for size in [0usize, 1, 2, 3, 17, 8191, 8192, 8193] {
            let _ = parse_bin(&vec![0xABu8; size], 52, 54);
            let _ = parse_bin(&vec![0xABu8; size], 64, 64);
        }
        // Cropped BIN and pack decoding must not panic on any prefix.
        let info = MapInfo {
            x: 2,
            y: 3,
            width: 4,
            height: 3,
            theater: "temperate".into(),
        };
        let grid = grid64_bytes();
        for end in 0..=grid.len() {
            let _ = parse_bin_cropped(&grid[..end], &info);
        }
        for end in 0..=8 {
            let _ = decode_pack(&"aGVsbG8="[..end]);
        }
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cnc-map-test-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn load_ini_only_and_ini_bin_pair() {
        let dir = temp_dir("load");
        let ini_path = dir.join("SCX99EA.INI");
        std::fs::write(&ini_path, INI).unwrap();

        // INI-only (RA shape).
        let loaded = load(&ini_path).unwrap();
        assert_eq!(loaded.map.info.width, 4);
        assert_eq!(loaded.bin_cells, None);
        assert_eq!(loaded.bin_path, None);
        assert_eq!(loaded.map_pack, None);
        assert_eq!(loaded.overlay_pack, None);

        // Sibling BIN with clean 2B/cell layout for the 4x3 map.
        let cells: Vec<u16> = (0..12).collect();
        let mut bytes = Vec::new();
        for c in &cells {
            bytes.extend_from_slice(&c.to_le_bytes());
        }
        std::fs::write(dir.join("SCX99EA.BIN"), &bytes).unwrap();
        let loaded = load(&ini_path).unwrap();
        assert_eq!(loaded.bin_cells.as_deref(), Some(cells.as_slice()));
        assert_eq!(loaded.bin_path, Some(dir.join("SCX99EA.BIN")));

        // Real TD shape: 8192-byte BIN is cropped from the 64x64 grid
        // (INI rect is X=2,Y=3,4x3), so all-zero cells load as 12 zeros.
        std::fs::write(dir.join("SCX99EA.BIN"), vec![0u8; 8192]).unwrap();
        let loaded = load(&ini_path).unwrap();
        assert_eq!(loaded.bin_cells.as_deref(), Some(vec![0u16; 12].as_slice()));

        // Present-but-unsupported BIN size is a named error.
        std::fs::write(dir.join("SCX99EA.BIN"), vec![0u8; 100]).unwrap();
        assert!(matches!(
            load(&ini_path).unwrap_err(),
            MapError::UnsupportedBinLayout { size: 100, .. }
        ));

        // 8192-byte BIN with out-of-grid rect surfaces CropOutOfBounds.
        std::fs::write(
            &ini_path,
            "[Map]\nX=62\nY=3\nWidth=4\nHeight=3\nTheater=temperate\n",
        )
        .unwrap();
        std::fs::write(dir.join("SCX99EA.BIN"), vec![0u8; 8192]).unwrap();
        assert!(matches!(
            load(&ini_path).unwrap_err(),
            MapError::CropOutOfBounds {
                x: 62,
                y: 3,
                width: 4,
                height: 3
            }
        ));

        // Missing INI is an Io error, not a panic.
        assert!(matches!(
            load(&dir.join("NOPE.INI")).unwrap_err(),
            MapError::Io(_)
        ));

        let _ = std::fs::remove_dir_all(&dir);
    }

    fn tile_at(i: usize) -> u16 {
        ((i * 37) % 4096) as u16
    }

    fn extra_at(i: usize) -> u8 {
        (i % 251) as u8
    }

    fn overlay_at(i: usize) -> u8 {
        ((i * 13) % 256) as u8
    }

    fn synthetic_planes() -> (Vec<u16>, Vec<u8>, Vec<u8>) {
        let tiles: Vec<u16> = (0..16384).map(tile_at).collect();
        let extra: Vec<u8> = (0..16384).map(extra_at).collect();
        let overlay: Vec<u8> = (0..16384).map(overlay_at).collect();
        (tiles, extra, overlay)
    }

    fn segmented_encode(data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        for chunk in data.chunks(8192) {
            let mut comp = Vec::new();
            cnc_lcw_decode::compress(chunk, &mut comp).unwrap();
            out.extend_from_slice(&(comp.len() as u16).to_le_bytes());
            out.extend_from_slice(&(chunk.len() as u16).to_le_bytes());
            out.extend_from_slice(&comp);
        }
        out
    }

    fn b64_encode(data: &[u8]) -> String {
        const ALPHABET: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for quad in data.chunks(3) {
            let b = [
                quad[0],
                *quad.get(1).unwrap_or(&0),
                *quad.get(2).unwrap_or(&0),
            ];
            let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
            out.push(ALPHABET[(n >> 18) as usize & 63] as char);
            out.push(ALPHABET[(n >> 12) as usize & 63] as char);
            out.push(if quad.len() > 1 {
                ALPHABET[(n >> 6) as usize & 63] as char
            } else {
                '='
            });
            out.push(if quad.len() > 2 {
                ALPHABET[n as usize & 63] as char
            } else {
                '='
            });
        }
        out
    }

    fn pack_string(data: &[u8]) -> String {
        b64_encode(&segmented_encode(data))
    }

    fn pack_info() -> MapInfo {
        MapInfo {
            x: 2,
            y: 3,
            width: 4,
            height: 3,
            theater: "temperate".into(),
        }
    }

    #[test]
    fn map_pack_roundtrip_and_crop() {
        let (tiles, extra, _) = synthetic_planes();
        let mut raw = Vec::new();
        for t in &tiles {
            raw.extend_from_slice(&t.to_le_bytes());
        }
        raw.extend_from_slice(&extra);
        let decoded = decode_map_pack(&pack_string(&raw)).unwrap();
        assert_eq!(decoded.tiles, tiles);
        assert_eq!(decoded.extra, extra);

        let info = pack_info();
        let cropped_tiles = crop_tiles(&decoded, &info).unwrap();
        let expected_tiles: Vec<u16> = (0..3)
            .flat_map(|r| (0..4).map(move |c| tile_at((3 + r) * 128 + (2 + c))))
            .collect();
        assert_eq!(cropped_tiles, expected_tiles);
        let cropped_extra = crop_extra(&decoded, &info).unwrap();
        let expected_extra: Vec<u8> = (0..3)
            .flat_map(|r| (0..4).map(move |c| extra_at((3 + r) * 128 + (2 + c))))
            .collect();
        assert_eq!(cropped_extra, expected_extra);
    }

    #[test]
    fn overlay_pack_roundtrip_and_crop() {
        let (_, _, overlay) = synthetic_planes();
        let decoded = decode_overlay_pack(&pack_string(&overlay)).unwrap();
        assert_eq!(decoded, overlay);
        let cropped = crop_overlay(&decoded, &pack_info()).unwrap();
        let expected: Vec<u8> = (0..3)
            .flat_map(|r| (0..4).map(move |c| overlay_at((3 + r) * 128 + (2 + c))))
            .collect();
        assert_eq!(cropped, expected);
    }

    #[test]
    fn segmented_lcw_truncated_and_mismatch_are_named_errors() {
        let payload = segmented_encode(b"hello world hello world hello");
        assert_eq!(
            decode_segmented_lcw(&payload).unwrap(),
            b"hello world hello world hello"
        );
        // Every prefix must error or succeed, never panic.
        for end in 0..=payload.len() {
            let _ = decode_segmented_lcw(&payload[..end]);
        }
        assert!(matches!(
            decode_segmented_lcw(&payload[..1]).unwrap_err(),
            MapError::TruncatedSegmentedLcw { offset: 0 }
        ));
        assert!(matches!(
            decode_segmented_lcw(&payload[..payload.len() - 1]).unwrap_err(),
            MapError::TruncatedSegmentedLcw { offset: 0 }
        ));
        // Header dest_len larger than the chunk actually produces.
        let mut comp = Vec::new();
        cnc_lcw_decode::compress(b"hello world hello", &mut comp).unwrap();
        let mut bad = Vec::new();
        bad.extend_from_slice(&(comp.len() as u16).to_le_bytes());
        bad.extend_from_slice(&((b"hello world hello".len() + 5) as u16).to_le_bytes());
        bad.extend_from_slice(&comp);
        assert!(matches!(
            decode_segmented_lcw(&bad).unwrap_err(),
            MapError::SegmentedLcwMismatch {
                offset: 0,
                expected: 22,
                actual: 17
            }
        ));
        assert_eq!(decode_segmented_lcw(&[]).unwrap(), Vec::<u8>::new());
    }

    #[test]
    fn segmented_lcw_capped_rejects_amplification_before_alloc() {
        assert_eq!(MAX_SEGMENTED_LCW_OUTPUT, 64 * 1024 * 1024);
        // Lying header: dest_len 65535 over a tiny "hello" chunk. Cap
        // fires from the header, before decompression/mismatch checks.
        let mut comp = Vec::new();
        cnc_lcw_decode::compress(b"hello", &mut comp).unwrap();
        let mut lying = Vec::new();
        lying.extend_from_slice(&(comp.len() as u16).to_le_bytes());
        lying.extend_from_slice(&65535u16.to_le_bytes());
        lying.extend_from_slice(&comp);
        assert!(matches!(
            decode_segmented_lcw_capped(&lying, 1024).unwrap_err(),
            MapError::OutputCapExceeded {
                limit: 1024,
                offset: 0
            }
        ));
        // Valid chunk: 65535 zero bytes compresses small. Repeating it
        // 4x is a small input claiming 262140 output bytes.
        let mut comp = Vec::new();
        cnc_lcw_decode::compress(&vec![0u8; 65535], &mut comp).unwrap();
        let mut chunk = Vec::new();
        chunk.extend_from_slice(&(comp.len() as u16).to_le_bytes());
        chunk.extend_from_slice(&65535u16.to_le_bytes());
        chunk.extend_from_slice(&comp);
        let mut payload = Vec::new();
        for _ in 0..4 {
            payload.extend_from_slice(&chunk);
        }
        assert!(payload.len() < 65535, "crafted input stays small");
        // Cap allowing one chunk but not two fails at the second chunk.
        assert!(matches!(
            decode_segmented_lcw_capped(&payload, 100_000).unwrap_err(),
            MapError::OutputCapExceeded {
                limit: 100_000,
                offset,
            } if offset == chunk.len()
        ));
        // Exact-boundary cap is accepted; one byte under is not.
        assert_eq!(
            decode_segmented_lcw_capped(&chunk, 65535).unwrap().len(),
            65535
        );
        assert!(matches!(
            decode_segmented_lcw_capped(&chunk, 65534).unwrap_err(),
            MapError::OutputCapExceeded {
                limit: 65534,
                offset: 0
            }
        ));
    }

    #[test]
    fn pack_decoders_cap_overlong_and_accept_exact_boundary() {
        let (tiles, extra, overlay) = synthetic_planes();
        // Exact-boundary payloads decode (49152 / 16384).
        assert_eq!(
            decode_overlay_pack(&pack_string(&overlay)).unwrap(),
            overlay
        );
        let mut raw = Vec::new();
        for t in &tiles {
            raw.extend_from_slice(&t.to_le_bytes());
        }
        raw.extend_from_slice(&extra);
        assert!(decode_map_pack(&pack_string(&raw)).is_ok());
        // One byte over the cap aborts as OutputCapExceeded, not layout.
        let mut over_overlay = overlay.clone();
        over_overlay.push(0);
        assert!(matches!(
            decode_overlay_pack(&pack_string(&over_overlay)).unwrap_err(),
            MapError::OutputCapExceeded {
                limit: OVERLAY_PACK_BYTES,
                ..
            }
        ));
        raw.push(0);
        assert!(matches!(
            decode_map_pack(&pack_string(&raw)).unwrap_err(),
            MapError::OutputCapExceeded {
                limit: MAP_PACK_TOTAL_BYTES,
                ..
            }
        ));
    }

    #[test]
    fn pack_decoders_reject_wrong_total_length() {
        assert!(matches!(
            decode_map_pack(&pack_string(&[1, 2, 3])).unwrap_err(),
            MapError::UnsupportedPackLayout { len: 3 }
        ));
        assert!(matches!(
            decode_overlay_pack(&pack_string(&[1, 2, 3])).unwrap_err(),
            MapError::UnsupportedPackLayout { len: 3 }
        ));
    }

    #[test]
    fn pack_crops_reject_out_of_bounds_zero_and_wrong_plane() {
        let (tiles, extra, overlay) = synthetic_planes();
        let data = MapPackData { tiles, extra };
        let info = pack_info();
        let overflow = MapInfo {
            x: 127,
            width: 2,
            ..info.clone()
        };
        assert!(matches!(
            crop_tiles(&data, &overflow).unwrap_err(),
            MapError::CropOutOfBounds {
                x: 127,
                y: 3,
                width: 2,
                height: 3
            }
        ));
        assert!(matches!(
            crop_overlay(&overlay, &overflow).unwrap_err(),
            MapError::CropOutOfBounds { .. }
        ));
        let zero = MapInfo { width: 0, ..info };
        assert!(matches!(
            crop_extra(&data, &zero).unwrap_err(),
            MapError::InvalidDimensions {
                width: 0,
                height: 3
            }
        ));
        let short = MapPackData {
            tiles: vec![0u16; 10],
            extra: vec![0u8; 10],
        };
        assert!(matches!(
            crop_tiles(&short, &pack_info()).unwrap_err(),
            MapError::UnsupportedPackLayout { len: 20 }
        ));
        assert!(matches!(
            crop_overlay(&[0u8; 10], &pack_info()).unwrap_err(),
            MapError::UnsupportedPackLayout { len: 10 }
        ));
    }

    fn numbered_pack_lines(section: &str, encoded: &str, reverse: bool) -> String {
        let chunks: Vec<&str> = encoded
            .as_bytes()
            .chunks(70)
            .map(|c| std::str::from_utf8(c).unwrap())
            .collect();
        let mut lines: Vec<String> = chunks
            .iter()
            .enumerate()
            .map(|(i, c)| format!("{}={c}", i + 1))
            .collect();
        if reverse {
            lines.reverse();
        }
        format!("[{section}]\n{}\n", lines.join("\n"))
    }

    #[test]
    fn load_decodes_map_and_overlay_packs() {
        let (tiles, extra, overlay) = synthetic_planes();
        let mut raw = Vec::new();
        for t in &tiles {
            raw.extend_from_slice(&t.to_le_bytes());
        }
        raw.extend_from_slice(&extra);
        // MapPack lines written in reverse file order: load() must join
        // values in numeric key order, not file order.
        let text = format!(
            "[Map]\nX=2\nY=3\nWidth=4\nHeight=3\nTheater=temperate\n\n{}\n{}",
            numbered_pack_lines("MapPack", &pack_string(&raw), true),
            numbered_pack_lines("OverlayPack", &pack_string(&overlay), false)
        );
        let dir = temp_dir("loadpacks");
        let ini_path = dir.join("SCPACK.INI");
        std::fs::write(&ini_path, &text).unwrap();
        let loaded = load(&ini_path).unwrap();
        let pack = loaded.map_pack.as_ref().unwrap();
        assert_eq!(pack.tiles, tiles);
        assert_eq!(pack.extra, extra);
        assert_eq!(loaded.overlay_pack.as_deref(), Some(overlay.as_slice()));
        assert_eq!(loaded.bin_cells, None);

        // Present-but-wrong-length MapPack propagates a named error.
        let bad_text = format!(
            "[Map]\nX=2\nY=3\nWidth=4\nHeight=3\nTheater=temperate\n\n{}",
            numbered_pack_lines("MapPack", &pack_string(&[1, 2, 3]), false)
        );
        std::fs::write(&ini_path, &bad_text).unwrap();
        assert!(matches!(
            load(&ini_path).unwrap_err(),
            MapError::UnsupportedPackLayout { len: 3 }
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn encode_pack_standard_base64() {
        assert_eq!(encode_pack(b"hello"), "aGVsbG8=");
        assert_eq!(encode_pack(&[0, 0, 0]), "AAAA");
        assert_eq!(encode_pack(&[0xFF, 0xFF, 0xFF]), "////");
        assert_eq!(encode_pack(&[1]), "AQ==");
        assert_eq!(encode_pack(&[1, 2]), "AQI=");
        assert_eq!(encode_pack(b""), "");
    }

    #[test]
    fn encode_map_pack_roundtrip_synthetic_planes() {
        let (tiles, extra, _) = synthetic_planes();
        let encoded = encode_map_pack(&tiles, &extra).unwrap();
        let mut raw = Vec::new();
        for tile in &tiles {
            raw.extend_from_slice(&tile.to_le_bytes());
        }
        raw.extend_from_slice(&extra);
        // Matches the independent test-local segmented-LCW + base64 oracle.
        assert_eq!(encoded, pack_string(&raw));
        assert_eq!(encoded.len() % 4, 0);
        assert!(encoded
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/' || b == b'='));
        let decoded = decode_map_pack(&encoded).unwrap();
        assert_eq!(decoded.tiles, tiles);
        assert_eq!(decoded.extra, extra);
        assert_eq!(
            decode_segmented_lcw(&decode_pack(&encoded).unwrap()).unwrap(),
            raw
        );
    }

    #[test]
    fn encode_overlay_pack_roundtrip() {
        let (_, _, overlay) = synthetic_planes();
        let encoded = encode_overlay_pack(&overlay).unwrap();
        assert_eq!(encoded, pack_string(&overlay));
        assert_eq!(decode_overlay_pack(&encoded).unwrap(), overlay);
        assert_eq!(
            decode_segmented_lcw(&decode_pack(&encoded).unwrap()).unwrap(),
            overlay
        );
    }

    #[test]
    fn encode_packs_segmented_chunk_framing() {
        let (tiles, extra, overlay) = synthetic_planes();
        let mut raw = Vec::new();
        for tile in &tiles {
            raw.extend_from_slice(&tile.to_le_bytes());
        }
        raw.extend_from_slice(&extra);
        let cases = [
            (encode_map_pack(&tiles, &extra).unwrap(), raw, 6usize),
            (encode_overlay_pack(&overlay).unwrap(), overlay, 2usize),
        ];
        for (encoded, expected_raw, expected_chunks) in cases {
            let payload = decode_pack(&encoded).unwrap();
            let mut offset = 0usize;
            let mut chunks = 0usize;
            while offset < payload.len() {
                let comp_len = u16::from_le_bytes([payload[offset], payload[offset + 1]]) as usize;
                let dest_len =
                    u16::from_le_bytes([payload[offset + 2], payload[offset + 3]]) as usize;
                assert_eq!(dest_len, 8192);
                assert!(comp_len > 0);
                offset += 4 + comp_len;
                chunks += 1;
            }
            assert_eq!(offset, payload.len());
            assert_eq!(chunks, expected_chunks);
            assert_eq!(decode_segmented_lcw(&payload).unwrap(), expected_raw);
        }
    }

    #[test]
    fn encode_packs_reject_wrong_lengths() {
        let (tiles, extra, overlay) = synthetic_planes();
        assert!(matches!(
            encode_map_pack(&tiles[..16383], &extra).unwrap_err(),
            MapError::UnsupportedPackLayout { len: 32766 }
        ));
        assert!(matches!(
            encode_map_pack(&tiles, &extra[..100]).unwrap_err(),
            MapError::UnsupportedPackLayout { len: 100 }
        ));
        assert!(matches!(
            encode_map_pack(&[], &extra).unwrap_err(),
            MapError::UnsupportedPackLayout { len: 0 }
        ));
        assert!(matches!(
            encode_overlay_pack(&overlay[..16383]).unwrap_err(),
            MapError::UnsupportedPackLayout { len: 16383 }
        ));
        assert!(matches!(
            encode_overlay_pack(&[]).unwrap_err(),
            MapError::UnsupportedPackLayout { len: 0 }
        ));
        let mut long = overlay.clone();
        long.push(0);
        assert!(matches!(
            encode_overlay_pack(&long).unwrap_err(),
            MapError::UnsupportedPackLayout { len: 16385 }
        ));
    }
}
