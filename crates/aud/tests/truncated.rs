//! Truncated-header smoke: short inputs error, never panic.

use cnc_aud::{AudError, Audio};

fn minimal_aud() -> Vec<u8> {
    // PCM codec 0, mono 16-bit, one chunk with two samples (1, 2).
    let payload: [u8; 4] = [1, 0, 2, 0];
    let chunk_len = 8 + payload.len();
    let mut b = Vec::new();
    b.extend_from_slice(&22050u16.to_le_bytes());
    b.extend_from_slice(&(chunk_len as i32).to_le_bytes());
    b.extend_from_slice(&4i32.to_le_bytes());
    b.push(0x02); // 16-bit, mono
    b.push(0); // codec PCM
    b.extend_from_slice(&(payload.len() as u16).to_le_bytes());
    b.extend_from_slice(&4u16.to_le_bytes());
    b.extend_from_slice(&0xDEAFu32.to_le_bytes());
    b.extend_from_slice(&payload);
    b
}

#[test]
fn aud_every_prefix_never_panics() {
    let full = minimal_aud();
    let audio = Audio::decode(&full).expect("minimal AUD decodes");
    assert_eq!(audio.samples, vec![1, 2]);
    for len in 0..full.len() {
        let _ = Audio::decode(&full[..len]);
    }
    for len in 0..12 {
        assert!(
            matches!(Audio::decode(&full[..len]), Err(AudError::Truncated)),
            "prefix {len}"
        );
    }
    // Header intact but chunk truncated.
    assert!(Audio::decode(&full[..16]).is_err());
    assert!(Audio::decode(&full[..20]).is_err());
}
