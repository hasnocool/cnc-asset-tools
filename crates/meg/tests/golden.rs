//! Env-gated golden harness against a real game install.
//!
//! Set `CNC_STEAM_DATA` to the install root and run with `--ignored`:
//! `cargo test -p cnc-meg --test golden -- --ignored --nocapture`
//!
//! When the env var is absent (normal CI), the non-ignored
//! `golden_skipped_when_env_absent` test passes trivially and reports the
//! skip, and the ignored round-trip test also early-returns if run.
//! No real-install bytes are written into the repo; files are read only.
//!
//! Checks: `MAPS.MEG` opens with at least one entry, its
//! `MOBIUS_BASE_MAP.TED` entry decodes via `decode_ch` to chunk sizes
//! `[57, 1954686, 8, 376, 8]` and `parse_ted` yields 20 planes, all
//! 311x311. `MODELS.MEG`, when present, contains an entry decoding to a
//! single 629-byte chunk.

use std::path::{Path, PathBuf};

const MAX_VISITED: usize = 20_000;
const MAX_DEPTH: usize = 8;
const EXPECTED_TED_CHUNK_SIZES: [usize; 5] = [57, 1_954_686, 8, 376, 8];
const EXPECTED_TED_PLANES: usize = 20;
const EXPECTED_TED_PLANE_DIM: u32 = 311;
const EXPECTED_MODELS_CHUNK_LEN: usize = 629;

fn install_root() -> Option<PathBuf> {
    let raw = std::env::var_os("CNC_STEAM_DATA")?;
    let path = PathBuf::from(raw);
    if path.is_dir() {
        Some(path)
    } else {
        None
    }
}

/// Bounded walk under `root` (depth <= `MAX_DEPTH`, at most
/// `MAX_VISITED` entries visited) for a file named `filename`
/// (ASCII case-insensitive).
fn find_named(root: &Path, filename: &str) -> Option<PathBuf> {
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
            } else if ft.is_file()
                && path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case(filename))
            {
                return Some(path);
            }
        }
    }
    None
}

/// Search under `$CNC_STEAM_DATA/Data` first, falling back to the
/// install root when there is no `Data` directory.
fn find_in_data(root: &Path, filename: &str) -> Option<PathBuf> {
    let data = root.join("Data");
    let start = if data.is_dir() { &data } else { root };
    find_named(start, filename)
}

fn check_maps(path: &Path) -> Result<(), String> {
    let archive =
        cnc_meg::MegArchive::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
    if archive.entries().is_empty() {
        return Err(format!("{}: no entries", path.display()));
    }
    let entry = archive
        .entries()
        .iter()
        .find(|e| e.name.to_ascii_uppercase().ends_with("MOBIUS_BASE_MAP.TED"))
        .ok_or_else(|| {
            format!(
                "{}: no MOBIUS_BASE_MAP.TED entry among {} entries",
                path.display(),
                archive.entries().len()
            )
        })?;
    let blob = archive
        .read(&entry.name)
        .ok_or_else(|| format!("{}: entry {} unreadable", path.display(), entry.name))?;

    let chunks = cnc_meg::decode_ch(blob).map_err(|e| format!("decode_ch {}: {e}", entry.name))?;
    let sizes: Vec<usize> = chunks.iter().map(Vec::len).collect();
    if sizes != EXPECTED_TED_CHUNK_SIZES {
        return Err(format!(
            "decode_ch {}: chunk sizes {sizes:?}, expected {EXPECTED_TED_CHUNK_SIZES:?}",
            entry.name
        ));
    }

    let ted = cnc_meg::parse_ted(blob).map_err(|e| format!("parse_ted {}: {e}", entry.name))?;
    if ted.planes.len() != EXPECTED_TED_PLANES {
        return Err(format!(
            "parse_ted {}: {} planes, expected {EXPECTED_TED_PLANES}",
            entry.name,
            ted.planes.len()
        ));
    }
    for (i, plane) in ted.planes.iter().enumerate() {
        if plane.width != EXPECTED_TED_PLANE_DIM || plane.height != EXPECTED_TED_PLANE_DIM {
            return Err(format!(
                "parse_ted {}: plane {i} is {}x{}, expected {EXPECTED_TED_PLANE_DIM}x{EXPECTED_TED_PLANE_DIM}",
                entry.name, plane.width, plane.height
            ));
        }
    }
    Ok(())
}

fn check_models(path: &Path) -> Result<(), String> {
    let archive =
        cnc_meg::MegArchive::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
    if archive.entries().is_empty() {
        return Err(format!("{}: no entries", path.display()));
    }
    for entry in archive.entries() {
        let Some(blob) = archive.read(&entry.name) else {
            continue;
        };
        if let Ok(chunks) = cnc_meg::decode_ch(blob) {
            if chunks.len() == 1 && chunks[0].len() == EXPECTED_MODELS_CHUNK_LEN {
                return Ok(());
            }
        }
    }
    Err(format!(
        "{}: no entry decodes to a single {EXPECTED_MODELS_CHUNK_LEN}-byte chunk among {} entries",
        path.display(),
        archive.entries().len()
    ))
}

fn run_golden() -> (usize, usize, usize) {
    let Some(root) = install_root() else {
        eprintln!("golden: CNC_STEAM_DATA unset or not a directory; skipped (1 skipped)");
        return (0, 0, 1);
    };
    let mut checked = 0usize;
    let mut skipped = 0usize;
    let mut failures: Vec<String> = Vec::new();

    match find_in_data(&root, "MAPS.MEG") {
        Some(path) => match check_maps(&path) {
            Ok(()) => {
                checked += 1;
                eprintln!("golden ok {}: MAPS.MEG MOBIUS_BASE_MAP.TED", path.display());
            }
            Err(e) => failures.push(e),
        },
        None => failures.push("MAPS.MEG not found under CNC_STEAM_DATA/Data".to_string()),
    }

    match find_in_data(&root, "MODELS.MEG") {
        Some(path) => match check_models(&path) {
            Ok(()) => {
                checked += 1;
                eprintln!("golden ok {}: MODELS.MEG single chunk", path.display());
            }
            Err(e) => failures.push(e),
        },
        None => {
            skipped += 1;
            eprintln!("golden skip: MODELS.MEG not found under CNC_STEAM_DATA/Data");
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

/// Full harness against a real install. Ignored by default so normal CI
/// never needs game data; run explicitly with `--ignored`.
#[test]
#[ignore = "requires CNC_STEAM_DATA pointing at a real game install"]
fn golden_roundtrip_real_install() {
    let _ = run_golden();
}
