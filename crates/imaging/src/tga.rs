use super::{checked_byte_len, checked_pixel_count, checked_rgba_len, Image, ImageError};
use std::io::Write;
use std::path::Path;

/// Read a TGA image.
///
/// Supported image types: 1 (color-mapped), 2 (true-color), 3 (grayscale),
/// and their RLE forms 9/10/11. True-color depths 24 (BGR) and 32 (BGRA);
/// grayscale 8; color-mapped 8-bit indices with 15/16/24/32-bit palette
/// entries. Other depths return `ImageError::Unsupported`.
pub fn read(bytes: &[u8]) -> Result<Image, ImageError> {
    if bytes.len() < 18 {
        return Err(ImageError::BadMagic);
    }

    let id_len = bytes[0] as usize;
    let cm_type = bytes[1];
    let img_type = bytes[2];
    let cm_first = u16::from_le_bytes([bytes[3], bytes[4]]) as usize;
    let cm_length = u16::from_le_bytes([bytes[5], bytes[6]]) as usize;
    let cm_entry_bits = bytes[7];
    let width = u16::from_le_bytes([bytes[12], bytes[13]]) as u32;
    let height = u16::from_le_bytes([bytes[14], bytes[15]]) as u32;
    let pixel_depth = bytes[16];
    let desc = bytes[17];
    let bottom_origin = (desc & 0x20) != 0;

    // Reject over-cap dimensions before any allocation from header fields.
    let pixel_total = checked_pixel_count(width, height)?;
    let rgba_len = checked_rgba_len(width, height)?;

    let rle = matches!(img_type, 9..=11);
    let base_type = match img_type {
        1 | 9 => 1,
        2 | 10 => 2,
        3 | 11 => 3,
        other => return Err(ImageError::Unsupported(format!("TGA image type {}", other))),
    };

    let mut pos = 18 + id_len;

    // Color map table.
    let mut colormap: Vec<[u8; 4]> = Vec::new();
    if cm_type == 1 {
        let entry_bytes = (cm_entry_bits as usize).div_ceil(8);
        if !matches!(cm_entry_bits, 15 | 16 | 24 | 32) {
            return Err(ImageError::Unsupported(format!(
                "TGA color map entry size {}",
                cm_entry_bits
            )));
        }
        let total = cm_length.max(1);
        if pos + total * entry_bytes > bytes.len() {
            return Err(ImageError::Truncated);
        }
        colormap.reserve(cm_first + total);
        for _ in 0..cm_first {
            colormap.push([0, 0, 0, 255]);
        }
        for _ in 0..total {
            let e = &bytes[pos..pos + entry_bytes];
            let rgba = match cm_entry_bits {
                15 | 16 => {
                    let v = u16::from_le_bytes([e[0], e[1]]);
                    let r = (((v >> 10) & 0x1F) * 255 / 31) as u8;
                    let g = (((v >> 5) & 0x1F) * 255 / 31) as u8;
                    let b = ((v & 0x1F) * 255 / 31) as u8;
                    let a = if cm_entry_bits == 16 && (v & 0x8000) == 0 {
                        0
                    } else {
                        255
                    };
                    [r, g, b, a]
                }
                24 => [e[2], e[1], e[0], 255],
                32 => [e[2], e[1], e[0], e[3]],
                _ => unreachable!(),
            };
            colormap.push(rgba);
            pos += entry_bytes;
        }
    }

    let pixel_bytes = match base_type {
        1 => 1,
        2 => match pixel_depth {
            24 => 3,
            32 => 4,
            d => {
                return Err(ImageError::Unsupported(format!(
                    "TGA true-color depth {}",
                    d
                )))
            }
        },
        3 => match pixel_depth {
            8 => 1,
            d => {
                return Err(ImageError::Unsupported(format!(
                    "TGA grayscale depth {}",
                    d
                )))
            }
        },
        _ => unreachable!(),
    };

    // Decode the raw byte stream (RLE or raw) into a flat pixel byte buffer.
    let mut raw = vec![0u8; checked_byte_len(pixel_total, pixel_bytes)?];
    let mut out = 0usize;
    if rle {
        while out < pixel_total {
            if pos >= bytes.len() {
                return Err(ImageError::Truncated);
            }
            let control = bytes[pos];
            pos += 1;
            let count = (control & 0x7F) as usize + 1;
            if control & 0x80 != 0 {
                // RLE packet: repeat next pixel `count` times
                if pos + pixel_bytes > bytes.len() {
                    return Err(ImageError::Truncated);
                }
                let px = &bytes[pos..pos + pixel_bytes];
                pos += pixel_bytes;
                for _ in 0..count {
                    if out >= pixel_total {
                        break;
                    }
                    raw[out * pixel_bytes..(out + 1) * pixel_bytes].copy_from_slice(px);
                    out += 1;
                }
            } else {
                // Raw packet: `count` literal pixels
                for _ in 0..count {
                    if out >= pixel_total {
                        break;
                    }
                    if pos + pixel_bytes > bytes.len() {
                        return Err(ImageError::Truncated);
                    }
                    raw[out * pixel_bytes..(out + 1) * pixel_bytes]
                        .copy_from_slice(&bytes[pos..pos + pixel_bytes]);
                    pos += pixel_bytes;
                    out += 1;
                }
            }
        }
    } else {
        let need = checked_byte_len(pixel_total, pixel_bytes)?;
        if pos + need > bytes.len() {
            return Err(ImageError::Truncated);
        }
        raw.copy_from_slice(&bytes[pos..pos + need]);
    }

    let mut rgba = vec![0u8; rgba_len];
    for i in 0..pixel_total {
        let src = i * pixel_bytes;
        let (r, g, b, a) = match base_type {
            1 => {
                let idx = raw[src] as usize;
                let entry = colormap.get(idx).copied().unwrap_or([0, 0, 0, 255]);
                (entry[0], entry[1], entry[2], entry[3])
            }
            2 => {
                if pixel_bytes == 3 {
                    (raw[src + 2], raw[src + 1], raw[src], 255)
                } else {
                    (raw[src + 2], raw[src + 1], raw[src], raw[src + 3])
                }
            }
            3 => (raw[src], raw[src], raw[src], 255),
            _ => unreachable!(),
        };
        let file_x = i % width as usize;
        let file_y = i / width as usize;
        let dest_y = if bottom_origin {
            height as usize - 1 - file_y
        } else {
            file_y
        };
        let off = (dest_y * width as usize + file_x) * 4;
        rgba[off] = r;
        rgba[off + 1] = g;
        rgba[off + 2] = b;
        rgba[off + 3] = a;
    }

    Ok(Image {
        width,
        height,
        rgba,
    })
}

pub fn save_tga(path: &Path, rgba: &[u8], width: u32, height: u32) -> std::io::Result<()> {
    let mut file = std::fs::File::create(path)?;
    let mut header = [0u8; 18];
    header[2] = 2; // uncompressed true-color
    header[12] = width as u8;
    header[13] = (width >> 8) as u8;
    header[14] = height as u8;
    header[15] = (height >> 8) as u8;
    header[16] = 24;
    header[17] = 0x00; // top-origin

    file.write_all(&header)?;

    let pixel_count = (width * height) as usize;
    let mut bgr = vec![0u8; pixel_count * 3];
    for i in 0..pixel_count {
        bgr[i * 3] = rgba[i * 4 + 2];
        bgr[i * 3 + 1] = rgba[i * 4 + 1];
        bgr[i * 3 + 2] = rgba[i * 4];
    }
    file.write_all(&bgr)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(img_type: u8, width: u16, height: u16, depth: u8, desc: u8) -> Vec<u8> {
        let mut b = vec![0u8; 18];
        b[2] = img_type;
        b[12..14].copy_from_slice(&width.to_le_bytes());
        b[14..16].copy_from_slice(&height.to_le_bytes());
        b[16] = depth;
        b[17] = desc;
        b
    }

    fn valid_2x2_24bpp() -> Vec<u8> {
        // BGR pixels: (10,20,30) (40,50,60) (70,80,90) (100,110,120)
        let mut b = header(2, 2, 2, 24, 0);
        b.extend_from_slice(&[10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 110, 120]);
        b
    }

    #[test]
    fn truncated_at_every_header_boundary_is_err_not_panic() {
        let full = valid_2x2_24bpp();
        for len in 0..18 {
            assert!(read(&full[..len]).is_err(), "len {len} must be Err");
        }
        assert!(matches!(read(&full[..0]), Err(ImageError::BadMagic)));
        assert!(matches!(read(&full[..17]), Err(ImageError::BadMagic)));
    }

    #[test]
    fn truncated_pixel_data_is_err_not_panic() {
        let full = valid_2x2_24bpp();
        for len in 18..full.len() {
            assert!(
                matches!(read(&full[..len]), Err(ImageError::Truncated)),
                "len {len} must be Truncated, got {:?}",
                read(&full[..len]).map(|i| (i.width, i.height))
            );
        }
    }

    #[test]
    fn truncated_id_and_colormap_are_err_not_panic() {
        // id_len claims 4 id bytes, none present.
        let mut b = header(2, 1, 1, 24, 0);
        b[0] = 4;
        b.extend_from_slice(&[1, 2, 3]);
        assert!(matches!(read(&b), Err(ImageError::Truncated)));
        // Color-mapped: 2 palette entries of 24 bits claimed, 1 present.
        let mut b = header(1, 1, 1, 8, 0);
        b[1] = 1;
        b[5..7].copy_from_slice(&2u16.to_le_bytes());
        b[7] = 24;
        b.extend_from_slice(&[10, 20, 30]);
        assert!(matches!(read(&b), Err(ImageError::Truncated)));
    }

    #[test]
    fn truncated_rle_packets_are_err_not_panic() {
        // RLE true-color 2x1: header only, no packet.
        let b = header(10, 2, 1, 24, 0);
        assert!(matches!(read(&b), Err(ImageError::Truncated)));
        // RLE packet header present, pixel bytes missing.
        let mut b = header(10, 2, 1, 24, 0);
        b.push(0x81);
        b.push(10);
        assert!(matches!(read(&b), Err(ImageError::Truncated)));
        // Raw packet claims 2 pixels, only 1 present.
        let mut b = header(10, 2, 1, 24, 0);
        b.push(0x01);
        b.extend_from_slice(&[10, 20, 30]);
        assert!(matches!(read(&b), Err(ImageError::Truncated)));
    }

    #[test]
    fn decodes_valid_synthetic_truecolor_tga() {
        let img = read(&valid_2x2_24bpp()).expect("valid synthetic TGA");
        assert_eq!((img.width, img.height), (2, 2));
        assert_eq!(
            img.rgba,
            vec![
                30, 20, 10, 255, //
                60, 50, 40, 255, //
                90, 80, 70, 255, //
                120, 110, 100, 255,
            ]
        );
    }

    #[test]
    fn decodes_valid_synthetic_grayscale_and_rle_tga() {
        let mut b = header(3, 2, 1, 8, 0);
        b.extend_from_slice(&[7, 200]);
        let img = read(&b).expect("valid grayscale TGA");
        assert_eq!((img.width, img.height), (2, 1));
        assert_eq!(img.rgba, vec![7, 7, 7, 255, 200, 200, 200, 255]);

        // RLE packet: repeat one BGR pixel twice.
        let mut b = header(10, 2, 1, 24, 0);
        b.extend_from_slice(&[0x81, 10, 20, 30]);
        let img = read(&b).expect("valid RLE TGA");
        assert_eq!(img.rgba, vec![30, 20, 10, 255, 30, 20, 10, 255]);
    }

    #[test]
    fn decodes_16bit_colormap_max_channels_without_overflow() {
        // 1x1 color-mapped, one 16-bit entry with all 5-bit channels at
        // max (31): scaling 31 * 255 / 31 must not overflow u8.
        let mut b = header(1, 1, 1, 8, 0);
        b[1] = 1;
        b[5..7].copy_from_slice(&1u16.to_le_bytes());
        b[7] = 16;
        b.extend_from_slice(&0xFFFFu16.to_le_bytes());
        b.push(0);
        let img = read(&b).expect("valid 16-bit color-mapped TGA");
        assert_eq!(img.rgba, vec![255, 255, 255, 255]);
    }
}
