#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(archive) = cnc_mix::MixArchive::from_data(data.to_vec()) {
        for entry in archive.entries() {
            let _ = archive.read(entry.id);
        }
    }
});
