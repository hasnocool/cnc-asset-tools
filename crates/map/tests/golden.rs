//! Env-gated golden harness against a real game install.
//!
//! Set `CNC_STEAM_DATA` to the install root and run with `--ignored`:
//! `cargo test -p cnc-map --test golden -- --ignored --nocapture`
//!
//! When the env var is absent (normal CI), the non-ignored
//! `golden_skipped_when_env_absent` test passes trivially and reports the
//! skip, and the ignored round-trip test also early-returns if run.
//! No real-install bytes are written into the repo; files are read only.
//!
//! Checks: the first RA `SC*.INI` with a `[MapPack]` section loads via
//! `cnc_map::load` with 16384 tiles, `crop_tiles` yields exactly
//! `Width * Height` cells for the `[Map]` rectangle, and
//! `encode_map_pack`/`decode_map_pack` round-trips the real planes.

use std::path::{Path, PathBuf};

const MAX_VISITED: usize = 20_000;
const MAX_DEPTH: usize = 8;
const EXPECTED_TILES: usize = 16_384;

fn install_root() -> Option<PathBuf> {
    let raw = std::env::var_os("CNC_STEAM_DATA")?;
    let path = PathBuf::from(raw);
    if path.is_dir() {
        Some(path)
    } else {
        None
    }
}

/// Bounded walk collecting `SC*.INI` files (case-insensitive) in walk
/// order: depth <= `MAX_DEPTH`, at most `MAX_VISITED` entries visited.
fn collect_sc_ini(root: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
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
            } else if ft.is_file() && is_sc_ini(&path) {
                out.push(path);
            }
        }
    }
    out
}

fn is_sc_ini(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let upper = name.to_ascii_uppercase();
    upper.starts_with("SC") && upper.ends_with(".INI")
}

fn is_ra_path(path: &Path) -> bool {
    path.to_string_lossy()
        .to_ascii_uppercase()
        .contains("RED_ALERT")
}

fn check_map(path: &Path) -> Result<(), String> {
    let loaded = cnc_map::load(path).map_err(|e| format!("load {}: {e}", path.display()))?;
    let pack = loaded
        .map_pack
        .as_ref()
        .ok_or_else(|| format!("{}: no MapPack", path.display()))?;
    if pack.tiles.len() != EXPECTED_TILES {
        return Err(format!(
            "{}: {} tiles, expected {EXPECTED_TILES}",
            path.display(),
            pack.tiles.len()
        ));
    }

    let info = &loaded.map.info;
    let cropped = cnc_map::crop_tiles(pack, info)
        .map_err(|e| format!("crop_tiles {}: {e}", path.display()))?;
    let expected = (info.width as usize) * (info.height as usize);
    if cropped.len() != expected {
        return Err(format!(
            "{}: crop_tiles yielded {} cells, expected {expected} ({}x{})",
            path.display(),
            cropped.len(),
            info.width,
            info.height
        ));
    }

    let encoded = cnc_map::encode_map_pack(&pack.tiles, &pack.extra)
        .map_err(|e| format!("encode_map_pack {}: {e}", path.display()))?;
    let decoded = cnc_map::decode_map_pack(&encoded)
        .map_err(|e| format!("decode_map_pack {}: {e}", path.display()))?;
    if decoded != *pack {
        return Err(format!(
            "{}: MapPack round-trip mismatch (tiles {} vs {}, extra {} vs {})",
            path.display(),
            decoded.tiles.len(),
            pack.tiles.len(),
            decoded.extra.len(),
            pack.extra.len()
        ));
    }
    Ok(())
}

fn run_golden() -> (usize, usize, usize) {
    let Some(root) = install_root() else {
        eprintln!("golden: CNC_STEAM_DATA unset or not a directory; skipped (1 skipped)");
        return (0, 0, 1);
    };
    let candidates = collect_sc_ini(&root);
    // RA scenarios first (path mentions RED_ALERT), then any other
    // SC*.INI; walk order preserved within each group. The first
    // candidate that loads with a MapPack is the subject.
    let mut ordered: Vec<&PathBuf> = candidates.iter().filter(|p| is_ra_path(p)).collect();
    ordered.extend(candidates.iter().filter(|p| !is_ra_path(p)));

    let mut checked = 0usize;
    let mut failures: Vec<String> = Vec::new();
    let mut found = false;
    for path in ordered {
        match check_map(path) {
            Ok(()) => {
                checked += 1;
                found = true;
                eprintln!("golden ok {}: MapPack round-trip", path.display());
                break;
            }
            Err(e) => {
                if e.contains("no MapPack") {
                    continue;
                }
                failures.push(e);
            }
        }
    }
    if !found && failures.is_empty() {
        failures.push(format!(
            "no SC*.INI with MapPack found among {} candidates under {}",
            candidates.len(),
            root.display()
        ));
    }

    eprintln!(
        "golden: checked={checked} skipped=0 failed={}",
        failures.len()
    );
    assert!(
        failures.is_empty(),
        "golden failures:\n{}",
        failures.join("\n")
    );
    (checked, 0, 0)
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

/// Full harness against a real install. Ignored by default so normal CI
/// never needs game data; run explicitly with `--ignored`.
#[test]
#[ignore = "requires CNC_STEAM_DATA pointing at a real game install"]
fn golden_roundtrip_real_install() {
    let _ = run_golden();
}
