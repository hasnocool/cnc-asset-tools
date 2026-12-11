use super::{checked_rgba_len, Image, ImageError};
use std::io::{self, Write};
use std::path::Path;

pub fn read_bmp(bytes: &[u8]) -> Result<Image, ImageError> {
    if bytes.len() < 14 {
        return Err(ImageError::Truncated);
    }

    let data_offset = u32::from_le_bytes([bytes[10], bytes[11], bytes[12], bytes[13]]) as usize;
    if bytes.len() < 30 {
        return Err(ImageError::Truncated);
    }
    let dib = 14usize;
    let dib_header_size =
        u32::from_le_bytes([bytes[dib], bytes[dib + 1], bytes[dib + 2], bytes[dib + 3]]) as usize;

    let width = i32::from_le_bytes([
        bytes[dib + 4],
        bytes[dib + 5],
        bytes[dib + 6],
        bytes[dib + 7],
    ]);
    let height = i32::from_le_bytes([
        bytes[dib + 8],
        bytes[dib + 9],
        bytes[dib + 10],
        bytes[dib + 11],
    ]);
    let bits_per_pixel = u16::from_le_bytes([bytes[dib + 14], bytes[dib + 15]]);

    let width_u = width.max(0) as u32;
    let height_u = height.unsigned_abs();
    let bpp = bits_per_pixel as usize;

    let rgba_len = checked_rgba_len(width_u, height_u)?;
    let mut rgba = vec![0u8; rgba_len];

    match bpp {
        8 => {
            let palette_start = 14 + dib_header_size;
            let mut palette = [0u8; 768];
            let palette_entries = 256usize;
            let pal_data_end = palette_start + (palette_entries * 4);
            if pal_data_end <= bytes.len() {
                for i in 0..palette_entries {
                    let idx = palette_start + (i * 4);
                    let b_val = bytes[idx];
                    let g_val = bytes[idx + 1];
                    let r_val = bytes[idx + 2];
                    palette[i * 3] = r_val;
                    palette[i * 3 + 1] = g_val;
                    palette[i * 3 + 2] = b_val;
                }
            }
            let row_stride = row_stride(width_u, bpp);
            let bottom_up = height > 0;
            for fy in 0..height_u as usize {
                let dest_y = if bottom_up {
                    height_u as usize - 1 - fy
                } else {
                    fy
                };
                let row_offset = data_offset + (fy * row_stride);
                for x in 0..width_u as usize {
                    let bi = row_offset + x;
                    if bi >= bytes.len() {
                        break;
                    }
                    let pal_idx = bytes[bi];
                    let r = palette[pal_idx as usize * 3];
                    let g = palette[pal_idx as usize * 3 + 1];
                    let b = palette[pal_idx as usize * 3 + 2];
                    let offset = (dest_y * width_u as usize + x) * 4;
                    if offset + 3 < rgba.len() {
                        rgba[offset] = r;
                        rgba[offset + 1] = g;
                        rgba[offset + 2] = b;
                        rgba[offset + 3] = 255;
                    }
                }
            }
        }
        24 => {
            let row_stride = row_stride(width_u, bpp);
            let bottom_up = height > 0;
            for fy in 0..height_u as usize {
                let dest_y = if bottom_up {
                    height_u as usize - 1 - fy
                } else {
                    fy
                };
                let row_start = data_offset + (fy * row_stride);
                for x in 0..width_u as usize {
                    let bi = row_start + x * 3;
                    if bi + 2 >= bytes.len() {
                        break;
                    }
                    let b_val = bytes[bi];
                    let g_val = bytes[bi + 1];
                    let r_val = bytes[bi + 2];
                    let offset = (dest_y * width_u as usize + x) * 4;
                    if offset + 3 < rgba.len() {
                        rgba[offset] = r_val;
                        rgba[offset + 1] = g_val;
                        rgba[offset + 2] = b_val;
                        rgba[offset + 3] = 255;
                    }
                }
            }
        }
        32 => {
            let row_stride = row_stride(width_u, bpp);
            let bottom_up = height > 0;
            for fy in 0..height_u as usize {
                let dest_y = if bottom_up {
                    height_u as usize - 1 - fy
                } else {
                    fy
                };
                let row_start = data_offset + (fy * row_stride);
                for x in 0..width_u as usize {
                    let bi = row_start + x * 4;
                    if bi + 3 >= bytes.len() {
                        break;
                    }
                    let b_val = bytes[bi];
                    let g_val = bytes[bi + 1];
                    let r_val = bytes[bi + 2];
                    let a_val = bytes[bi + 3];
                    let offset = (dest_y * width_u as usize + x) * 4;
                    if offset + 3 < rgba.len() {
                        rgba[offset] = r_val;
                        rgba[offset + 1] = g_val;
                        rgba[offset + 2] = b_val;
                        rgba[offset + 3] = a_val;
                    }
                }
            }
        }
        _ => {
            return Err(ImageError::Unsupported(format!(
                "{} bpp not supported",
                bpp
            )))
        }
    }

    Ok(Image {
        width: width_u,
        height: height_u,
        rgba,
    })
}

pub fn save_bmp(path: &Path, rgba: &[u8], width: u32, height: u32) -> io::Result<()> {
    let mut file = std::fs::File::create(path)?;
    let bpp = 24usize;
    let row_stride = row_stride(width, bpp);

    let file_size = 14 + 40 + row_stride * height as usize;

    // File header: 14 bytes
    file.write_all(b"BM")?;
    file.write_all(&(file_size as u32).to_le_bytes())?;
    file.write_all(&0u32.to_le_bytes())?; // reserved
    file.write_all(&(14u32 + 40u32).to_le_bytes())?; // data offset

    // DIB header: 40 bytes
    file.write_all(&40u32.to_le_bytes())?;
    file.write_all(&(width as i32).to_le_bytes())?;
    file.write_all(&(height as i32).to_le_bytes())?;
    file.write_all(&1u16.to_le_bytes())?; // planes
    file.write_all(&(bpp as u16).to_le_bytes())?;
    file.write_all(&0u32.to_le_bytes())?; // compression (BI_RGB)
    file.write_all(&((row_stride * height as usize) as u32).to_le_bytes())?; // image size
    file.write_all(&0i32.to_le_bytes())?; // x ppm
    file.write_all(&0i32.to_le_bytes())?; // y ppm
    file.write_all(&0u32.to_le_bytes())?; // palette count
    file.write_all(&0u32.to_le_bytes())?; // important colors

    // Pixel data bottom-up, BGR: file row 0 = image bottom row.
    let mut pixel_data = vec![0u8; row_stride * height as usize];
    for y in 0..height {
        let file_row = (height - 1 - y) as usize;
        for x in 0..width {
            let src = ((y * width + x) * 4) as usize;
            if src + 3 < rgba.len() {
                let r = rgba[src];
                let g = rgba[src + 1];
                let b = rgba[src + 2];
                let offset = file_row * row_stride + x as usize * 3;
                pixel_data[offset] = b;
                pixel_data[offset + 1] = g;
                pixel_data[offset + 2] = r;
            }
        }
    }
    file.write_all(&pixel_data)?;
    Ok(())
}

fn row_stride(width: u32, bpp: usize) -> usize {
    (width as usize * bpp).div_ceil(32) * 4
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_bm_file_is_truncated_not_panic() {
        let mut bytes = vec![0u8; 18];
        bytes[0] = b'B';
        bytes[1] = b'M';
        assert!(matches!(read_bmp(&bytes), Err(ImageError::Truncated)));
    }
}
