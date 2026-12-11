//! Malformed-input corpus: every prefix of a minimal valid BMP/PCX/TGA
//! must error or decode, never panic.

use cnc_imaging::{bmp, pcx, tga};

fn minimal_bmp() -> Vec<u8> {
    // 2x2, 24-bit BI_RGB, bottom-up. Row stride 8 (6 data + 2 pad).
    let mut b = Vec::new();
    b.extend_from_slice(b"BM");
    b.extend_from_slice(&70u32.to_le_bytes()); // file size
    b.extend_from_slice(&0u32.to_le_bytes());
    b.extend_from_slice(&54u32.to_le_bytes()); // data offset
    b.extend_from_slice(&40u32.to_le_bytes()); // DIB size
    b.extend_from_slice(&2i32.to_le_bytes());
    b.extend_from_slice(&2i32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&24u16.to_le_bytes());
    b.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    b.extend_from_slice(&16u32.to_le_bytes()); // image size
    b.extend_from_slice(&[0u8; 16]);
    // Two bottom-up BGR rows.
    b.extend_from_slice(&[30, 20, 10, 60, 50, 40, 0, 0]);
    b.extend_from_slice(&[90, 80, 70, 120, 110, 100, 0, 0]);
    b
}

fn minimal_pcx() -> Vec<u8> {
    // 2x1, 8-bit paletted, 1 plane, bytes_per_line 2, literal RLE data.
    let mut b = vec![0u8; 128];
    b[0] = 0x0A;
    b[2] = 1; // RLE
    b[3] = 8; // bpp
    b[8..10].copy_from_slice(&1u16.to_le_bytes()); // xmax -> width 2
    b[10..12].copy_from_slice(&0u16.to_le_bytes()); // ymax -> height 1
    b[65] = 1; // nplanes
    b[66..68].copy_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&[1, 2]);
    b
}

fn minimal_tga() -> Vec<u8> {
    // 2x1, type 2 true-color, 24-bit BGR, top origin.
    let mut b = vec![0u8; 18];
    b[2] = 2;
    b[12..14].copy_from_slice(&2u16.to_le_bytes());
    b[14..16].copy_from_slice(&1u16.to_le_bytes());
    b[16] = 24;
    b[17] = 0x20;
    b.extend_from_slice(&[30, 20, 10, 60, 50, 40]);
    b
}

#[test]
fn bmp_every_prefix_never_panics() {
    let full = minimal_bmp();
    let img = bmp::read_bmp(&full).expect("minimal BMP decodes");
    assert_eq!((img.width, img.height), (2, 2));
    for len in 0..full.len() {
        let _ = bmp::read_bmp(&full[..len]);
    }
    for len in 0..30 {
        assert!(bmp::read_bmp(&full[..len]).is_err(), "BMP prefix {len}");
    }
}

#[test]
fn pcx_every_prefix_never_panics() {
    let full = minimal_pcx();
    let (img, _) = pcx::decode(&full).expect("minimal PCX decodes");
    assert_eq!((img.width, img.height), (2, 1));
    for len in 0..full.len() {
        let _ = pcx::decode(&full[..len]);
    }
    for len in 0..128 {
        assert!(pcx::decode(&full[..len]).is_err(), "PCX prefix {len}");
    }
}

#[test]
fn tga_every_prefix_never_panics() {
    let full = minimal_tga();
    let img = tga::read(&full).expect("minimal TGA decodes");
    assert_eq!((img.width, img.height), (2, 1));
    for len in 0..full.len() {
        let _ = tga::read(&full[..len]);
    }
    for len in 0..full.len() {
        assert!(tga::read(&full[..len]).is_err(), "TGA prefix {len}");
    }
}
