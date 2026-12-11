//! Truncated-header smoke: short inputs error, never panic.

use cnc_vqa::{decode_vqa, decode_wsa};

#[test]
fn vqa_short_inputs_error() {
    for len in 0..12 {
        let bytes = vec![0u8; len];
        assert!(decode_vqa(&bytes).is_err(), "vqa prefix {len}");
        assert!(decode_wsa(&bytes).is_err(), "wsa prefix {len}");
    }
    assert!(decode_vqa(b"FORM").is_err());
    assert!(decode_vqa(b"FORM\x00\x00\x00\x08WVQA").is_err());
    assert!(decode_wsa(b"FORM\x00\x00\x00\x08WVQA").is_err());
}
