//! Truncated-header smoke: short inputs error, never panic.

use cnc_mix::{create, MixArchive};
use std::path::PathBuf;

fn temp_path(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join("cnc-mix-truncated-tests");
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

#[test]
fn mix_every_prefix_never_panics() {
    let path = temp_path("full.mix");
    create(&path, &[("A.TXT".to_string(), b"hello".to_vec())]).unwrap();
    let full = std::fs::read(&path).unwrap();
    assert!(MixArchive::open(&path).is_ok());
    for len in 0..full.len() {
        let p = temp_path("prefix.mix");
        std::fs::write(&p, &full[..len]).unwrap();
        let _ = MixArchive::open(&p);
    }
    // Header + index truncation (6 + 12) is rejected.
    for len in 0..18 {
        let p = temp_path("prefix.mix");
        std::fs::write(&p, &full[..len]).unwrap();
        assert!(MixArchive::open(&p).is_err(), "prefix {len}");
    }
}

#[test]
fn mix_newer_header_prefixes_error() {
    // Newer header: zero word, flags 0, count 1, size 0 — truncated index.
    let mut b = Vec::new();
    b.extend_from_slice(&0u16.to_le_bytes());
    b.extend_from_slice(&0u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&0u32.to_le_bytes());
    for len in 0..b.len() {
        let p = temp_path("newer-prefix.mix");
        std::fs::write(&p, &b[..len]).unwrap();
        assert!(MixArchive::open(&p).is_err(), "prefix {len}");
    }
}
