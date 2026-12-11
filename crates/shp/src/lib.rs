//! Tiberian Dawn / Red Alert SHP shape decoder.
//!
//! Format (per the ModdingWiki TD SHP specification): a 14-byte header —
//! `u16 frames`, `u16 x`, `u16 y`, `u16 width`, `u16 height`,
//! `u16 delta_size`, `u16 flags` — then a `frames + 2` entry table of
//! 8-byte rows: `u24 data_offset`, `u8 data_format`, `u24 reference`,
//! `u8 reference_format`.
//!
//! Frame data formats:
//! * `0x80` LCW: the frame is LCW-compressed indices,
//! * `0x40` XOR base: an LCW-compressed XOR delta applied to the LCW frame
//!   at `data_offset` given by the row's reference field,
//! * `0x20` XOR chain: an XOR delta applied to the immediately previous
//!   frame.
//!
//! The optional embedded palette (flag bit) is skipped, as the games do.
//! Frames are paletted index maps; index 0 is transparent in `render`.
#[derive(Debug)]
pub enum ShpError {
    BadMagic,
    Truncated,
    Unsupported(String),
}

impl std::fmt::Display for ShpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ShpError::BadMagic => write!(f, "bad magic number"),
            ShpError::Truncated => write!(f, "truncated SHP data"),
            ShpError::Unsupported(s) => write!(f, "unsupported SHP variant: {s}"),
        }
    }
}

impl std::error::Error for ShpError {}

/// Total decoded-pixel budget across all frames (256M pixels). Per-frame
/// pixels are capped separately at 16M; this bounds whole-animation memory.
pub const MAX_TOTAL_PIXELS: u64 = 268_435_456;

fn check_total_budget(frames: usize, pixels: usize) -> Result<(), ShpError> {
    let total = (frames as u64).checked_mul(pixels as u64).ok_or_else(|| {
        ShpError::Unsupported("total decoded pixels overflow".into())
    })?;
    if total > MAX_TOTAL_PIXELS {
        return Err(ShpError::Unsupported(format!(
            "total decoded {total} pixels exceeds {MAX_TOTAL_PIXELS}"
        )));
    }
    Ok(())
}

pub struct Shape {
    pub width: u16,
    pub height: u16,
    pub frames: Vec<ShapeFrame>,
}

pub struct ShapeFrame {
    /// Optional 256-byte remap table (kept for API compatibility; TD/RA files
    /// do not carry one).
    pub remap: Option<[u8; 256]>,
    /// `width * height` palette indices.
    pub indices: Vec<u8>,
}

#[derive(Clone, Copy, Debug)]
struct Entry {
    offset: usize,
    format: u8,
    reference: usize,
}

fn read_u16_le(data: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([data[off], data[off + 1]])
}

fn read_u32_le(data: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]])
}

/// Decode a TD/RA SHP.
pub fn decode(bytes: &[u8]) -> Result<Shape, ShpError> {
    if bytes.len() < 14 {
        return Err(ShpError::Truncated);
    }
    let frames = read_u16_le(bytes, 0) as usize;
    let width = read_u16_le(bytes, 6);
    let height = read_u16_le(bytes, 8);
    let delta_size = read_u16_le(bytes, 10) as usize;
    let flags = read_u16_le(bytes, 12);
    if frames == 0 || width == 0 || height == 0 {
        return Err(ShpError::BadMagic);
    }
    let table_start = 14usize;
    let table_len = frames
        .checked_add(2)
        .and_then(|n| n.checked_mul(8))
        .ok_or(ShpError::Truncated)?;
    if table_start + table_len > bytes.len() {
        return Err(ShpError::Truncated);
    }
    let mut entries = Vec::with_capacity(frames + 2);
    for i in 0..frames + 2 {
        let o = table_start + i * 8;
        let raw = read_u32_le(bytes, o);
        let raw_ref = read_u32_le(bytes, o + 4);
        entries.push(Entry {
            offset: (raw & 0x00FF_FFFF) as usize,
            format: (raw >> 24) as u8,
            reference: (raw_ref & 0x00FF_FFFF) as usize,
        });
    }
    // Optional embedded palette sits after the table; frame offsets include it.
    let _table_end = table_start + table_len;
    let _has_palette = flags & 0x0001 != 0;

    let pixels = (width as usize)
        .checked_mul(height as usize)
        .ok_or(ShpError::Truncated)?;
    if pixels > 16_000_000 {
        return Err(ShpError::Unsupported(format!(
            "frame {}x{} exceeds 16M pixels",
            width, height
        )));
    }
    check_total_budget(frames, pixels)?;
    let mut out_frames: Vec<Option<Vec<u8>>> = vec![None; frames];
    let mut lcw_offsets: Vec<(usize, usize)> = Vec::new(); // (data offset, frame index)

    for i in 0..frames {
        let entry = entries[i];
        if entry.offset >= bytes.len() {
            return Err(ShpError::Truncated);
        }
        let frame = match entry.format {
            0x80 => {
                let _ = delta_size;
                let data = lcw_decompress(&bytes[entry.offset..], pixels, pixels)?;
                lcw_offsets.push((entry.offset, i));
                data
            }
            0x40 => {
                // XOR base: reference is the data offset of an LCW frame.
                let end = entries
                    .get(i + 1)
                    .map(|e| e.offset)
                    .unwrap_or(bytes.len())
                    .min(bytes.len());
                if end <= entry.offset {
                    return Err(ShpError::Truncated);
                }
                // SHP XOR frames are raw XOR-delta commands (not LCW-wrapped).
                let data = &bytes[entry.offset..end];
                let mut base: Option<Vec<u8>> = None;
                for (off, idx) in &lcw_offsets {
                    if *off == entry.reference {
                        base = out_frames[*idx].clone();
                        break;
                    }
                }
                let Some(mut buf) = base else {
                    return Err(ShpError::Unsupported(format!(
                        "xor base references unknown LCW offset {:#x}",
                        entry.reference
                    )));
                };
                xor_delta(&data, &mut buf)?;
                buf
            }
            0x20 => {
                let end = entries
                    .get(i + 1)
                    .map(|e| e.offset)
                    .unwrap_or(bytes.len())
                    .min(bytes.len());
                if end <= entry.offset {
                    return Err(ShpError::Truncated);
                }
                // SHP XOR frames are raw XOR-delta commands (not LCW-wrapped).
                let data = &bytes[entry.offset..end];
                let Some(mut buf) = i
                    .checked_sub(1)
                    .and_then(|p| out_frames[p].clone())
                else {
                    return Err(ShpError::Unsupported(
                        "xor chain without a previous frame".into(),
                    ));
                };
                xor_delta(&data, &mut buf)?;
                buf
            }
            other => {
                return Err(ShpError::Unsupported(format!(
                    "frame format {other:#04x}"
                )))
            }
        };
        if frame.len() < pixels {
            return Err(ShpError::Truncated);
        }
        let mut indices = frame;
        indices.truncate(pixels);
        out_frames[i] = Some(indices);
    }

    let frames = out_frames
        .into_iter()
        .map(|f| ShapeFrame {
            remap: None,
            indices: f.unwrap_or_default(),
        })
        .collect();
    Ok(Shape {
        width,
        height,
        frames,
    })
}

/// Decompress `data` with LCW, then pad/truncate to `pixels` bytes (plus
/// slack for the delta buffer when `wanted > pixels`).
fn lcw_decompress(data: &[u8], wanted: usize, at_least: usize) -> Result<Vec<u8>, ShpError> {
    let mut dest = vec![0u8; wanted + 1024];
    let written = cnc_lcw_decode::uncompress(data, &mut dest).map_err(|_| ShpError::Truncated)?;
    if written < at_least {
        return Err(ShpError::Truncated);
    }
    dest.truncate(written);
    Ok(dest)
}

/// Westwood XOR delta (Format 40), applied in place to `dest`.
fn xor_delta(src: &[u8], dest: &mut [u8]) -> Result<(), ShpError> {
    let mut sp = 0usize;
    let mut dp = 0usize;
    loop {
        if sp >= src.len() {
            break;
        }
        let op = src[sp];
        sp += 1;
        if op & 0x80 != 0 {
            if op != 0x80 {
                dp = dp.saturating_add((op & 0x7F) as usize);
            } else {
                if sp + 2 > src.len() {
                    return Err(ShpError::Truncated);
                }
                let raw = u16::from_le_bytes([src[sp], src[sp + 1]]);
                sp += 2;
                if raw == 0 {
                    break;
                }
                let kind = raw >> 14;
                let count = (raw & 0x3FFF) as usize;
                match kind {
                    0 | 1 => dp = dp.saturating_add(count),
                    2 => {
                        for _ in 0..count {
                            if dp >= dest.len() || sp >= src.len() {
                                                return Err(ShpError::Truncated);
                            }
                            dest[dp] ^= src[sp];
                            dp += 1;
                            sp += 1;
                        }
                    }
                    3 => {
                        if sp >= src.len() {
                            return Err(ShpError::Truncated);
                        }
                        let value = src[sp];
                        sp += 1;
                        for _ in 0..count {
                            if dp >= dest.len() {
                                                return Err(ShpError::Truncated);
                            }
                            dest[dp] ^= value;
                            dp += 1;
                        }
                    }
                    _ => unreachable!(),
                }
            }
        } else if op == 0 {
            if sp + 2 > src.len() {
                return Err(ShpError::Truncated);
            }
            let count = src[sp] as usize;
            let value = src[sp + 1];
            sp += 2;
            for _ in 0..count {
                if dp >= dest.len() {
                    return Err(ShpError::Truncated);
                }
                dest[dp] ^= value;
                dp += 1;
            }
        } else {
            let count = op as usize;
            for _ in 0..count {
                if dp >= dest.len() || sp >= src.len() {
                    return Err(ShpError::Truncated);
                }
                dest[dp] ^= src[sp];
                dp += 1;
                sp += 1;
            }
        }
        if dp > dest.len() {
            return Err(ShpError::Truncated);
        }
    }
    Ok(())
}

impl Shape {
    pub fn frame_count(&self) -> usize {
        self.frames.len()
    }

    /// Render one frame to RGBA with `palette`; index 0 is transparent.
    pub fn render(&self, frame: usize, palette: &[u8; 768]) -> cnc_imaging::Image {
        let indices = self
            .frames
            .get(frame)
            .map(|f| f.indices.as_slice())
            .unwrap_or(&[]);
        let remap = self.frames.get(frame).and_then(|f| f.remap.as_ref());
        let mut rgba = vec![0u8; indices.len() * 4];
        for (i, &raw) in indices.iter().enumerate() {
            let idx = remap.map(|r| r[raw as usize]).unwrap_or(raw);
            if idx == 0 {
                continue;
            }
            let p = idx as usize * 3;
            let o = i * 4;
            rgba[o] = palette[p];
            rgba[o + 1] = palette[p + 1];
            rgba[o + 2] = palette[p + 2];
            rgba[o + 3] = 255;
        }
        cnc_imaging::Image::from_rgba(self.width as u32, self.height as u32, rgba)
            .expect("rgba length matches dimensions")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Minimal LCW stream: one short-copy command then EOF.
    fn lcw_literal(data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut start = 0;
        while start < data.len() {
            let n = (data.len() - start).min(0x3F);
            out.push(0x80 | (n as u8));
            out.extend_from_slice(&data[start..start + n]);
            start += n;
        }
        out.push(0x80);
        out
    }

    /// Build a spec-shaped SHP with LCW frames and a palette flag off.
    fn build_shp(width: u16, height: u16, frames: &[Vec<u8>]) -> Vec<u8> {
        let n = frames.len();
        let table_len = (n + 2) * 8;
        let data_start = 14 + table_len;
        let mut offsets = Vec::new();
        let mut blobs = Vec::new();
        let mut pos = data_start;
        for f in frames {
            let blob = lcw_literal(f);
            offsets.push(pos);
            pos += blob.len();
            blobs.push(blob);
        }
        let mut shp = Vec::new();
        shp.extend_from_slice(&(n as u16).to_le_bytes());
        shp.extend_from_slice(&0u16.to_le_bytes()); // x
        shp.extend_from_slice(&0u16.to_le_bytes()); // y
        shp.extend_from_slice(&width.to_le_bytes());
        shp.extend_from_slice(&height.to_le_bytes());
        shp.extend_from_slice(&(width * height).to_le_bytes()); // delta size
        shp.extend_from_slice(&0u16.to_le_bytes()); // flags
        for (i, off) in offsets.iter().enumerate() {
            let row = (*off as u32) | (0x80u32 << 24);
            shp.extend_from_slice(&row.to_le_bytes());
            let end = offsets.get(i + 1).copied().unwrap_or(pos);
            shp.extend_from_slice(&(end as u32).to_le_bytes());
        }
        // Two final table rows: end offset and zero.
        shp.extend_from_slice(&(pos as u32).to_le_bytes());
        shp.extend_from_slice(&0u32.to_le_bytes());
        shp.extend_from_slice(&0u32.to_le_bytes());
        shp.extend_from_slice(&0u32.to_le_bytes());
        for b in blobs {
            shp.extend_from_slice(&b);
        }
        shp
    }

    #[test]
    fn decodes_lcw_frames() {
        let f0: Vec<u8> = (0..16).map(|i| i as u8).collect();
        let f1: Vec<u8> = (0..16).map(|i| (i * 2) as u8).collect();
        let shp = build_shp(4, 4, &[f0.clone(), f1.clone()]);
        let shape = decode(&shp).unwrap();
        assert_eq!(shape.frame_count(), 2);
        assert_eq!(shape.width, 4);
        assert_eq!(shape.height, 4);
        assert_eq!(shape.frames[0].indices, f0);
        assert_eq!(shape.frames[1].indices, f1);
    }

    #[test]
    fn renders_index_zero_transparent() {
        let mut f = vec![0u8; 4];
        f[1] = 2;
        let shp = build_shp(2, 2, &[f]);
        let shape = decode(&shp).unwrap();
        let mut pal = [0u8; 768];
        pal[2 * 3] = 0x11;
        pal[2 * 3 + 1] = 0x22;
        pal[2 * 3 + 2] = 0x33;
        let img = shape.render(0, &pal);
        assert_eq!(&img.rgba[0..4], &[0, 0, 0, 0]);
        assert_eq!(&img.rgba[4..8], &[0x11, 0x22, 0x33, 255]);
    }

    #[test]
    fn xor_chain_frame_applies_to_previous() {
        let f0 = vec![1u8; 16];
        let f1 = vec![2u8; 16];
        // XOR delta turning all 1s into all 2s: set 16 bytes to 3.
        // Big command: count 16, kind 3 (repeat value), value 3, then end.
        let mut delta = vec![0x80, 0x10, 0xC0, 3, 0x80, 0, 0];
        // Build the SHP by hand with one LCW frame and one XOR-chain frame.
        let n = 2usize;
        let table_len = (n + 2) * 8;
        let data_start = 14 + table_len;
        let blob0 = lcw_literal(&f0);
        let delta_blob = delta;
        let off0 = data_start;
        let off1 = off0 + blob0.len();
        let end = off1 + delta_blob.len();
        let mut shp = Vec::new();
        shp.extend_from_slice(&(n as u16).to_le_bytes());
        shp.extend_from_slice(&0u16.to_le_bytes()); // x
        shp.extend_from_slice(&0u16.to_le_bytes()); // y
        shp.extend_from_slice(&4u16.to_le_bytes()); // width
        shp.extend_from_slice(&4u16.to_le_bytes()); // height
        shp.extend_from_slice(&16u16.to_le_bytes()); // delta size
        shp.extend_from_slice(&0u16.to_le_bytes()); // flags
        shp.extend_from_slice(&((off0 as u32) | (0x80u32 << 24)).to_le_bytes());
        shp.extend_from_slice(&0u32.to_le_bytes());
        shp.extend_from_slice(&((off1 as u32) | (0x20u32 << 24)).to_le_bytes());
        shp.extend_from_slice(&0u32.to_le_bytes());
        shp.extend_from_slice(&(end as u32).to_le_bytes());
        shp.extend_from_slice(&0u32.to_le_bytes());
        shp.extend_from_slice(&0u32.to_le_bytes());
        shp.extend_from_slice(&0u32.to_le_bytes());
        shp.extend_from_slice(&blob0);
        shp.extend_from_slice(&delta_blob);
        let shape = decode(&shp).unwrap();
        assert_eq!(shape.frames[1].indices, f1);
    }

    #[test]
    fn truncated_rejected() {
        assert!(matches!(decode(&[0u8; 4]), Err(ShpError::Truncated)));
        let shp = build_shp(4, 4, &[vec![0u8; 16]]);
        // Header and entry-table truncation are detected; frame payloads end
        // on LCW end markers, so a short tail is not separately rejectable.
        assert!(matches!(decode(&shp[..13]), Err(ShpError::Truncated)));
        assert!(matches!(decode(&shp[..20]), Err(ShpError::Truncated)));
    }

    /// Remastered LORES1/HIRES1 SHPs carry the usual `frames + 2` table but
    /// trailing sentinels may be zero (offset 0, format 0), unlike files the
    /// game writes for TD/RA. Decoding must ignore sentinels and accept it.
    fn remastered_style_shp() -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(&1u16.to_le_bytes()); // frames
        b.extend_from_slice(&0u16.to_le_bytes()); // x
        b.extend_from_slice(&0u16.to_le_bytes()); // y
        b.extend_from_slice(&2u16.to_le_bytes()); // width
        b.extend_from_slice(&2u16.to_le_bytes()); // height
        b.extend_from_slice(&0u16.to_le_bytes()); // delta size
        b.extend_from_slice(&0u16.to_le_bytes()); // flags
        let data_off = 14 + 3 * 8; // table_end
        b.extend_from_slice(&((0x80u32 << 24) | data_off as u32).to_le_bytes());
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&3u32.to_le_bytes()); // sentinel: format 0, offset 3
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&[0x84, 1, 2, 3, 4, 0x80]); // LCW: 4 literals + end
        b
    }

    #[test]
    fn remastered_lores_hires_sentinel_table_decodes() {
        let shape = decode(&remastered_style_shp()).unwrap();
        assert_eq!((shape.width, shape.height), (2, 2));
        assert_eq!(shape.frame_count(), 1);
        assert_eq!(shape.frames[0].indices, vec![1, 2, 3, 4]);
    }

    #[test]
    fn total_budget_helper_bounds() {
        assert!(check_total_budget(16, 16_000_000).is_ok());
        assert!(matches!(
            check_total_budget(17, 16_000_000),
            Err(ShpError::Unsupported(_))
        ));
        assert!(check_total_budget(2, 16).is_ok());
    }

    #[test]
    fn many_large_frames_rejected_without_decoding() {
        // 17 frames x 16M pixels = 272M > 256M budget. Header+table only;
        // rejection must happen before any frame payload is decoded.
        let frames = 17u16;
        let mut shp = vec![0u8; 14 + (frames as usize + 2) * 8];
        shp[0..2].copy_from_slice(&frames.to_le_bytes());
        shp[6..8].copy_from_slice(&4000u16.to_le_bytes());
        shp[8..10].copy_from_slice(&4000u16.to_le_bytes());
        assert!(matches!(decode(&shp), Err(ShpError::Unsupported(_))));
    }
}
