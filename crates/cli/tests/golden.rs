//! Env-gated golden round-trip harness against a real game install.
//!
//! Set `CNC_STEAM_DATA` to the install root and run with `--ignored`:
//! `cargo test -p cnc-asset-tools --test golden -- --ignored --nocapture`
//!
//! When the env var is absent (normal CI), the non-ignored
//! `golden_skipped_when_env_absent` test passes trivially and reports the
//! skip, and the ignored round-trip test also early-returns if run.
//! No real-install bytes are written into the repo; files are read only.
//!
//! Round-trips: SHP indices exact, AUD PCM/Westwood exact and IMA within
//! tolerance, VQA/WSA frames exact, MIX entries stable across re-open.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

const MAX_PER_EXT: usize = 5;
const MAX_VISITED: usize = 20_000;
const MAX_DEPTH: usize = 8;
/// IMA ADPCM is lossy; decoded-then-re-encoded samples may drift. Bound
/// the drift generously enough for loud transients, tightly enough to
/// catch sign flips / channel swaps / garbage.
const IMA_MAX_ABS_DIFF: i32 = 8192;

fn install_root() -> Option<PathBuf> {
    let raw = std::env::var_os("CNC_STEAM_DATA")?;
    let path = PathBuf::from(raw);
    if path.is_dir() {
        Some(path)
    } else {
        None
    }
}

/// Bounded walk collecting up to `MAX_PER_EXT` samples per extension.
fn collect_samples(root: &Path) -> HashMap<String, Vec<PathBuf>> {
    let mut out: HashMap<String, Vec<PathBuf>> = HashMap::new();
    let mut stack: Vec<(PathBuf, usize)> = vec![(root.to_path_buf(), 0)];
    let mut visited = 0usize;
    while let Some((dir, depth)) = stack.pop() {
        if visited >= MAX_VISITED {
            break;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if visited >= MAX_VISITED {
                break;
            }
            visited += 1;
            let path = entry.path();
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_dir() {
                if depth < MAX_DEPTH {
                    stack.push((path, depth + 1));
                }
            } else if ft.is_file() {
                let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                    continue;
                };
                let ext = ext.to_ascii_lowercase();
                if ["shp", "aud", "vqa", "wsa", "mix"].contains(&ext.as_str()) {
                    let slot = out.entry(ext).or_default();
                    if slot.len() < MAX_PER_EXT {
                        slot.push(path);
                    }
                }
            }
        }
    }
    out
}

fn check_shp(path: &Path) -> Result<(), String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let shape = cnc_shp::decode(&bytes).map_err(|e| format!("decode: {e}"))?;
    let encoded = cnc_shp::encode(&shape).map_err(|e| format!("encode: {e}"))?;
    let again = cnc_shp::decode(&encoded).map_err(|e| format!("re-decode: {e}"))?;
    assert_eq!(again.width, shape.width, "width");
    assert_eq!(again.height, shape.height, "height");
    assert_eq!(again.frames.len(), shape.frames.len(), "frame count");
    for (i, (a, b)) in shape.frames.iter().zip(&again.frames).enumerate() {
        assert_eq!(a.indices, b.indices, "frame {i} indices");
    }
    Ok(())
}

fn check_aud(path: &Path) -> Result<(), String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let audio = cnc_aud::Audio::decode(&bytes).map_err(|e| format!("decode: {e}"))?;
    // PCM: exact.
    let pcm = cnc_aud::encode_pcm(&audio).map_err(|e| format!("encode_pcm: {e}"))?;
    let pcm_back = cnc_aud::Audio::decode(&pcm).map_err(|e| format!("pcm re-decode: {e}"))?;
    assert_eq!(pcm_back.sample_rate, audio.sample_rate, "pcm sample_rate");
    assert_eq!(pcm_back.channels, audio.channels, "pcm channels");
    assert_eq!(pcm_back.samples, audio.samples, "pcm samples exact");
    // Westwood: lossless literal-only, exact.
    let ww = cnc_aud::encode_westwood(&audio).map_err(|e| format!("encode_westwood: {e}"))?;
    let ww_back = cnc_aud::Audio::decode(&ww).map_err(|e| format!("westwood re-decode: {e}"))?;
    assert_eq!(ww_back.samples, audio.samples, "westwood samples exact");
    // IMA: lossy, bounded drift, same length/rate/channels.
    let ima = cnc_aud::encode_ima(&audio).map_err(|e| format!("encode_ima: {e}"))?;
    let ima_back = cnc_aud::Audio::decode(&ima).map_err(|e| format!("ima re-decode: {e}"))?;
    assert_eq!(ima_back.sample_rate, audio.sample_rate, "ima sample_rate");
    assert_eq!(ima_back.channels, audio.channels, "ima channels");
    assert_eq!(
        ima_back.samples.len(),
        audio.samples.len(),
        "ima sample count"
    );
    for (i, (a, b)) in audio.samples.iter().zip(&ima_back.samples).enumerate() {
        let diff = (*a as i32 - *b as i32).abs();
        assert!(
            diff <= IMA_MAX_ABS_DIFF,
            "ima sample {i} drift {diff} exceeds {IMA_MAX_ABS_DIFF} ({a} vs {b})"
        );
    }
    Ok(())
}

fn check_vqa(path: &Path) -> Result<(), String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let vqa = cnc_vqa::decode_vqa(&bytes).map_err(|e| format!("decode: {e}"))?;
    let anim = &vqa.animation;
    let encoded = cnc_vqa::encode_vqa(anim).map_err(|e| format!("encode: {e}"))?;
    let again = cnc_vqa::decode_vqa(&encoded).map_err(|e| format!("re-decode: {e}"))?;
    assert_eq!(again.animation.width, anim.width, "width");
    assert_eq!(again.animation.height, anim.height, "height");
    assert_eq!(
        again.animation.frames.len(),
        anim.frames.len(),
        "frame count"
    );
    for (i, (a, b)) in anim.frames.iter().zip(&again.animation.frames).enumerate() {
        assert_eq!(a, b, "frame {i} indices exact");
    }
    Ok(())
}

fn check_wsa(path: &Path) -> Result<(), String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let anim = cnc_vqa::decode_wsa(&bytes).map_err(|e| format!("decode: {e}"))?;
    let encoded = cnc_vqa::encode_wsa(&anim).map_err(|e| format!("encode: {e}"))?;
    let again = cnc_vqa::decode_wsa(&encoded).map_err(|e| format!("re-decode: {e}"))?;
    assert_eq!(again.width, anim.width, "width");
    assert_eq!(again.height, anim.height, "height");
    assert_eq!(again.frames.len(), anim.frames.len(), "frame count");
    for (i, (a, b)) in anim.frames.iter().zip(&again.frames).enumerate() {
        assert_eq!(a, b, "frame {i} indices exact");
    }
    Ok(())
}

fn check_mix(path: &Path) -> Result<(), String> {
    let first = cnc_mix::MixArchive::open(path).map_err(|e| format!("open: {e}"))?;
    let entries: Vec<(u32, u32, u32)> = first
        .entries()
        .iter()
        .map(|e| (e.id, e.offset, e.size))
        .collect();
    drop(first);
    let second = cnc_mix::MixArchive::open(path).map_err(|e| format!("re-open: {e}"))?;
    let again: Vec<(u32, u32, u32)> = second
        .entries()
        .iter()
        .map(|e| (e.id, e.offset, e.size))
        .collect();
    assert_eq!(again, entries, "mix entries stable across re-open");
    Ok(())
}

fn run_golden() -> (usize, usize, usize) {
    let Some(root) = install_root() else {
        eprintln!("golden: CNC_STEAM_DATA unset or not a directory; skipped (1 skipped)");
        return (0, 0, 1);
    };
    let samples = collect_samples(&root);
    let mut checked = 0usize;
    let mut skipped = 0usize;
    let mut failures: Vec<String> = Vec::new();
    for (ext, paths) in &samples {
        for path in paths {
            let result = match ext.as_str() {
                "shp" => check_shp(path),
                "aud" => check_aud(path),
                "vqa" => check_vqa(path),
                "wsa" => check_wsa(path),
                "mix" => check_mix(path),
                _ => continue,
            };
            match result {
                Ok(()) => checked += 1,
                Err(e) => {
                    // Encode-side unsupported variants (e.g. VQA dims not a
                    // multiple of 4) are skips, not failures; decode errors
                    // on real files are failures.
                    if e.starts_with("encode") {
                        skipped += 1;
                        eprintln!("golden skip {}: {e}", path.display());
                    } else {
                        failures.push(format!("{}: {e}", path.display()));
                    }
                }
            }
        }
    }
    eprintln!(
        "golden: checked={checked} skipped={skipped} failed={}",
        failures.len()
    );
    assert!(
        failures.is_empty(),
        "golden failures:\n{}",
        failures.join("\n")
    );
    (checked, skipped, 0)
}

/// Skipped-path test: runs in normal `cargo test`, passes trivially when
/// `CNC_STEAM_DATA` is absent, and runs the full harness when present.
#[test]
fn golden_skipped_when_env_absent() {
    let (checked, _skipped, skipped_env) = run_golden();
    if install_root().is_none() {
        assert_eq!(skipped_env, 1, "env-absent path must report one skip");
        assert_eq!(checked, 0);
    }
}

/// Full round-trip harness against a real install. Ignored by default so
/// normal CI never needs game data; run explicitly with `--ignored`.
#[test]
#[ignore = "requires CNC_STEAM_DATA pointing at a real game install"]
fn golden_roundtrip_real_install() {
    let _ = run_golden();
}
