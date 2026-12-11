use super::{checked_byte_len, checked_pixel_count, checked_rgba_len, Image, ImageError};
use std::io::Cursor;
use std::path::Path;

pub fn save(path: &Path, rgba: &[u8], width: u32, height: u32) -> std::io::Result<()> {
    let file = std::fs::File::create(path)?;
    let mut encoder = png::Encoder::new(file, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(rgba)?;
    Ok(())
}

fn map_png_error(err: png::DecodingError) -> ImageError {
    match err {
        png::DecodingError::IoError(io) if io.kind() == std::io::ErrorKind::UnexpectedEof => {
            ImageError::Truncated
        }
        png::DecodingError::IoError(io) => ImageError::Io(Box::new(io)),
        png::DecodingError::LimitsExceeded => {
            ImageError::Unsupported("PNG image exceeds decoder limits".to_string())
        }
        other => {
            let msg = other.to_string();
            if msg.contains("does not have enough data") {
                ImageError::Truncated
            } else {
                ImageError::Unsupported(format!("PNG: {msg}"))
            }
        }
    }
}

/// Decode PNG bytes to RGBA8.
///
/// Uses the `png` crate with `Transformations::normalize_to_color8()`
/// (`EXPAND | STRIP_16`): palette images expand to RGB (or RGBA with a
/// `tRNS` chunk), sub-8-bit grayscale expands to 8-bit, and 16-bit samples
/// strip to their high byte. Interlaced (Adam7) frames are deinterlaced by
/// the crate. Output color types handled here are therefore 8-bit
/// grayscale, grayscale+alpha, RGB, and RGBA; anything else is
/// `ImageError::Unsupported`. Dimensions above [`super::MAX_PIXELS`] are
/// rejected before the frame buffer is allocated.
pub fn read(bytes: &[u8]) -> Result<Image, ImageError> {
    if bytes.len() < 8 {
        return Err(ImageError::Truncated);
    }
    if &bytes[..8] != b"\x89PNG\r\n\x1a\n" {
        return Err(ImageError::BadMagic);
    }
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(map_png_error)?;

    let (width, height) = reader.info().size();
    // Enforce the pixel cap before allocating the frame buffer.
    let pixels = checked_pixel_count(width, height)?;
    let rgba_len = checked_rgba_len(width, height)?;

    let mut buf = vec![0u8; reader.output_buffer_size()];
    let output = reader.next_frame(&mut buf).map_err(map_png_error)?;
    if output.width != width || output.height != height {
        return Err(ImageError::Unsupported(format!(
            "PNG frame dimensions {}x{} != header {width}x{height}",
            output.width, output.height
        )));
    }
    // Validate trailing chunks (incl. IEND CRC) so a file truncated after
    // IDAT still errors instead of silently succeeding.
    reader.finish().map_err(map_png_error)?;
    if output.bit_depth != png::BitDepth::Eight {
        return Err(ImageError::Unsupported(format!(
            "PNG output bit depth {:?} not supported",
            output.bit_depth
        )));
    }
    let channels = match output.color_type {
        png::ColorType::Grayscale => 1usize,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        // EXPAND turns Indexed into Rgb/Rgba, so this is unreachable in
        // practice; reject rather than guess if the crate ever changes.
        png::ColorType::Indexed => {
            return Err(ImageError::Unsupported(
                "PNG indexed output not expanded".to_string(),
            ));
        }
    };
    let expected = checked_byte_len(pixels, channels)?;
    if buf.len() < expected {
        return Err(ImageError::Truncated);
    }
    let mut rgba = vec![0u8; rgba_len];
    for (src, dst) in buf[..expected]
        .chunks_exact(channels)
        .zip(rgba.chunks_exact_mut(4))
    {
        match channels {
            1 => {
                dst[0] = src[0];
                dst[1] = src[0];
                dst[2] = src[0];
                dst[3] = 255;
            }
            2 => {
                dst[0] = src[0];
                dst[1] = src[0];
                dst[2] = src[0];
                dst[3] = src[1];
            }
            3 => {
                dst[0] = src[0];
                dst[1] = src[1];
                dst[2] = src[2];
                dst[3] = 255;
            }
            _ => dst.copy_from_slice(src),
        }
    }
    Ok(Image {
        width,
        height,
        rgba,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::load_image;

    fn encode_png(
        color_type: png::ColorType,
        bit_depth: png::BitDepth,
        width: u32,
        height: u32,
        data: &[u8],
        palette: Option<&[u8]>,
    ) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let cursor = Cursor::new(&mut out);
            let mut encoder = png::Encoder::new(cursor, width, height);
            encoder.set_color(color_type);
            encoder.set_depth(bit_depth);
            if let Some(pal) = palette {
                encoder.set_palette(pal.to_vec());
            }
            let mut writer = encoder.write_header().expect("png header");
            writer.write_image_data(data).expect("png data");
        }
        out
    }

    #[test]
    fn png_rgba8_roundtrip_via_save_and_load_image() {
        let mut img = Image::new(4, 2);
        img.set_pixel(0, 0, [255, 0, 0, 255]);
        img.set_pixel(1, 0, [0, 255, 0, 128]);
        img.set_pixel(2, 0, [0, 0, 255, 0]);
        img.set_pixel(3, 1, [12, 34, 56, 78]);
        let path = std::env::temp_dir().join("cnc_test_png_roundtrip.png");
        img.save(&path).expect("save png");
        let bytes = std::fs::read(&path).expect("read png");
        std::fs::remove_file(&path).ok();
        assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        let loaded = load_image(&bytes, "x.png").expect("load_image png");
        assert_eq!(loaded.width, 4);
        assert_eq!(loaded.height, 2);
        assert_eq!(loaded.rgba, img.rgba);
        // Direct module entry point agrees.
        let direct = read(&bytes).expect("png::read");
        assert_eq!(direct.rgba, img.rgba);
    }

    #[test]
    fn png_palette_fixture() {
        // 2x1 indexed 8-bit: index 0 = red, index 1 = green.
        let palette = [255u8, 0, 0, 0, 255, 0];
        let bytes = encode_png(
            png::ColorType::Indexed,
            png::BitDepth::Eight,
            2,
            1,
            &[0, 1],
            Some(&palette),
        );
        let img = load_image(&bytes, "x.png").expect("decode palette png");
        assert_eq!(img.pixel(0, 0), [255, 0, 0, 255]);
        assert_eq!(img.pixel(1, 0), [0, 255, 0, 255]);
    }

    #[test]
    fn png_grayscale_fixture() {
        let bytes = encode_png(
            png::ColorType::Grayscale,
            png::BitDepth::Eight,
            2,
            1,
            &[10, 200],
            None,
        );
        let img = load_image(&bytes, "x.png").expect("decode grayscale png");
        assert_eq!(img.pixel(0, 0), [10, 10, 10, 255]);
        assert_eq!(img.pixel(1, 0), [200, 200, 200, 255]);
    }

    #[test]
    fn png_rgb16_takes_high_byte() {
        // One 16-bit RGB pixel: 0x1234, 0xABCD, 0x00FF (big-endian).
        let data = [0x12u8, 0x34, 0xAB, 0xCD, 0x00, 0xFF];
        let bytes = encode_png(
            png::ColorType::Rgb,
            png::BitDepth::Sixteen,
            1,
            1,
            &data,
            None,
        );
        let img = load_image(&bytes, "x.png").expect("decode rgb16 png");
        assert_eq!(img.pixel(0, 0), [0x12, 0xAB, 0x00, 255]);
    }

    #[test]
    fn png_truncated_err_no_panic() {
        let bytes = encode_png(
            png::ColorType::Rgba,
            png::BitDepth::Eight,
            2,
            2,
            &[255u8; 16],
            None,
        );
        for cut in [8usize, 20, bytes.len() / 2, bytes.len() - 1] {
            let err = match load_image(&bytes[..cut], "x.png") {
                Ok(_) => panic!("truncated png must error"),
                Err(e) => e,
            };
            assert!(
                matches!(err, ImageError::Truncated | ImageError::Unsupported(_)),
                "cut {cut}: unexpected error {err:?}"
            );
        }
        // Shorter than the 8-byte signature.
        assert!(matches!(read(b"\x89PNG"), Err(ImageError::Truncated)));
    }
}
