#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    // First byte selects the hint so TGA/BMP/PCX branches all get coverage;
    // the hint only steers format detection, the bytes stay arbitrary.
    let hint = match data.first() {
        Some(b) if b % 3 == 0 => "fuzz.tga",
        Some(b) if b % 3 == 1 => "fuzz.bmp",
        _ => "fuzz.pcx",
    };
    let _ = cnc_imaging::load_image(data, hint);
});
