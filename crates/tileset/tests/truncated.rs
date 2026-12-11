//! Truncated-input and minimal-decode smoke tests.

use cnc_tileset::{decode, looks_like, TilesetError};

fn ra_fixture() -> Vec<u8> {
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
fn tileset_every_prefix_never_panics() {
    let full = ra_fixture();
    for len in 0..full.len() {
        let _ = decode(&full[..len]);
        let _ = looks_like(&full[..len]);
    }
    for len in 0..32 {
        assert!(
            matches!(decode(&full[..len]), Err(TilesetError::Truncated)),
            "prefix {len}"
        );
    }
    for len in 0..full.len() {
        assert!(decode(&full[..len]).is_err(), "prefix {len}");
    }
}

#[test]
fn tileset_minimal_decode_and_render() {
    let full = ra_fixture();
    assert!(looks_like(&full));
    let ts = decode(&full).expect("minimal RA tileset decodes");
    assert!(ts.red_alert);
    assert_eq!(ts.images.len(), 2);
    let pal = [0u8; 768];
    let img = ts.render(&pal).expect("renders map");
    assert_eq!((img.width, img.height), (4, 2));
}
