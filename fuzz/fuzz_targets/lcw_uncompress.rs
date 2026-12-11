#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    // Destination size from the first two bytes, capped so a hostile
    // length cannot force a giant allocation unrelated to decoder safety.
    let size = if data.len() >= 2 {
        let n = u16::from_le_bytes([data[0], data[1]]) as usize;
        n.min(1usize * 1024 * 1024)
    } else {
        1024
    };
    let mut dest = vec![0u8; size];
    let _ = cnc_lcw_decode::uncompress(data, &mut dest);
});
