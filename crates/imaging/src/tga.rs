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

    let rle = matches!(img_type, 9 | 10 | 11);
    let base_type = match img_type {
        1 | 9 => 1,
        2 | 10 => 2,
        3 | 11 => 3,
        other => {
            return Err(ImageError::Unsupported(format!(
                "TGA image type {}",
                other
            )))
        }
    };

    let mut pos = 18 + id_len;

    // Color map table.
    let mut colormap: Vec<[u8; 4]> = Vec::new();
    if cm_type == 1 {
        let entry_bytes = (cm_entry_bits as usize + 7) / 8;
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
                    let r = ((v >> 10) & 0x1F) as u8 * 255 / 31;
                    let g = ((v >> 5) & 0x1F) as u8 * 255 / 31;
                    let b = (v & 0x1F) as u8 * 255 / 31;
                    let a = if cm_entry_bits == 16 && (v & 0x8000) == 0 { 0 } else { 255 };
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

    Ok(Image { width, height, rgba })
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