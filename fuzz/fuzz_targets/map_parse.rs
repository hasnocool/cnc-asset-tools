#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    // INI path: only valid UTF-8 reaches parse_ini (ok-guard, no lossy
    // replacement chars masking malformed-line handling).
    if let Ok(text) = std::str::from_utf8(data) {
        if let Ok(map) = cnc_map::parse_ini(text) {
            let _ = cnc_map::parse_bin(data, map.info.width, map.info.height);
            let _ = cnc_map::parse_bin_cropped(data, &map.info);
            for section in &map.sections {
                for entry in &section.entries {
                    let _ = cnc_map::decode_pack(&entry.value);
                }
            }
        }
    }
    // BIN path: dimensions derived from the first four bytes, clamped to
    // a sane range so parse_bin's exact-size check is the gate.
    if data.len() >= 4 {
        let width = u32::from(u16::from_le_bytes([data[0], data[1]])) % 128 + 1;
        let height = u32::from(u16::from_le_bytes([data[2], data[3]])) % 128 + 1;
        let _ = cnc_map::parse_bin(data, width, height);
    }
    // Square-grid path: when the byte count is exactly 2*n*n, the natural
    // n x n dimensions exercise the success branch.
    if data.len() >= 2 && data.len() % 2 == 0 {
        let cells = data.len() / 2;
        let n = (cells as f64).sqrt() as usize;
        if n > 0 && n * n == cells {
            let _ = cnc_map::parse_bin(data, n as u32, n as u32);
        }
    }
});
