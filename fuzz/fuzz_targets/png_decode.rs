#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = cnc_imaging::load_image(data, "fuzz.png");
});
