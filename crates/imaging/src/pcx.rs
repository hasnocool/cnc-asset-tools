use std::path::Path;

use super::{checked_rgba_len, Image, ImageError};

/// Encode an image as 8-bit paletted PCX (1 plane, RLE, VGA palette trailer),
/// mirroring [`decode`]'s layout: 128-byte header, RLE scanlines padded to an
/// even `bytes_per_line`, then `0x0C` + 768-byte palette trailer.
///
/// Alpha is dropped (PCX paletted has no alpha); colors are keyed by RGB.
/// Every pixel's RGB must occur in `palette` (first matching entry wins);
/// a missing color is `ImageError::Unsupported` naming the PCX 8-bit
/// paletted variant — never a silent nearest-color substitution.
/// Dimensions must be `1..=65535` wide and `1..=65536` high (header fields).
pub fn encode(image: &Image, palette: &[u8; 768]) -> Result<Vec<u8>, ImageError> {
    let (indices, _) = palettize(image, palette)?;
    Ok(encode_indices(image.width, image.height, &indices, palette))
}

/// Write [`encode`] output to `path`. Encoding happens fully in memory first,
/// so an unsupported image leaves no partial file behind.
pub fn save_pcx(path: &Path, image: &Image, palette: &[u8; 768]) -> std::io::Result<()> {
    let bytes = encode(image, palette).map_err(io_err)?;
    std::fs::write(path, bytes)
}

/// Derive a palette from the image's unique RGB colors in first-appearance
/// order, then write 8-bit paletted PCX via [`save_pcx`]. More than 256
/// unique colors is `ImageError::Unsupported` (surfaced as
/// `InvalidInput` io error) naming the PCX 8-bit paletted variant.
pub fn save_pcx_derived(path: &Path, image: &Image) -> std::io::Result<()> {
    let (palette, indices) = derive_palette(image).map_err(io_err)?;
    let bytes = encode_indices(image.width, image.height, &indices, &palette);
    std::fs::write(path, bytes)
}

fn io_err(e: ImageError) -> std::io::Error {
    match e {
        ImageError::Io(inner) => *inner,
        other => std::io::Error::new(std::io::ErrorKind::InvalidInput, other.to_string()),
    }
}

fn check_dims(image: &Image) -> Result<(), ImageError> {
    if image.width == 0 || image.height == 0 || image.width > 65535 || image.height > 65536 {
        return Err(ImageError::Unsupported(format!(
            "PCX 8-bit paletted save: dimensions {}x{} out of range (width 1..=65535, height 1..=65536)",
            image.width, image.height
        )));
    }
    let expected = checked_rgba_len(image.width, image.height)?;
    if image.rgba.len() != expected {
        return Err(ImageError::Unsupported(format!(
            "PCX 8-bit paletted save: RGBA length {} != expected {}",
            image.rgba.len(),
            expected
        )));
    }
    Ok(())
}

fn palettize(image: &Image, palette: &[u8; 768]) -> Result<(Vec<u8>, [u8; 768]), ImageError> {
    check_dims(image)?;
    let mut lookup = std::collections::HashMap::new();
    for i in 0..256usize {
        lookup
            .entry((palette[i * 3], palette[i * 3 + 1], palette[i * 3 + 2]))
            .or_insert(i as u8);
    }
    let mut indices = Vec::with_capacity(image.rgba.len() / 4);
    for px in image.rgba.chunks_exact(4) {
        let key = (px[0], px[1], px[2]);
        match lookup.get(&key) {
            Some(&idx) => indices.push(idx),
            None => {
                return Err(ImageError::Unsupported(format!(
                    "PCX 8-bit paletted save: color ({}, {}, {}) not present in palette",
                    key.0, key.1, key.2
                )))
            }
        }
    }
    Ok((indices, *palette))
}

fn derive_palette(image: &Image) -> Result<([u8; 768], Vec<u8>), ImageError> {
    check_dims(image)?;
    let mut palette = [0u8; 768];
    let mut lookup: std::collections::HashMap<(u8, u8, u8), u8> = std::collections::HashMap::new();
    let mut indices = Vec::with_capacity(image.rgba.len() / 4);
    for px in image.rgba.chunks_exact(4) {
        let key = (px[0], px[1], px[2]);
        let idx = match lookup.get(&key) {
            Some(&i) => i,
            None => {
                if lookup.len() >= 256 {
                    return Err(ImageError::Unsupported(format!(
                        "PCX 8-bit paletted save: image has more than 256 unique RGB colors ({}+ at ({}, {}, {}))",
                        lookup.len(),
                        key.0,
                        key.1,
                        key.2
                    )));
                }
                let i = lookup.len() as u8;
                palette[i as usize * 3] = key.0;
                palette[i as usize * 3 + 1] = key.1;
                palette[i as usize * 3 + 2] = key.2;
                lookup.insert(key, i);
                i
            }
        };
        indices.push(idx);
    }
    Ok((palette, indices))
}

fn encode_indices(width: u32, height: u32, indices: &[u8], palette: &[u8; 768]) -> Vec<u8> {
    let w = width as usize;
    let bytes_per_line = (w + 1) & !1;
    let mut out = vec![0u8; 128];
    out[0] = 0x0A;
    out[1] = 5;
    out[2] = 1;
    out[3] = 8;
    out[8..10].copy_from_slice(&((width - 1) as u16).to_le_bytes());
    out[10..12].copy_from_slice(&((height - 1) as u16).to_le_bytes());
    out[12..14].copy_from_slice(&(width as u16).to_le_bytes());
    out[14..16].copy_from_slice(&(height as u16).to_le_bytes());
    out[16..64].copy_from_slice(&palette[..48]);
    out[65] = 1;
    out[66..68].copy_from_slice(&(bytes_per_line as u16).to_le_bytes());
    out[68] = 1;
    let mut scanline = vec![0u8; bytes_per_line];
    for y in 0..height as usize {
        scanline[..w].copy_from_slice(&indices[y * w..(y + 1) * w]);
        scanline[w..].fill(0);
        encode_rle_line(&scanline, &mut out);
    }
    out.push(0x0C);
    out.extend_from_slice(palette);
    out
}

fn encode_rle_line(line: &[u8], out: &mut Vec<u8>) {
    let mut i = 0usize;
    while i < line.len() {
        let v = line[i];
        let mut run = 1usize;
        while i + run < line.len() && line[i + run] == v && run < 63 {
            run += 1;
        }
        if run >= 2 || v >= 0xC0 {
            out.push(0xC0 | run as u8);
            out.push(v);
        } else {
            out.push(v);
        }
        i += run;
    }
}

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

    let pal_at = |pal: &Option<[u8; 768]>, idx: usize, default: (u8, u8, u8)| match pal {
        Some(p) => (p[idx * 3], p[idx * 3 + 1], p[idx * 3 + 2]),
        None => default,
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
                (8, 1) => pal_at(
                    &pal_data,
                    planes[0].get(x).copied().unwrap_or(0) as usize,
                    (0, 0, 0),
                ),
                (8, 3) => (
                    planes[0].get(x).copied().unwrap_or(0),
                    planes[1].get(x).copied().unwrap_or(0),
                    planes[2].get(x).copied().unwrap_or(0),
                ),
                (1, 1) => {
                    let byte = planes[0].get(x / 8).copied().unwrap_or(0);
                    let bit = (byte >> (7 - (x % 8))) & 1;
                    pal_at(
                        &pal_data,
                        bit as usize,
                        if bit == 1 { (255, 255, 255) } else { (0, 0, 0) },
                    )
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

    Ok((
        Image {
            width,
            height,
            rgba,
        },
        pal_data,
    ))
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

    fn pal4() -> [u8; 768] {
        let mut pal = [0u8; 768];
        pal[0..3].copy_from_slice(&[10, 20, 30]);
        pal[3..6].copy_from_slice(&[200, 0, 0]);
        pal[6..9].copy_from_slice(&[0, 200, 0]);
        pal[200 * 3..200 * 3 + 3].copy_from_slice(&[0, 0, 200]);
        pal
    }

    #[test]
    fn save_pcx_roundtrip_4x4() {
        // 4x4 using palette indices 0,1,2,200 (200 exercises RLE escape >=0xC0).
        let pal = pal4();
        let idx: [u8; 16] = [0, 1, 2, 200, 1, 1, 0, 2, 200, 200, 200, 0, 2, 0, 1, 200];
        let img = Image::from_indices(4, 4, &idx, &pal, None);
        let path = std::env::temp_dir().join("cnc_test_pcx_roundtrip.pcx");
        save_pcx(&path, &img, &pal).expect("save pcx");
        let bytes = std::fs::read(&path).expect("read pcx");
        std::fs::remove_file(&path).ok();
        let (loaded, pal_opt) = decode(&bytes).expect("decode pcx");
        assert_eq!(pal_opt, Some(pal));
        assert_eq!(loaded.width, 4);
        assert_eq!(loaded.height, 4);
        assert_eq!(loaded.rgba, img.rgba);
    }

    #[test]
    fn save_pcx_derived_roundtrip() {
        let pal = pal4();
        let idx: [u8; 16] = [0, 1, 2, 200, 1, 1, 0, 2, 200, 200, 200, 0, 2, 0, 1, 200];
        let img = Image::from_indices(4, 4, &idx, &pal, None);
        let path = std::env::temp_dir().join("cnc_test_pcx_derived.pcx");
        save_pcx_derived(&path, &img).expect("save derived pcx");
        let bytes = std::fs::read(&path).expect("read pcx");
        std::fs::remove_file(&path).ok();
        let (loaded, pal_opt) = decode(&bytes).expect("decode pcx");
        assert_eq!(loaded.rgba, img.rgba);
        let pal_opt = pal_opt.expect("palette trailer");
        // Derived palette: first-appearance order 0,1,2,200 -> indices 0,1,2,3.
        assert_eq!(pal_opt[0..3], [10, 20, 30]);
        assert_eq!(pal_opt[3..6], [200, 0, 0]);
        assert_eq!(pal_opt[6..9], [0, 200, 0]);
        assert_eq!(pal_opt[9..12], [0, 0, 200]);
    }

    #[test]
    fn save_pcx_missing_color_errors() {
        let pal = pal4();
        let mut img = Image::new(2, 1);
        img.set_pixel(0, 0, [10, 20, 30, 255]);
        img.set_pixel(1, 0, [1, 2, 3, 255]);
        let err = encode(&img, &pal).expect_err("missing color must error");
        assert!(matches!(err, ImageError::Unsupported(_)), "{err:?}");
        assert!(err.to_string().contains("PCX 8-bit paletted"), "{err}");
    }

    #[test]
    fn save_pcx_derived_too_many_colors_errors() {
        // 17x16 = 272 unique RGB colors > 256.
        let mut img = Image::new(17, 16);
        for i in 0..272u32 {
            img.set_pixel(i % 17, i / 17, [i as u8, (i >> 8) as u8, 7, 255]);
        }
        let path = std::env::temp_dir().join("cnc_test_pcx_too_many.pcx");
        std::fs::remove_file(&path).ok();
        let err = save_pcx_derived(&path, &img).expect_err(">256 colors must error");
        assert!(err.to_string().contains("PCX 8-bit paletted"), "{err}");
        assert!(err.to_string().contains("256"), "{err}");
        assert!(!path.exists(), "no partial file on error");
    }
}
