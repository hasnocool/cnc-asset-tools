//! Truncated-header smoke: short inputs error, never panic.

use cnc_shp::{decode, ShpError};

fn minimal_shp() -> Vec<u8> {
    // 1 frame, 2x2, LCW literals [1,2,3,4] + end marker (see lib tests).
    let mut b = Vec::new();
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&0u16.to_le_bytes());
    b.extend_from_slice(&0u16.to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&0u16.to_le_bytes());
    b.extend_from_slice(&0u16.to_le_bytes());
    let data_off = 14 + 3 * 8;
    b.extend_from_slice(&((0x80u32 << 24) | data_off as u32).to_le_bytes());
    b.extend_from_slice(&0u32.to_le_bytes());
    b.extend_from_slice(&3u32.to_le_bytes());
    b.extend_from_slice(&0u32.to_le_bytes());
    b.extend_from_slice(&0u32.to_le_bytes());
    b.extend_from_slice(&0u32.to_le_bytes());
    b.extend_from_slice(&[0x84, 1, 2, 3, 4, 0x80]);
    b
}

#[test]
fn shp_every_prefix_never_panics() {
    let full = minimal_shp();
    let shape = decode(&full).expect("minimal SHP decodes");
    assert_eq!(shape.frame_count(), 1);
    for len in 0..full.len() {
        let _ = decode(&full[..len]);
    }
    // Header (14) + entry table (3*8) truncation is rejected.
    for len in 0..14 + 24 {
        assert!(
            matches!(decode(&full[..len]), Err(ShpError::Truncated)),
            "prefix {len}"
        );
    }
}
