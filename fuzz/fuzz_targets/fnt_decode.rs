#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(font) = cnc_fnt::decode_fnt(data) {
        let _img = cnc_fnt::preview_image(&font);
    }
});
