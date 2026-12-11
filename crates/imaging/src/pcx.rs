use super::{checked_rgba_len, Image, ImageError};

/// Decode a PCX image.
///
/// Supported: RLE-compressed 1-bit (1 plane), 8-bit paletted (1 plane, with
/// optional 0x0C + 768-byte VGA palette trailer), 1-bit x 4 planes, and
/// 24-bit BGR (3 planes of 8 bits). Any other plane/bit-depth combination
/// returns `ImageError::Unsupported` naming the variant.
pub fn decode(bytes: &[u8]) -> Result<(Image, Option<[u8; 768]>), ImageError> {
    if bytes.len() < 2 {
        return Err(ImageError::BadMagic);
    }
    if bytes[0] != 0x0A {
        return Err(ImageError::BadMagic);
    }
    if bytes.len() < 128 {
        return Err(ImageError::Truncated);
    }

    let encoding = bytes[2];
    if encoding != 1 {
        return Err(ImageError::Unsupported(format!(
            "PCX encoding {} (only RLE=1 supported)",
            encoding
        )));
    }
    let bpp = bytes[3];
    let xmin = u16::from_le_bytes([bytes[4], bytes[5]]);
    let ymin = u16::from_le_bytes([bytes[6], bytes[7]]);
    let xmax = u16::from_le_bytes([bytes[8], bytes[9]]);
    let ymax = u16::from_le_bytes([bytes[10], bytes[11]]);
    let nplanes = bytes[65];
    let bytes_per_line = u16::from_le_bytes([bytes[66], bytes[67]]) as usize;

    let width = (xmax as u32).saturating_sub(xmin as u32) + 1;
    let height = (ymax as u32).saturating_sub(ymin as u32) + 1;

    match (bpp, nplanes) {
        (1, 1) | (1, 4) | (8, 1) | (8, 3) => {}
        _ => {
            return Err(ImageError::Unsupported(format!(
                "PCX {}-bit x {} planes",
                bpp, nplanes
            )))
        }
    }

    // Optional 8-bit VGA palette trailer: 0x0C marker + 768 bytes.
    let mut pal_data: Option<[u8; 768]> = None;
    if bytes.len() >= 769 && bytes[bytes.len() - 769] == 0x0C {
        let mut pal = [0u8; 768];
        pal.copy_from_slice(&bytes[bytes.len() - 768..]);
        pal_data = Some(pal);
    }

    let rgba_len = checked_rgba_len(width, height)?;
    let mut pos = 128usize;
    let w = width as usize;
    let h = height as usize;
    let mut rgba = vec![0u8; rgba_len];
    let mut planes: Vec<Vec<u8>> = vec![vec![0u8; bytes_per_line]; nplanes as usize];

    let pal_at = |pal: &Option<[u8; 768]>, idx: usize, default: (u8, u8, u8)| {
        match pal {
            Some(p) => (p[idx * 3], p[idx * 3 + 1], p[idx * 3 + 2]),
            None => default,
        }
    };

    for y in 0..h {
        // Decode one scanline per plane (RLE expands within bytes_per_line).
        for plane in planes.iter_mut() {
            let mut written = 0usize;
            while written < bytes_per_line {
                if pos >= bytes.len() {
                    return Err(ImageError::Truncated);
                }
                let b = bytes[pos];
                pos += 1;
                if b >= 0xC0 {
                    let count = (b & 0x3F) as usize;
                    if pos >= bytes.len() {
                        return Err(ImageError::Truncated);
                    }
                    let v = bytes[pos];
                    pos += 1;
                    for _ in 0..count {
                        if written < bytes_per_line {
                            plane[written] = v;
                            written += 1;
                        }
                    }
                } else {
                    plane[written] = b;
                    written += 1;
                }
            }
        }

        for x in 0..w {
            let (r, g, b) = match (bpp, nplanes) {
                (8, 1) => pal_at(&pal_data, planes[0].get(x).copied().unwrap_or(0) as usize, (0, 0, 0)),
                (8, 3) => (planes[0].get(x).copied().unwrap_or(0), planes[1].get(x).copied().unwrap_or(0), planes[2].get(x).copied().unwrap_or(0)),
                (1, 1) => {
                    let byte = planes[0].get(x / 8).copied().unwrap_or(0);
                    let bit = (byte >> (7 - (x % 8))) & 1;
                    pal_at(&pal_data, bit as usize, if bit == 1 { (255, 255, 255) } else { (0, 0, 0) })
                }
                (1, 4) => {
                    let mut idx = 0usize;
                    for (p, plane) in planes.iter().enumerate() {
                        let byte = plane.get(x / 8).copied().unwrap_or(0);
                        let bit = (byte >> (7 - (x % 8))) & 1;
                        idx |= (bit as usize) << p;
                    }
                    pal_at(&pal_data, idx, (idx as u8, idx as u8, idx as u8))
                }
                _ => unreachable!(),
            };
            let off = (y * w + x) * 4;
            rgba[off] = r;
            rgba[off + 1] = g;
            rgba[off + 2] = b;
            rgba[off + 3] = 255;
        }
    }

    Ok((Image { width, height, rgba }, pal_data))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_bytes_per_line_does_not_panic() {
        let mut pcx = vec![0u8; 128];
        pcx[0] = 0x0A;
        pcx[2] = 1;
        pcx[3] = 8;
        pcx[8] = 99;
        pcx[10] = 0;
        pcx[65] = 1;
        pcx[66] = 1;
        pcx.extend_from_slice(&[0xC1, 5]);
        let (img, _) = decode(&pcx).expect("decode pcx with short bytes_per_line");
        assert_eq!(img.width, 100);
        assert_eq!(img.height, 1);
    }
}