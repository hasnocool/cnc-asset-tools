//! Westwood FNT font decoder.
//!
//! Scope: FNT v3 only — the 4bpp proportional bitmap font used by
//! C&C / Red Alert (compression method 0, 5 blocks, info block directly
//! after the 14-byte header). Other variants (different compression
//! method / block count, missing or malformed info block, truncated
//! block tables or glyph data) are rejected with a named [`FntError`]
//! instead of being silently mis-decoded.

use cnc_imaging::Image;

/// One decoded glyph. `pixels` holds 4-bit values (0..=15), low nibble
/// first per source byte, row-major with `width` entries per row.
/// Empty glyphs (zero width/height or offset 0 in the file) have
/// `height == 0` and no pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Glyph {
    pub width: usize,
    pub height: usize,
    pub y_offset: usize,
    pub pixels: Vec<u8>,
}

/// A decoded FNT v3 font: font-wide metrics plus every glyph in file
/// order (`glyphs.len() == nr + 1` from the info block).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Font {
    pub height: u8,
    pub max_width: u8,
    pub glyphs: Vec<Glyph>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FntError {
    /// Input shorter than the 14-byte header plus block-offset words.
    TooShort,
    /// Not FNT v3: compression method / block count differ from 0 / 5.
    UnsupportedVersion {
        compression_method: u8,
        num_blocks: u8,
    },
    /// Info block missing at its declared offset or with bad magic.
    BadInfoBlock,
    /// A block table (offsets, widths, heights) extends past the input.
    BlockOutOfBounds,
    /// Glyph pixel data extends past the input or before the data block.
    GlyphOutOfBounds { index: usize },
    /// Glyph `pixels.len()` differs from `width * height` on encode.
    GlyphPixelCountMismatch {
        index: usize,
        expected: usize,
        actual: usize,
    },
    /// Font has 0 glyphs or more than 256 (info block `nr` is a u8).
    InvalidGlyphCount { count: usize },
    /// Glyph width, height, or y_offset exceeds 255 on encode.
    GlyphDimensionsOutOfRange { index: usize },
    /// A glyph data offset exceeds the u16 block-offset range on encode.
    OffsetOverflow { index: usize },
}

impl std::fmt::Display for FntError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            FntError::TooShort => write!(f, "FNT data too short"),
            FntError::UnsupportedVersion { compression_method, num_blocks } => write!(
                f,
                "unsupported FNT variant: compression method {compression_method}, {num_blocks} blocks (only v3: method 0, 5 blocks)"
            ),
            FntError::BadInfoBlock => write!(f, "FNT info block missing or malformed"),
            FntError::BlockOutOfBounds => write!(f, "FNT block table out of bounds"),
            FntError::GlyphOutOfBounds { index } => {
                write!(f, "FNT glyph {index} data out of bounds")
            }
            FntError::GlyphPixelCountMismatch {
                index,
                expected,
                actual,
            } => write!(
                f,
                "FNT glyph {index} pixel count {actual} does not match width*height {expected}"
            ),
            FntError::InvalidGlyphCount { count } => {
                write!(f, "FNT glyph count {count} out of range (1..=256)")
            }
            FntError::GlyphDimensionsOutOfRange { index } => write!(
                f,
                "FNT glyph {index} dimensions out of range (width/height/y_offset must be at most 255)"
            ),
            FntError::OffsetOverflow { index } => write!(
                f,
                "FNT glyph {index} data offset exceeds u16 range"
            ),
        }
    }
}

impl std::error::Error for FntError {}

/// Decode FNT v3 bytes into font metrics and per-glyph 4bpp pixels.
pub fn decode_fnt(bytes: &[u8]) -> Result<Font, FntError> {
    if bytes.len() < 20 {
        return Err(FntError::TooShort);
    }
    let word = |off: usize| u16::from_le_bytes([bytes[off], bytes[off + 1]]) as usize;
    // v3: CompMethod 0, NumBlks 5; InfoBlock placed right after the 14-byte header.
    if bytes[2] != 0x00 || bytes[3] != 0x05 {
        return Err(FntError::UnsupportedVersion {
            compression_method: bytes[2],
            num_blocks: bytes[3],
        });
    }
    let info = word(4);
    if info + 6 > bytes.len()
        || bytes[info] != 0x12
        || bytes[info + 1] != 0x10
        || bytes[info + 2] != 0x00
    {
        return Err(FntError::BadInfoBlock);
    }
    let nr = bytes[info + 3] as usize;
    let height = bytes[info + 4];
    let max_width = bytes[info + 5];
    let count = nr + 1;
    let offset_blk = word(6);
    let width_blk = word(8);
    let data_blk = word(10);
    let height_blk = word(12);
    if offset_blk + count * 2 > bytes.len()
        || width_blk + count > bytes.len()
        || height_blk + count * 2 > bytes.len()
    {
        return Err(FntError::BlockOutOfBounds);
    }
    let mut glyphs = Vec::with_capacity(count);
    for i in 0..count {
        let off =
            u16::from_le_bytes([bytes[offset_blk + i * 2], bytes[offset_blk + i * 2 + 1]]) as usize;
        let width = bytes[width_blk + i] as usize;
        let hword = u16::from_le_bytes([bytes[height_blk + i * 2], bytes[height_blk + i * 2 + 1]]);
        let gh = (hword >> 8) as usize;
        let gy = (hword & 0xFF) as usize;
        if width == 0 || gh == 0 || off == 0 {
            glyphs.push(Glyph {
                width,
                height: 0,
                y_offset: gy,
                pixels: Vec::new(),
            });
            continue;
        }
        let stride = width.div_ceil(2);
        let need = stride
            .checked_mul(gh)
            .ok_or(FntError::GlyphOutOfBounds { index: i })?;
        let end = off
            .checked_add(need)
            .ok_or(FntError::GlyphOutOfBounds { index: i })?;
        if off < data_blk || end > bytes.len() {
            return Err(FntError::GlyphOutOfBounds { index: i });
        }
        let mut pixels = Vec::with_capacity(width * gh);
        for row in 0..gh {
            let base = off + row * stride;
            for col in 0..width {
                let b = bytes[base + col / 2];
                pixels.push(if col % 2 == 0 { b & 0x0F } else { b >> 4 });
            }
        }
        glyphs.push(Glyph {
            width,
            height: gh,
            y_offset: gy,
            pixels,
        });
    }
    Ok(Font {
        height,
        max_width,
        glyphs,
    })
}

/// Encode a font as FNT v3 bytes, inverse of [`decode_fnt`].
///
/// Layout: 14-byte header (method 0, 5 blocks), info block at 14,
/// then offset/width/height blocks, then packed glyph bitmaps
/// (low nibble first, row-major). Empty glyphs (`width == 0` or
/// `height == 0`) get offset 0 and no data, matching the decoder,
/// which reports them with `height == 0`. Pixel values are masked
/// to their low nibble. Fails with a named [`FntError`] when a
/// glyph's pixel count differs from `width * height`, when the
/// glyph count is outside `1..=256`, when a dimension exceeds 255,
/// or when a data offset exceeds the u16 range.
pub fn encode_fnt(font: &Font) -> Result<Vec<u8>, FntError> {
    let count = font.glyphs.len();
    if count == 0 || count > 256 {
        return Err(FntError::InvalidGlyphCount { count });
    }
    for (i, g) in font.glyphs.iter().enumerate() {
        if g.width > 255 || g.height > 255 || g.y_offset > 255 {
            return Err(FntError::GlyphDimensionsOutOfRange { index: i });
        }
        let expected = g
            .width
            .checked_mul(g.height)
            .ok_or(FntError::GlyphDimensionsOutOfRange { index: i })?;
        if g.pixels.len() != expected {
            return Err(FntError::GlyphPixelCountMismatch {
                index: i,
                expected,
                actual: g.pixels.len(),
            });
        }
    }
    let info_off = 14usize;
    let offset_blk = info_off + 6;
    let width_blk = offset_blk + count * 2;
    let height_blk = width_blk + count;
    let data_blk = height_blk + count * 2;
    let mut offsets = vec![0u16; count];
    let mut data: Vec<u8> = Vec::new();
    for (i, g) in font.glyphs.iter().enumerate() {
        if g.width == 0 || g.height == 0 {
            continue;
        }
        let off = data_blk + data.len();
        if off > u16::MAX as usize {
            return Err(FntError::OffsetOverflow { index: i });
        }
        offsets[i] = off as u16;
        let stride = g.width.div_ceil(2);
        for row in 0..g.height {
            for pair in 0..stride {
                let col = pair * 2;
                let lo = g.pixels[row * g.width + col] & 0x0F;
                let hi = if col + 1 < g.width {
                    g.pixels[row * g.width + col + 1] & 0x0F
                } else {
                    0
                };
                data.push(lo | (hi << 4));
            }
        }
    }
    let mut out = vec![0u8; data_blk];
    out[2] = 0x00;
    out[3] = 0x05;
    let put = |out: &mut Vec<u8>, off: usize, v: u16| {
        out[off..off + 2].copy_from_slice(&v.to_le_bytes());
    };
    put(&mut out, 4, info_off as u16);
    put(&mut out, 6, offset_blk as u16);
    put(&mut out, 8, width_blk as u16);
    put(&mut out, 10, data_blk as u16);
    put(&mut out, 12, height_blk as u16);
    out[info_off] = 0x12;
    out[info_off + 1] = 0x10;
    out[info_off + 2] = 0x00;
    out[info_off + 3] = (count - 1) as u8;
    out[info_off + 4] = font.height;
    out[info_off + 5] = font.max_width;
    for (i, g) in font.glyphs.iter().enumerate() {
        put(&mut out, offset_blk + i * 2, offsets[i]);
        out[width_blk + i] = g.width as u8;
        let hword = if g.width == 0 || g.height == 0 {
            g.y_offset as u16
        } else {
            ((g.height as u16) << 8) | g.y_offset as u16
        };
        put(&mut out, height_blk + i * 2, hword);
    }
    out.extend_from_slice(&data);
    Ok(out)
}

/// Render every glyph into a 16-column atlas image (dark background,
/// light glyph pixels), scaled 2x (4x for very short fonts).
///
/// Bounds-checked: glyphs built by hand may have short `pixels`,
/// oversized dimensions, or huge `y_offset`. Missing pixels read as
/// 0, out-of-cell pixels are skipped, and checked arithmetic guards
/// every index. If the atlas would exceed `MAX_RGBA_BYTES` (or any
/// size computation overflows), a 1x1 image is returned instead of
/// attempting a huge allocation.
pub fn preview_image(font: &Font) -> Image {
    const COLS: usize = 16;
    const MAX_RGBA_BYTES: usize = 64 * 1024 * 1024;
    let cell_w = (font.max_width as usize).max(1);
    let cell_h = (font.height as usize).max(1);
    let scale = if cell_h <= 6 { 4 } else { 2 };
    let Some(rows) = font.glyphs.len().checked_add(COLS - 1).map(|n| n / COLS) else {
        return Image::new(1, 1);
    };
    let img_w = (COLS * cell_w + COLS + 1).checked_mul(scale);
    let img_h = rows
        .checked_mul(cell_h)
        .and_then(|v| v.checked_add(rows + 1))
        .and_then(|v| v.checked_mul(scale));
    let (Some(img_w), Some(img_h)) = (img_w, img_h) else {
        return Image::new(1, 1);
    };
    let Some(rgba_len) = img_w.checked_mul(img_h).and_then(|n| n.checked_mul(4)) else {
        return Image::new(1, 1);
    };
    if rgba_len > MAX_RGBA_BYTES {
        return Image::new(1, 1);
    }
    let mut rgba = vec![255u8; rgba_len];
    for i in 0..(img_w * img_h) {
        rgba[i * 4] = 28;
        rgba[i * 4 + 1] = 28;
        rgba[i * 4 + 2] = 36;
    }
    for (gi, g) in font.glyphs.iter().enumerate() {
        let gx = (gi % COLS) * (cell_w + 1) + 1;
        let gy = (gi / COLS) * (cell_h + 1) + 1;
        if g.height == 0 {
            continue;
        }
        for row in 0..g.height {
            let Some(target_y) = gy.checked_add(g.y_offset).and_then(|v| v.checked_add(row)) else {
                continue;
            };
            if target_y >= gy + cell_h {
                continue;
            }
            for col in 0..g.width {
                let idx = row.checked_mul(g.width).and_then(|v| v.checked_add(col));
                let v = idx.and_then(|i| g.pixels.get(i).copied()).unwrap_or(0);
                let c = if v == 0 {
                    (60, 60, 72)
                } else {
                    (220, 220, 180)
                };
                for sy in 0..scale {
                    for sx in 0..scale {
                        let Some(px) = gx
                            .checked_add(col)
                            .and_then(|v| v.checked_mul(scale))
                            .and_then(|v| v.checked_add(sx))
                        else {
                            continue;
                        };
                        let Some(py) = target_y.checked_mul(scale).and_then(|v| v.checked_add(sy))
                        else {
                            continue;
                        };
                        if px < img_w && py < img_h {
                            let o = (py * img_w + px) * 4;
                            rgba[o] = c.0;
                            rgba[o + 1] = c.1;
                            rgba[o + 2] = c.2;
                            rgba[o + 3] = 255;
                        }
                    }
                }
            }
        }
    }
    Image::from_rgba(img_w as u32, img_h as u32, rgba)
        .ok()
        .unwrap_or_else(|| Image::new(1, 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Minimal valid FNT v3: 2 glyphs (nr=1), height 4, max width 2.
    /// Glyph 0: 2x2 at y_offset 1, pixels [1,2,3,4]. Glyph 1: empty.
    fn fixture() -> Vec<u8> {
        let mut b = vec![0u8; 32];
        b[2] = 0x00;
        b[3] = 0x05;
        let put =
            |b: &mut Vec<u8>, off: usize, v: u16| b[off..off + 2].copy_from_slice(&v.to_le_bytes());
        put(&mut b, 4, 14); // info block
        put(&mut b, 6, 20); // offset block
        put(&mut b, 8, 24); // width block
        put(&mut b, 10, 30); // data block
        put(&mut b, 12, 26); // height block
        b[14] = 0x12;
        b[15] = 0x10;
        b[16] = 0x00;
        b[17] = 1; // nr -> 2 glyphs
        b[18] = 4; // height
        b[19] = 2; // max width
        put(&mut b, 20, 30); // glyph 0 offset
        put(&mut b, 22, 0); // glyph 1 offset (empty)
        b[24] = 2; // glyph 0 width
        b[25] = 0; // glyph 1 width
        put(&mut b, 26, (2 << 8) | 1); // glyph 0: h=2, y_offset=1
        put(&mut b, 28, 0); // glyph 1: h=0
        b[30] = 0x21; // row 0: nibbles 1,2
        b[31] = 0x43; // row 1: nibbles 3,4
        b
    }

    #[test]
    fn decodes_synthetic_fnt() {
        let font = decode_fnt(&fixture()).unwrap();
        assert_eq!(font.height, 4);
        assert_eq!(font.max_width, 2);
        assert_eq!(font.glyphs.len(), 2);
        let g0 = &font.glyphs[0];
        assert_eq!((g0.width, g0.height, g0.y_offset), (2, 2, 1));
        assert_eq!(g0.pixels, vec![1, 2, 3, 4]);
        let g1 = &font.glyphs[1];
        assert_eq!((g1.width, g1.height), (0, 0));
        assert!(g1.pixels.is_empty());
    }

    #[test]
    fn preview_image_dims() {
        let font = decode_fnt(&fixture()).unwrap();
        let img = preview_image(&font);
        // COLS=16, cell 2x4, scale 4 (cell_h<=6), 1 row.
        assert_eq!((img.width, img.height), (196, 24));
        assert_eq!(img.rgba.len(), 196 * 24 * 4);
    }

    #[test]
    fn truncated_is_err_not_panic() {
        assert_eq!(decode_fnt(&[]), Err(FntError::TooShort));
        assert_eq!(decode_fnt(&[0u8; 19]), Err(FntError::TooShort));
        let mut b = fixture();
        b.truncate(25);
        assert_eq!(decode_fnt(&b), Err(FntError::BlockOutOfBounds));
    }

    #[test]
    fn bad_magic_and_version_are_named_errs() {
        let mut b = fixture();
        b[2] = 1;
        assert_eq!(
            decode_fnt(&b),
            Err(FntError::UnsupportedVersion {
                compression_method: 1,
                num_blocks: 5
            })
        );
        let mut b = fixture();
        b[3] = 4;
        assert!(matches!(
            decode_fnt(&b),
            Err(FntError::UnsupportedVersion { .. })
        ));
        let mut b = fixture();
        b[14] = 0x99;
        assert_eq!(decode_fnt(&b), Err(FntError::BadInfoBlock));
        let mut b = fixture();
        b[20] = 200;
        assert_eq!(decode_fnt(&b), Err(FntError::GlyphOutOfBounds { index: 0 }));
    }
    #[test]
    fn encode_roundtrips_synthetic_font() {
        let font = Font {
            height: 4,
            max_width: 3,
            glyphs: vec![
                Glyph {
                    width: 3,
                    height: 2,
                    y_offset: 1,
                    pixels: vec![1, 2, 3, 4, 5, 15],
                },
                Glyph {
                    width: 0,
                    height: 0,
                    y_offset: 0,
                    pixels: Vec::new(),
                },
                Glyph {
                    width: 2,
                    height: 2,
                    y_offset: 0,
                    pixels: vec![9, 8, 7, 6],
                },
            ],
        };
        let bytes = encode_fnt(&font).unwrap();
        let decoded = decode_fnt(&bytes).unwrap();
        assert_eq!(decoded, font);
    }

    #[test]
    fn encode_rejects_pixel_count_mismatch_and_bad_count() {
        let bad = Font {
            height: 4,
            max_width: 2,
            glyphs: vec![Glyph {
                width: 2,
                height: 2,
                y_offset: 0,
                pixels: vec![1, 2, 3],
            }],
        };
        assert_eq!(
            encode_fnt(&bad),
            Err(FntError::GlyphPixelCountMismatch {
                index: 0,
                expected: 4,
                actual: 3,
            })
        );
        let empty = Font {
            height: 4,
            max_width: 2,
            glyphs: Vec::new(),
        };
        assert_eq!(
            encode_fnt(&empty),
            Err(FntError::InvalidGlyphCount { count: 0 })
        );
    }

    #[test]
    fn preview_image_short_pixels_no_panic() {
        let font = Font {
            height: 4,
            max_width: 4,
            glyphs: vec![
                Glyph {
                    width: 4,
                    height: 4,
                    y_offset: 0,
                    pixels: vec![1, 2],
                },
                Glyph {
                    width: 1000,
                    height: 2,
                    y_offset: usize::MAX,
                    pixels: Vec::new(),
                },
            ],
        };
        let img = preview_image(&font);
        assert_eq!(img.rgba.len(), img.width as usize * img.height as usize * 4);
        assert!(img.width > 1 && img.height > 1);
    }

    #[test]
    fn preview_image_oversized_atlas_falls_back_to_1x1() {
        let font = Font {
            height: 255,
            max_width: 255,
            glyphs: vec![
                Glyph {
                    width: 0,
                    height: 0,
                    y_offset: 0,
                    pixels: Vec::new(),
                };
                100_000
            ],
        };
        let img = preview_image(&font);
        assert_eq!((img.width, img.height), (1, 1));
    }
}
