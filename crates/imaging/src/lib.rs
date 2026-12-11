use std::path::Path;

pub mod bmp;
pub mod pcx;
pub mod png;
pub mod ppm;
pub mod tga;
/// Maximum pixels in one image (16,777,216 = 2^24). Matches the per-frame
/// cap used by the SHP/VQA decoders (16M); larger dimensions are rejected
/// with `ImageError::Unsupported` before any allocation.
pub const MAX_PIXELS: u64 = 16_777_216;

/// Checked `width * height` pixel count, rejecting values above
/// [`MAX_PIXELS`] (and any `u64` overflow) before allocation.
pub(crate) fn checked_pixel_count(width: u32, height: u32) -> Result<usize, ImageError> {
    let pixels = (width as u64).checked_mul(height as u64).ok_or_else(|| {
        ImageError::Unsupported(format!("image dimensions {width}x{height} overflow"))
    })?;
    if pixels > MAX_PIXELS {
        return Err(ImageError::Unsupported(format!(
            "image {width}x{height} exceeds {MAX_PIXELS} pixels"
        )));
    }
    Ok(pixels as usize)
}

pub(crate) fn checked_rgba_len(width: u32, height: u32) -> Result<usize, ImageError> {
    checked_pixel_count(width, height)?
        .checked_mul(4)
        .ok_or_else(|| ImageError::Unsupported(format!("image {width}x{height} too large")))
}

pub(crate) fn checked_byte_len(pixels: usize, bytes_per_pixel: usize) -> Result<usize, ImageError> {
    pixels.checked_mul(bytes_per_pixel).ok_or_else(|| {
        ImageError::Unsupported(format!("{pixels} pixels x {bytes_per_pixel} bytes overflow"))
    })
}

pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Image {
    /// Zero-filled image. Dimensions above [`MAX_PIXELS`] (or overflowing
    /// `width*height*4`) yield an empty `rgba` buffer instead of panicking
    /// or attempting a huge allocation; use [`Image::try_new`] to get the
    /// `ImageError::Unsupported` error instead.
    pub fn new(width: u32, height: u32) -> Image {
        Self::try_new(width, height).unwrap_or_else(|_| Image {
            width,
            height,
            rgba: Vec::new(),
        })
    }

    /// Zero-filled image, rejecting dimensions above [`MAX_PIXELS`].
    pub fn try_new(width: u32, height: u32) -> Result<Self, ImageError> {
        Ok(Image {
            width,
            height,
            rgba: vec![0u8; checked_rgba_len(width, height)?],
        })
    }

    pub fn from_rgba(width: u32, height: u32, rgba: Vec<u8>) -> Result<Self, ImageError> {
        let expected_len = checked_rgba_len(width, height)?;
        if rgba.len() != expected_len {
            return Err(ImageError::Unsupported(format!(
                "RGBA length {} != expected {}",
                rgba.len(),
                expected_len
            )));
        }
        Ok(Image { width, height, rgba })
    }

    /// Build RGBA from palette indices. Extra indices beyond `w*h` are
    /// truncated; missing indices stay zero (transparent black). Dimensions
    /// above [`MAX_PIXELS`] yield an empty `rgba` buffer (no panic/OOM);
    /// `pixel`/`set_pixel` stay safe on such an image.
    pub fn from_indices(
        w: u32,
        h: u32,
        indices: &[u8],
        palette: &[u8; 768],
        transparent: Option<u8>,
    ) -> Image {
        let pixels = match checked_pixel_count(w, h) {
            Ok(p) => p,
            Err(_) => return Image { width: w, height: h, rgba: Vec::new() },
        };
        let mut rgba = vec![0u8; pixels * 4];
        for (i, &pal_idx) in indices.iter().take(pixels).enumerate() {
            let base = pal_idx as usize * 3;
            let (r, g, b) = (palette[base], palette[base + 1], palette[base + 2]);
            let o = i * 4;
            if transparent == Some(pal_idx) {
                rgba[o] = 0;
                rgba[o + 1] = 0;
                rgba[o + 2] = 0;
                rgba[o + 3] = 0;
            } else {
                rgba[o] = r;
                rgba[o + 1] = g;
                rgba[o + 2] = b;
                rgba[o + 3] = 255;
            }
        }
        Image { width: w, height: h, rgba }
    }

    fn pixel_offset(&self, x: u32, y: u32) -> Option<usize> {
        if x >= self.width || y >= self.height {
            return None;
        }
        (y as usize)
            .checked_mul(self.width as usize)?
            .checked_add(x as usize)?
            .checked_mul(4)
            .filter(|o| o.checked_add(3).map_or(false, |end| end < self.rgba.len()))
    }

    /// Pixel at `(x, y)`, or `[0, 0, 0, 0]` when out of bounds.
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        match self.pixel_offset(x, y) {
            Some(o) => [self.rgba[o], self.rgba[o + 1], self.rgba[o + 2], self.rgba[o + 3]],
            None => [0, 0, 0, 0],
        }
    }

    /// Set pixel at `(x, y)`; out-of-bounds writes are a no-op.
    pub fn set_pixel(&mut self, x: u32, y: u32, px: [u8; 4]) {
        if let Some(o) = self.pixel_offset(x, y) {
            self.rgba[o] = px[0];
            self.rgba[o + 1] = px[1];
            self.rgba[o + 2] = px[2];
            self.rgba[o + 3] = px[3];
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        match ext.as_str() {
            "png" => png::save(path, &self.rgba, self.width, self.height),
            "tga" => tga::save_tga(path, &self.rgba, self.width, self.height),
            "bmp" => bmp::save_bmp(path, &self.rgba, self.width, self.height),
            "ppm" => ppm::save_ppm(path, &self.rgba, self.width, self.height),
            _ => Err(std::io::Error::new(
                std::io::ErrorKind::Other,
                format!("unsupported save extension: {}", ext),
            )),
        }
    }
}

pub fn load_image(bytes: &[u8], hint_name: &str) -> Result<Image, ImageError> {
    if bytes.len() >= 2 {
        let magic = bytes[0];
        if magic == 0x0A {
            return pcx::decode(bytes).map(|(img, _)| img);
        }
    }
    let is_tga_hint = hint_name.to_lowercase().ends_with(".tga");
    let is_tga_footer = bytes.len() >= 18
        && &bytes[bytes.len() - 18..bytes.len() - 1] == b"TRUEVISION-XFILE";
    if is_tga_hint || is_tga_footer {
        return tga::read(bytes);
    }
    if bytes.len() >= 2 && bytes[0] == b'B' && bytes[1] == b'M' {
        return bmp::read_bmp(bytes);
    }
    Err(ImageError::BadMagic)
}

pub fn parse_pal(bytes: &[u8]) -> Result<[u8; 768], ImageError> {
    let mut palette = [0u8; 768];
    if bytes.len() < 768 {
        // Pad with zeros (black)
        let n = bytes.len();
        palette[..n].copy_from_slice(&bytes[..n]);
    } else {
        palette.copy_from_slice(&bytes[..768]);
    }
    Ok(palette)
}

pub fn read_pal(path: &Path) -> std::io::Result<[u8; 768]> {
    let data = std::fs::read(path)?;
    parse_pal(&data).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))
}

/// Grayscale ramp fallback palette: index `i` maps to RGB `(i, i, i)`.
/// Shared by all frontends (CLI, viewer, dep viewer) so the fallback
/// rendering is identical everywhere.
pub fn grayscale_palette() -> [u8; 768] {
    let mut pal = [0u8; 768];
    for i in 0..256usize {
        let v = i as u8;
        pal[i * 3] = v;
        pal[i * 3 + 1] = v;
        pal[i * 3 + 2] = v;
    }
    pal
}

#[derive(Debug)]
pub enum ImageError {
    BadMagic,
    Unsupported(String),
    Truncated,
    Io(Box<std::io::Error>),
}

impl std::fmt::Display for ImageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ImageError::BadMagic => write!(f, "bad magic number"),
            ImageError::Unsupported(s) => write!(f, "unsupported: {}", s),
            ImageError::Truncated => write!(f, "truncated data"),
            ImageError::Io(e) => write!(f, "IO error: {}", e),
        }
    }
}

impl std::error::Error for ImageError {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn test_image() -> Image {
        let mut img = Image::new(4, 2);
        img.set_pixel(0, 0, [255, 0, 0, 255]);
        img.set_pixel(1, 0, [0, 255, 0, 255]);
        img.set_pixel(2, 0, [0, 0, 255, 255]);
        img.set_pixel(3, 0, [255, 255, 255, 128]);
        img
    }

    #[test]
    fn test_image_new_zeroed() {
        let img = Image::new(3, 3);
        assert_eq!(img.rgba.len(), 36);
        assert!(img.rgba.iter().all(|&b| b == 0));
    }

    #[test]
    fn test_from_indices() {
        let mut palette = [0u8; 768];
        palette[1 * 3] = 10;
        palette[1 * 3 + 1] = 20;
        palette[1 * 3 + 2] = 30;
        let indices = vec![0u8, 1, 1, 0];
        let img = Image::from_indices(2, 2, &indices, &palette, Some(0));
        assert_eq!(img.pixel(0, 0), [0, 0, 0, 0]); // transparent index 0
        assert_eq!(img.pixel(1, 0), [10, 20, 30, 255]);
    }

    #[test]
    fn test_tga_roundtrip() {
        let img = test_image();
        let dir = std::env::temp_dir();
        let path = dir.join("cnc_test_tga_roundtrip.tga");
        img.save(&path).expect("save tga");
        let bytes = std::fs::read(&path).expect("read tga");
        std::fs::remove_file(&path).ok();
        let loaded = tga::read(&bytes).expect("load tga");
        assert_eq!(loaded.width, 4);
        assert_eq!(loaded.height, 2);
        // RGB channels survive (alpha dropped for 24-bit TGA)
        assert_eq!(loaded.pixel(0, 0)[0..3], [255, 0, 0][0..3]);
        assert_eq!(loaded.pixel(1, 0)[0..3], [0, 255, 0][0..3]);
        assert_eq!(loaded.pixel(2, 0)[0..3], [0, 0, 255][0..3]);
    }

    #[test]
    fn test_bmp_roundtrip() {
        let img = test_image();
        let dir = std::env::temp_dir();
        let path = dir.join("cnc_test_bmp_roundtrip.bmp");
        img.save(&path).expect("save bmp");
        let bytes = std::fs::read(&path).expect("read bmp");
        std::fs::remove_file(&path).ok();
        let loaded = bmp::read_bmp(&bytes).expect("load bmp");
        assert_eq!(loaded.width, 4);
        assert_eq!(loaded.height, 2);
        assert_eq!(loaded.pixel(0, 0)[0..3], [255, 0, 0][0..3]);
        assert_eq!(loaded.pixel(1, 0)[0..3], [0, 255, 0][0..3]);
        assert_eq!(loaded.pixel(2, 0)[0..3], [0, 0, 255][0..3]);
    }

    #[test]
    fn test_load_image_bmp_sniff() {
        let img = test_image();
        let dir = std::env::temp_dir();
        let path = dir.join("cnc_test_load_sniff.bmp");
        img.save(&path).expect("save bmp");
        let bytes = std::fs::read(&path).expect("read");
        std::fs::remove_file(&path).ok();
        let loaded = load_image(&bytes, "x.bmp").expect("load via sniff");
        assert_eq!(loaded.width, 4);
        assert_eq!(loaded.pixel(0, 0)[0..3], [255, 0, 0][0..3]);
    }

    #[test]
    fn test_pcx_decode_fixture() {
        // Synthesize 8-bit PCX: 128-byte header + RLE data + 257-byte palette trailer
        let width: u32 = 4;
        let height: u32 = 2;
        let mut pcx = vec![0u8; 128];
        pcx[0] = 0x0A; // magic
        pcx[2] = 1; // RLE encoding
        pcx[3] = 8; // 8 bits per pixel per plane
        // xmax = width-1, ymax = height-1 (LE)
        pcx[8] = (width as u16 - 1) as u8;
        pcx[9] = 0;
        pcx[10] = (height as u16 - 1) as u8;
        pcx[11] = 0;
        pcx[65] = 1; // 1 plane
        pcx[66] = width as u8; // bytes per line
        pcx[67] = 0;

        // RLE: 0xC0|count then value; 4x index 1, then 4x index 7
        let mut data = Vec::new();
        data.push(0xC0 | 4); // run of 4
        data.push(1);
        data.push(0xC0 | 4);
        data.push(7);
        pcx.extend_from_slice(&data);

        // Palette trailer: 1 publisher byte + 768 palette bytes
        pcx.push(0x0C);
        let mut pal = [0u8; 768];
        pal[1 * 3] = 100;
        pal[1 * 3 + 1] = 110;
        pal[1 * 3 + 2] = 120;
        pal[7 * 3] = 200;
        pal[7 * 3 + 1] = 210;
        pal[7 * 3 + 2] = 220;
        pcx.extend_from_slice(&pal);

        let (img, pal_opt) = pcx::decode(&pcx).expect("decode pcx");
        assert_eq!(img.width, 4);
        assert_eq!(img.height, 2);
        assert!(pal_opt.is_some());
        assert_eq!(img.pixel(0, 0)[0..3], [100, 110, 120][0..3]);
        assert_eq!(img.pixel(3, 0)[0..3], [100, 110, 120][0..3]);
        assert_eq!(img.pixel(0, 1)[0..3], [200, 210, 220][0..3]);
    }

    #[test]
    fn test_tga_rle_decode() {
        // 2x1 true-color type 10 (RLE), 24-bit, top-origin.
        // RLE raw packet: control = 1 -> 2 literal pixels.
        let mut tga = Vec::new();
        let mut header = [0u8; 18];
        header[2] = 10;
        header[12] = 2; // width
        header[14] = 1; // height
        header[16] = 24;
        header[17] = 0x00;
        tga.extend_from_slice(&header);
        tga.push(0x01); // raw packet, 2 pixels
        tga.extend_from_slice(&[0, 0, 255]); // BGR red
        tga.extend_from_slice(&[0, 255, 0]); // BGR green
        let img = tga::read(&tga).expect("decode rle tga");
        assert_eq!(img.width, 2);
        assert_eq!(img.height, 1);
        assert_eq!(img.pixel(0, 0), [255, 0, 0, 255]);
        assert_eq!(img.pixel(1, 0), [0, 255, 0, 255]);
    }

    #[test]
    fn test_tga_paletted_decode() {
        // 2x1 color-mapped type 1, 8-bit indices, 24-bit palette.
        let mut tga = Vec::new();
        let mut header = [0u8; 18];
        header[1] = 1; // color map present
        header[2] = 1; // color-mapped
        header[5] = 2; // cm length = 2
        header[7] = 24; // cm entry bits
        header[12] = 2; // width
        header[14] = 1; // height
        header[16] = 8; // index depth
        header[17] = 0x00;
        tga.extend_from_slice(&header);
        // Palette entries (BGR): red, blue
        tga.extend_from_slice(&[0, 0, 255]);
        tga.extend_from_slice(&[255, 0, 0]);
        // Indices: 0, 1
        tga.extend_from_slice(&[0, 1]);
        let img = tga::read(&tga).expect("decode paletted tga");
        assert_eq!(img.pixel(0, 0), [255, 0, 0, 255]);
        assert_eq!(img.pixel(1, 0), [0, 0, 255, 255]);
    }

    #[test]
    fn test_parse_pal() {
        let mut bytes = vec![1u8, 2, 3];
        bytes.extend_from_slice(&[0u8; 800]);
        let pal = parse_pal(&bytes).expect("parse pal");
        assert_eq!(pal[0], 1);
        assert_eq!(pal[1], 2);
        assert_eq!(pal[2], 3);
    }

    #[test]
    fn test_ppm_save() {
        let img = test_image();
        let dir = std::env::temp_dir();
        let path = dir.join("cnc_test_ppm.ppm");
        img.save(&path).expect("save ppm");
        let bytes = std::fs::read(&path).expect("read ppm");
        std::fs::remove_file(&path).ok();
        assert_eq!(&bytes[..2], b"P6");
    }

    #[test]
    fn test_unsupported_extension() {
        let img = Image::new(2, 2);
        let result = img.save(Path::new("/tmp/cnc_test.xyz"));
        assert!(result.is_err());
    }

    #[test]
    fn huge_dims_error_not_panic() {
        assert!(matches!(Image::try_new(u32::MAX, u32::MAX), Err(ImageError::Unsupported(_))));
        assert!(matches!(Image::try_new(5000, 5000), Err(ImageError::Unsupported(_))));
        assert!(matches!(
            Image::from_rgba(u32::MAX, u32::MAX, Vec::new()),
            Err(ImageError::Unsupported(_))
        ));
        assert!(matches!(
            Image::from_rgba(5000, 5000, Vec::new()),
            Err(ImageError::Unsupported(_))
        ));
        // Legacy infallible constructor must not panic or allocate huge.
        let img = Image::new(u32::MAX, u32::MAX);
        assert!(img.rgba.is_empty());
        assert_eq!(img.pixel(0, 0), [0, 0, 0, 0]);
    }

    #[test]
    fn from_indices_extra_indices_truncated() {
        let mut palette = [0u8; 768];
        palette[3] = 10;
        palette[4] = 20;
        palette[5] = 30;
        let indices = vec![1u8, 1, 1, 1, 1, 1, 1, 1];
        let img = Image::from_indices(2, 2, &indices, &palette, None);
        assert_eq!(img.rgba.len(), 16);
        assert_eq!(img.pixel(1, 1), [10, 20, 30, 255]);
        // Fewer indices zero-pad (existing behavior).
        let img = Image::from_indices(2, 2, &[1u8], &palette, None);
        assert_eq!(img.pixel(0, 0), [10, 20, 30, 255]);
        assert_eq!(img.pixel(1, 1), [0, 0, 0, 0]);
        // Over-cap dimensions: empty buffer, no panic.
        let img = Image::from_indices(u32::MAX, u32::MAX, &[1u8], &palette, None);
        assert!(img.rgba.is_empty());
    }

    #[test]
    fn pixel_oob_safe() {
        let mut img = Image::new(2, 2);
        assert_eq!(img.pixel(2, 0), [0, 0, 0, 0]);
        assert_eq!(img.pixel(0, 2), [0, 0, 0, 0]);
        assert_eq!(img.pixel(u32::MAX, u32::MAX), [0, 0, 0, 0]);
        img.set_pixel(2, 0, [9, 9, 9, 9]);
        img.set_pixel(u32::MAX, u32::MAX, [9, 9, 9, 9]);
        assert!(img.rgba.iter().all(|b| *b == 0));
        img.set_pixel(1, 1, [1, 2, 3, 4]);
        assert_eq!(img.pixel(1, 1), [1, 2, 3, 4]);
    }

    #[test]
    fn readers_reject_huge_dims() {
        // TGA 65535x65535 true-color header: ~17GB if unchecked.
        let mut tga = vec![0u8; 18];
        tga[2] = 2;
        tga[12..14].copy_from_slice(&65535u16.to_le_bytes());
        tga[14..16].copy_from_slice(&65535u16.to_le_bytes());
        tga[16] = 24;
        assert!(matches!(tga::read(&tga), Err(ImageError::Unsupported(_))));
        // PCX 65536x65536 header.
        let mut pcx = vec![0u8; 128];
        pcx[0] = 0x0A;
        pcx[2] = 1;
        pcx[3] = 8;
        pcx[8..10].copy_from_slice(&65535u16.to_le_bytes());
        pcx[10..12].copy_from_slice(&65535u16.to_le_bytes());
        pcx[65] = 1;
        pcx[66] = 1;
        assert!(matches!(pcx::decode(&pcx), Err(ImageError::Unsupported(_))));
        // BMP 100000x100000 header.
        let mut bmp = vec![0u8; 54];
        bmp[0] = b'B';
        bmp[1] = b'M';
        bmp[10..14].copy_from_slice(&54u32.to_le_bytes());
        bmp[14..18].copy_from_slice(&40u32.to_le_bytes());
        bmp[18..22].copy_from_slice(&100000i32.to_le_bytes());
        bmp[22..26].copy_from_slice(&100000i32.to_le_bytes());
        bmp[28..30].copy_from_slice(&24u16.to_le_bytes());
        assert!(matches!(bmp::read_bmp(&bmp), Err(ImageError::Unsupported(_))));
    }

    #[test]
    fn grayscale_palette_ramp() {
        let pal = grayscale_palette();
        assert_eq!(pal[0..3], [0, 0, 0]);
        assert_eq!(pal[255 * 3..255 * 3 + 3], [255, 255, 255]);
        for i in 0..256usize {
            assert_eq!(pal[i * 3], i as u8);
            assert_eq!(pal[i * 3 + 1], i as u8);
            assert_eq!(pal[i * 3 + 2], i as u8);
            if i > 0 {
                assert!(pal[i * 3] > pal[(i - 1) * 3]);
            }
        }
    }
}
