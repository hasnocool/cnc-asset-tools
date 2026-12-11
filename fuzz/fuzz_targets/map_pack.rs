#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = cnc_map::decode_segmented_lcw(data);
    // Base64 pack strings: only valid UTF-8 reaches the pack decoders
    // (ok-guard, no lossy replacement chars masking malformed input).
    if let Ok(text) = std::str::from_utf8(data) {
        let _ = cnc_map::decode_map_pack(text);
        let _ = cnc_map::decode_overlay_pack(text);
    }
});
