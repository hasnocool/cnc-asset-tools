#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = cnc_meg::parse_ted(data);
    // CH-prefixed variant: reaches chunk/TED structural paths without
    // relying on the fuzzer discovering the two-byte magic.
    if !data.starts_with(b"CH") {
        let mut prefixed = Vec::with_capacity(data.len() + 2);
        prefixed.extend_from_slice(b"CH");
        prefixed.extend_from_slice(data);
        let _ = cnc_meg::parse_ted(&prefixed);
    }
});
