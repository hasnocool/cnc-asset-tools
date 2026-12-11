//! C&C (TD) and Red Alert terrain tilesets: 24x24 indexed icons plus an
//! icon map. RA files add map dimensions and a land-type colour map; TD
//! files have neither, so their preview is an icon atlas.

use cnc_imaging::Image;

#[derive(Debug)]
pub enum TilesetError {
    BadMagic,
    Truncated,
    Unsupported(String),
}

impl std::fmt::Display for TilesetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TilesetError::BadMagic => write!(f, "not a TD/RA tileset"),
            TilesetError::Truncated => write!(f, "truncated tileset"),
            TilesetError::Unsupported(s) => write!(f, "unsupported tileset: {s}"),
        }
    }
}
impl std::error::Error for TilesetError {}

pub struct Tileset {
    pub width: usize,
    pub height: usize,
    pub count: usize,
    pub map_width: usize,
    pub map_height: usize,
    pub images: Vec<Vec<u8>>,
    pub map: Vec<u8>,
    pub color_map: Vec<u8>,
    pub red_alert: bool,
}

fn u16le(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn u32le(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

/// Header-only structural check for detection: validates the layout and
/// reads the icon map maximum without copying any icon pixels.
pub fn sniff(bytes: &[u8]) -> bool {
    if bytes.len() < 32 {
        return false;
    }
    let width = u16le(bytes, 0) as usize;
    let height = u16le(bytes, 2) as usize;
    let count = u16le(bytes, 4) as usize;
    if width == 0 || height == 0 || width > 256 || height > 256 || count == 0 {
        return false;
    }
    let ra_size = if bytes.len() >= 40 {
        u32le(bytes, 12) as usize
    } else {
        0
    };
    let td_size = u32le(bytes, 8) as usize;
    let red_alert = bytes.len() >= 40 && ra_size == bytes.len();
    let (icons, map, header_end) = if red_alert {
        (
            u32le(bytes, 16) as usize,
            u32le(bytes, 36) as usize,
            40usize,
        )
    } else if td_size == bytes.len() {
        (
            u32le(bytes, 12) as usize,
            u32le(bytes, 28) as usize,
            32usize,
        )
    } else {
        return false;
    };
    if icons < header_end || icons > bytes.len() || map > bytes.len() {
        return false;
    }
    let Some(map_end) = map.checked_add(count) else {
        return false;
    };
    if map_end > bytes.len() {
        return false;
    }
    let image_count = bytes[map..map_end]
        .iter()
        .copied()
        .filter(|&v| v != 0xFF)
        .max()
        .map(|v| v as usize + 1)
        .unwrap_or(0);
    if image_count == 0 {
        return false;
    }
    let Some(cell) = width.checked_mul(height) else {
        return false;
    };
    let Some(icon_bytes) = cell.checked_mul(image_count) else {
        return false;
    };
    icons
        .checked_add(icon_bytes)
        .is_some_and(|end| end <= bytes.len())
}

/// Structural validation shared by detection and decoding.
pub fn looks_like(bytes: &[u8]) -> bool {
    sniff(bytes)
}

pub fn decode(bytes: &[u8]) -> Result<Tileset, TilesetError> {
    if bytes.len() < 32 {
        return Err(TilesetError::Truncated);
    }
    let width = u16le(bytes, 0) as usize;
    let height = u16le(bytes, 2) as usize;
    let count = u16le(bytes, 4) as usize;
    if width == 0 || height == 0 || width > 256 || height > 256 || count == 0 {
        return Err(TilesetError::BadMagic);
    }
    let ra_size = if bytes.len() >= 40 {
        u32le(bytes, 12) as usize
    } else {
        0
    };
    let td_size = u32le(bytes, 8) as usize;
    let red_alert = bytes.len() >= 40 && ra_size == bytes.len();
    let (icons, map, trans, color_map, map_width, map_height, header_end) = if red_alert {
        (
            u32le(bytes, 16) as usize,
            u32le(bytes, 36) as usize,
            u32le(bytes, 28) as usize,
            u32le(bytes, 32) as usize,
            u16le(bytes, 8) as usize,
            u16le(bytes, 10) as usize,
            40usize,
        )
    } else if td_size == bytes.len() {
        (
            u32le(bytes, 12) as usize,
            u32le(bytes, 28) as usize,
            u32le(bytes, 24) as usize,
            0usize,
            0usize,
            0usize,
            32usize,
        )
    } else {
        return Err(TilesetError::BadMagic);
    };
    if icons < header_end || icons > bytes.len() || map > bytes.len() {
        return Err(TilesetError::Truncated);
    }
    let map_end = map.checked_add(count).ok_or(TilesetError::Truncated)?;
    if map_end > bytes.len() {
        return Err(TilesetError::Truncated);
    }
    let map_data = bytes[map..map_end].to_vec();
    let image_count = map_data
        .iter()
        .copied()
        .filter(|&v| v != 0xFF)
        .max()
        .map(|v| v as usize + 1)
        .unwrap_or(0);
    if image_count == 0 {
        return Err(TilesetError::Unsupported("no stored icon images".into()));
    }
    let cell = width.checked_mul(height).ok_or(TilesetError::Truncated)?;
    let icon_bytes = cell
        .checked_mul(image_count)
        .ok_or(TilesetError::Truncated)?;
    if icons
        .checked_add(icon_bytes)
        .map_or(true, |end| end > bytes.len())
    {
        return Err(TilesetError::Truncated);
    }
    let mut images = Vec::with_capacity(image_count);
    for i in 0..image_count {
        let off = icons + i * cell;
        images.push(bytes[off..off + cell].to_vec());
    }
    let _ = trans;
    let color_map = if red_alert {
        let len = map_width.saturating_mul(map_height);
        if color_map
            .checked_add(len)
            .map_or(true, |end| end > bytes.len())
        {
            Vec::new()
        } else {
            bytes[color_map..color_map + len].to_vec()
        }
    } else {
        Vec::new()
    };
    Ok(Tileset {
        width,
        height,
        count,
        map_width,
        map_height,
        images,
        map: map_data,
        color_map,
        red_alert,
    })
}

impl Tileset {
    /// Render the RA icon map when its dimensions match the icon count,
    /// otherwise an atlas of stored images.
    pub fn render(&self, palette: &[u8; 768]) -> Option<Image> {
        let layout = self.red_alert
            && self.map_width > 0
            && self.map_height > 0
            && self.map_width.saturating_mul(self.map_height) == self.count;
        let (cols, rows, use_map) = if layout {
            (self.map_width, self.map_height, true)
        } else {
            (16usize, self.images.len().div_ceil(16).max(1), false)
        };
        let out_w = cols.checked_mul(self.width)?;
        let out_h = rows.checked_mul(self.height)?;
        if out_w == 0 || out_h == 0 || out_w.saturating_mul(out_h) > 16_000_000 {
            return None;
        }
        let mut rgba = vec![0u8; out_w * out_h * 4];
        let cells: Vec<(usize, usize, usize)> = if use_map {
            (0..self.count)
                .map(|i| (i % self.map_width, i / self.map_width, self.map[i] as usize))
                .collect()
        } else {
            (0..self.images.len())
                .map(|i| (i % 16, i / 16, i))
                .collect()
        };
        for (cx, cy, image) in cells {
            if image == 0xFF || image >= self.images.len() {
                continue;
            }
            let img = &self.images[image];
            for y in 0..self.height {
                for x in 0..self.width {
                    let idx = img[y * self.width + x];
                    let o = ((cy * self.height + y) * out_w + cx * self.width + x) * 4;
                    rgba[o] = palette[idx as usize * 3];
                    rgba[o + 1] = palette[idx as usize * 3 + 1];
                    rgba[o + 2] = palette[idx as usize * 3 + 2];
                    rgba[o + 3] = 255;
                }
            }
        }
        Image::from_rgba(out_w as u32, out_h as u32, rgba).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ra_fixture() -> Vec<u8> {
        // 2x2 icons, two stored images, one 2x1 map.
        let (w, h) = (2usize, 2usize);
        let count = 2usize;
        let icons_off = 40usize;
        let cell = w * h;
        let map_off = icons_off + cell * 2;
        let cmap_off = map_off + count;
        let trans_off = cmap_off + count;
        let total = trans_off + count;
        let mut b = vec![0u8; total];
        b[0..2].copy_from_slice(&(w as u16).to_le_bytes());
        b[2..4].copy_from_slice(&(h as u16).to_le_bytes());
        b[4..6].copy_from_slice(&(count as u16).to_le_bytes());
        b[8..10].copy_from_slice(&2u16.to_le_bytes());
        b[10..12].copy_from_slice(&1u16.to_le_bytes());
        b[12..16].copy_from_slice(&(total as u32).to_le_bytes());
        b[16..20].copy_from_slice(&(icons_off as u32).to_le_bytes());
        b[28..32].copy_from_slice(&(trans_off as u32).to_le_bytes());
        b[32..36].copy_from_slice(&(cmap_off as u32).to_le_bytes());
        b[36..40].copy_from_slice(&(map_off as u32).to_le_bytes());
        for i in 0..cell * 2 {
            b[icons_off + i] = (i % 4) as u8;
        }
        b[map_off] = 0;
        b[map_off + 1] = 1;
        b
    }

    #[test]
    fn decodes_ra_tileset_and_renders_map() {
        let mut pal = [0u8; 768];
        pal[3] = 10; // index 1 red
        pal[4] = 20; // index 1*? careful: palette layout below
        let ts = decode(&ra_fixture()).unwrap();
        assert!(ts.red_alert);
        assert_eq!(ts.images.len(), 2);
        let img = ts.render(&pal).unwrap();
        assert_eq!((img.width, img.height), (4, 2));
    }

    #[test]
    fn rejects_random_bytes() {
        assert!(!looks_like(b"not a tileset at all"));
    }

    #[test]
    fn empty_and_truncated_inputs_are_err_not_panic() {
        assert!(matches!(decode(&[]), Err(TilesetError::Truncated)));
        assert!(!looks_like(&[]));
        let full = ra_fixture();
        for len in 0..full.len() {
            assert!(decode(&full[..len]).is_err(), "len {len} must be Err");
            assert!(!looks_like(&full[..len]), "len {len} must not sniff");
        }
    }

    #[test]
    fn bad_magic_and_bad_dimensions_are_err_not_panic() {
        // Zero width.
        let mut b = ra_fixture();
        b[0..2].copy_from_slice(&0u16.to_le_bytes());
        assert!(matches!(decode(&b), Err(TilesetError::BadMagic)));
        assert!(!looks_like(&b));
        // Zero count.
        let mut b = ra_fixture();
        b[4..6].copy_from_slice(&0u16.to_le_bytes());
        assert!(matches!(decode(&b), Err(TilesetError::BadMagic)));
        // Width over the 256 cap.
        let mut b = ra_fixture();
        b[0..2].copy_from_slice(&257u16.to_le_bytes());
        assert!(matches!(decode(&b), Err(TilesetError::BadMagic)));
        // Size fields match neither RA nor TD total length.
        let mut b = ra_fixture();
        b[12..16].copy_from_slice(&9999u32.to_le_bytes());
        b[8..12].copy_from_slice(&9999u32.to_le_bytes());
        assert!(matches!(decode(&b), Err(TilesetError::BadMagic)));
        assert!(!looks_like(&b));
        // Random bytes of plausible length.
        assert!(decode(&[0xABu8; 64]).is_err());
        assert!(!looks_like(&[0xABu8; 64]));
    }

    #[test]
    fn out_of_bounds_offsets_are_err_not_panic() {
        // Icons offset past end of file.
        let mut b = ra_fixture();
        b[16..20].copy_from_slice(&9999u32.to_le_bytes());
        assert!(matches!(decode(&b), Err(TilesetError::Truncated)));
        assert!(!looks_like(&b));
        // Map offset past end of file.
        let mut b = ra_fixture();
        b[36..40].copy_from_slice(&9999u32.to_le_bytes());
        assert!(matches!(decode(&b), Err(TilesetError::Truncated)));
        assert!(!looks_like(&b));
        // Map entries all empty (0xFF): no stored icon images.
        let mut b = ra_fixture();
        b[48] = 0xFF;
        b[49] = 0xFF;
        assert!(matches!(decode(&b), Err(TilesetError::Unsupported(_))));
        assert!(!looks_like(&b));
    }
}
