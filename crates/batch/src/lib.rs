//! `cnc-batch` — shared recursive batch conversion core.
//!
//! Used by both `cncassets batch` (crates/cli) and `cncconvert`
//! (crates/convert). Walks an input directory recursively (canonicalized
//! visited set, at most [`MAX_BATCH_FILES`] files), mirrors relative paths
//! under the output directory (which must not be inside the input
//! directory), and converts per file: AUD to WAV, SHP/VQA/WSA to frame
//! PNGs in a stem directory, PCX/TGA/BMP to PNG, MIX to extracted entries
//! in a stem directory. Other kinds fail per file. Per-file ok/fail lines
//! print as processing continues; failures do not stop the batch.
//!
//! Per-binary divergence preserved via [`Options`]:
//! - `prefix`: per-file failure line prefix. cncassets passes
//!   `"cncassets: batch"`, cncconvert passes `"cncconvert"`. The same
//!   prefix selects the `"batch: "` label on cncassets top-level errors
//!   (output-inside-input, too-many-files); cncconvert has no label.
//! - `force`: only affects MIX extraction (existing regular MIX outputs
//!   and the stem directory may be overwritten). A symlink output is
//!   refused even with force; force never follows a symlink. cncassets
//!   batch exposes no `--force` flag and passes `false`; cncconvert
//!   passes its `--force` flag.
//! - `palette` / `audio` / `mux`: VQA/WSA options mirroring cncassets'
//!   standalone `vqa decode` / `wsa decode` commands. Neither binary's
//!   batch command currently exposes flags for them, so both pass the
//!   defaults (`None` / `false` / `None`): embedded palette wins, else
//!   grayscale ramp; no audio extraction; no mux. When set, `palette`
//!   is used only when the file embeds no palette, `audio` writes
//!   `audio.wav` into the VQA frame directory, and `mux` is a directory
//!   under which each VQA is muxed to `<rel-stem>.mp4` via ffmpeg.
//!   SHP frames always use the grayscale ramp in batch, as both
//!   binaries did before this crate existed.
//! - `progress`: stderr frame-progress lines every 50 frames for
//!   VQA/WSA clips of at least 50 frames. Both binaries pass `true`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub const MAX_BATCH_FILES: usize = 10_000;

/// Options for [`run_batch`] / [`batch_one`]. See crate docs for the
/// per-binary divergence each field preserves.
#[derive(Debug, Clone)]
pub struct Options {
    /// MIX extraction only: allow overwriting existing regular outputs.
    pub force: bool,
    /// Palette file for VQA/WSA files with no embedded palette.
    pub palette: Option<PathBuf>,
    /// VQA only: also write the audio stream to `audio.wav` in the
    /// frame directory.
    pub audio: bool,
    /// VQA only: mux directory; each VQA also produces
    /// `<mux>/<rel-stem>.mp4` via ffmpeg.
    pub mux: Option<PathBuf>,
    /// Print `frame {i}/{total}` to stderr every 50 frames.
    pub progress: bool,
    /// Per-file failure line prefix, e.g. `"cncassets: batch"` or
    /// `"cncconvert"`.
    pub prefix: &'static str,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            force: false,
            palette: None,
            audio: false,
            mux: None,
            progress: true,
            prefix: "cncconvert",
        }
    }
}

/// Outcome counts from [`run_batch`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Summary {
    pub ok: usize,
    pub failed: usize,
}

/// File kind sniffer for batch dispatch. Identical logic to the copies
/// formerly in cncassets and cncconvert; cncassets `inspect` keeps its
/// own copy.
#[derive(Debug, PartialEq, Eq)]
pub enum Kind {
    Mix,
    Shp,
    Vqa,
    Wsa,
    Aud,
    Pcx,
    Tga,
    Bmp,
    Pal,
    Fnt,
    Tileset,
    Unknown,
}

pub fn sniff(bytes: &[u8], hint_name: &str) -> Kind {
    let hint = hint_name
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    // Local-only kinds that cnc_deps::detect_kind collapses into Image
    // (BMP magic first, as in cncassets; tileset and FNT keep distinct labels).
    if bytes.len() >= 2 && &bytes[0..2] == b"BM" {
        return Kind::Bmp;
    }
    if cnc_tileset::looks_like(bytes) {
        return Kind::Tileset;
    }
    if bytes.len() >= 20
        && bytes[2..4] == [0x00, 0x05]
        && bytes[4..6] == [0x0E, 0x00]
        && bytes[6..8] == [0x14, 0x00]
        && bytes[14..16] == [0x12, 0x10]
    {
        return Kind::Fnt;
    }
    match cnc_deps::detect_kind(hint_name, bytes) {
        cnc_deps::NodeKind::Archive => Kind::Mix,
        cnc_deps::NodeKind::Shape => Kind::Shp,
        cnc_deps::NodeKind::Audio => Kind::Aud,
        cnc_deps::NodeKind::Palette => Kind::Pal,
        cnc_deps::NodeKind::Video => {
            // NodeKind::Video collapses VQA/WSA: FORM/VQHD magic wins,
            // then the extension hint, else WSA (structural table).
            if (bytes.len() >= 12 && &bytes[0..4] == b"FORM" && &bytes[8..12] == b"WVQA")
                || bytes.starts_with(b"VQHD")
                || hint == "vqa"
            {
                Kind::Vqa
            } else {
                Kind::Wsa
            }
        }
        cnc_deps::NodeKind::Image => {
            // NodeKind::Image collapses PCX/TGA/BMP (FNT/tileset above):
            // magic wins, then the extension hint.
            if bytes.len() >= 128
                && bytes[0] == 0x0A
                && matches!(bytes[1], 0 | 2 | 3 | 4 | 5)
                && matches!(bytes[2], 0 | 1)
            {
                Kind::Pcx
            } else if bytes.len() >= 18 && &bytes[bytes.len() - 18..] == b"TRUEVISION-XFILE.\0" {
                Kind::Tga
            } else {
                match hint.as_str() {
                    "tga" => Kind::Tga,
                    "bmp" => Kind::Bmp,
                    _ => Kind::Pcx,
                }
            }
        }
        // deps reports Palette only for exactly 768 bytes; cncassets has
        // always accepted any whole number of palette triplets.
        cnc_deps::NodeKind::Entry
        | cnc_deps::NodeKind::Other
        | cnc_deps::NodeKind::IniSection
        | cnc_deps::NodeKind::IniKey => {
            if !bytes.is_empty() && bytes.len() % 768 == 0 {
                Kind::Pal
            } else {
                Kind::Unknown
            }
        }
    }
}

fn read_file(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("cannot read {path}: {e}"))
}

/// Recursively collect files under `root`, sorted. Directory cycles
/// (e.g. symlinked ancestors) are cut by a canonicalized visited set.
pub fn collect_files_recursive(root: &Path) -> Result<Vec<PathBuf>, String> {
    collect_files_recursive_with_limit(root, MAX_BATCH_FILES)
}

fn collect_files_recursive_with_limit(root: &Path, limit: usize) -> Result<Vec<PathBuf>, String> {
    fn walk(
        dir: &Path,
        visited: &mut HashSet<PathBuf>,
        out: &mut Vec<PathBuf>,
        limit: usize,
    ) -> Result<(), String> {
        let key = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
        if !visited.insert(key) {
            return Ok(());
        }
        let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
            .map_err(|e| format!("{}: {e}", dir.display()))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("{}: {e}", dir.display()))?
            .into_iter()
            .map(|e| e.path())
            .collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                walk(&path, visited, out, limit)?;
            } else if path.is_file() {
                out.push(path);
                if out.len() > limit {
                    return Err(format!("too many files ({} > {limit})", out.len()));
                }
            }
        }
        Ok(())
    }
    let mut visited = HashSet::new();
    let mut out = Vec::new();
    walk(root, &mut visited, &mut out, limit)?;
    out.sort();
    Ok(out)
}

fn stem_path(path: &Path) -> PathBuf {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("out");
    match path.parent() {
        Some(parent) => parent.join(stem),
        None => PathBuf::from(stem),
    }
}

/// Claim an output path. `force` bypasses the exists check only; a
/// symlink is refused even with force, and an in-batch collision is
/// always refused. Uses `symlink_metadata` so dangling symlinks are
/// seen (and refused) rather than followed.
pub fn claim_output(
    claimed: &mut HashSet<PathBuf>,
    path: &Path,
    force: bool,
) -> Result<(), String> {
    if claimed.contains(path) {
        return Err(format!("output collision at {}", path.display()));
    }
    match std::fs::symlink_metadata(path) {
        Ok(md) if md.file_type().is_symlink() => {
            return Err(format!("output is a symlink: {}", path.display()));
        }
        Ok(_) if !force => {
            return Err(format!("output already exists: {}", path.display()));
        }
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("{}: {e}", path.display())),
    }
    claimed.insert(path.to_path_buf());
    Ok(())
}

fn create_new_empty(path: &Path) -> Result<(), String> {
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map(|_| ())
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write as _;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    f.write_all(bytes)
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn write_overwrite(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write as _;
    match std::fs::symlink_metadata(path) {
        Ok(md) if md.file_type().is_symlink() => {
            return Err(format!("output is a symlink: {}", path.display()));
        }
        Ok(md) if md.is_dir() => {
            return Err(format!("output is a directory: {}", path.display()));
        }
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("{}: {e}", path.display())),
    }
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    f.write_all(bytes)
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn ensure_parent(path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
    }
    Ok(())
}

fn load_palette(path: &Path) -> Result<[u8; 768], String> {
    cnc_imaging::read_pal(path).map_err(|e| format!("palette {}: {e}", path.display()))
}

fn decode_vqa_to_dir(
    file: &str,
    bytes: &[u8],
    outdir: &Path,
    rel: &Path,
    opts: &Options,
    claimed: &mut HashSet<PathBuf>,
) -> Result<(), String> {
    let vqa = cnc_vqa::decode_vqa(bytes).map_err(|e| format!("{file}: {e}"))?;
    let anim = &vqa.animation;
    let palette: [u8; 768] = match (anim.palette, opts.palette.as_deref()) {
        (Some(p), _) => p,
        (None, Some(p)) => load_palette(p)?,
        (None, None) => {
            eprintln!("note: no palette embedded and none given; using grayscale ramp");
            cnc_imaging::grayscale_palette()
        }
    };
    std::fs::create_dir_all(outdir).map_err(|e| format!("{}: {e}", outdir.display()))?;
    let total = anim.frames.len();
    for (i, f) in anim.frames.iter().enumerate() {
        let frame_pal = anim.frame_palette(i, Some(palette)).unwrap_or(palette);
        let img = cnc_imaging::Image::from_indices(anim.width, anim.height, f, &frame_pal, None);
        let dest = outdir.join(format!("{:04}.png", i));
        claim_output(claimed, &dest, false)?;
        create_new_empty(&dest)?;
        if let Err(e) = img.save(&dest) {
            let _ = std::fs::remove_file(&dest);
            return Err(format!("{}: {e}", dest.display()));
        }
        if opts.progress && total >= 50 && (i + 1) % 50 == 0 {
            eprintln!("frame {}/{total}", i + 1);
        }
    }
    println!(
        "{file}: {} frames written to {}",
        anim.frames.len(),
        outdir.display()
    );

    let mut mux_audio: Option<PathBuf> = None;
    if opts.audio {
        match &vqa.audio {
            Some(a) => {
                let audio = cnc_aud::Audio::new(a.sample_rate, a.channels, a.samples.clone());
                let dest = outdir.join("audio.wav");
                claim_output(claimed, &dest, false)?;
                create_new_empty(&dest)?;
                if let Err(e) = cnc_aud::write_wav(&dest, &audio) {
                    let _ = std::fs::remove_file(&dest);
                    return Err(format!("{}: {e}", dest.display()));
                }
                println!("audio -> {}", dest.display());
                mux_audio = Some(dest);
            }
            None => return Err(format!("{file}: no audio stream")),
        }
    }
    if let Some(mux_dir) = &opts.mux {
        if mux_audio.is_none() {
            if let Some(a) = &vqa.audio {
                let p = outdir.join("audio.wav");
                let audio = cnc_aud::Audio::new(a.sample_rate, a.channels, a.samples.clone());
                claim_output(claimed, &p, false)?;
                create_new_empty(&p)?;
                if let Err(e) = cnc_aud::write_wav(&p, &audio) {
                    let _ = std::fs::remove_file(&p);
                    return Err(format!("{}: {e}", p.display()));
                }
                mux_audio = Some(p);
            }
        }
        let dest = stem_path(&mux_dir.join(rel)).with_extension("mp4");
        claim_output(claimed, &dest, false)?;
        mux_vqa(outdir, anim.fps, mux_audio.as_deref(), &dest)?;
        println!("mux -> {}", dest.display());
    }
    Ok(())
}

/// ffmpeg binary for mux: CNC_FFMPEG env var overrides, else `ffmpeg` on PATH.
fn ffmpeg_bin() -> String {
    match std::env::var("CNC_FFMPEG") {
        Ok(v) if !v.trim().is_empty() => v,
        _ => "ffmpeg".to_string(),
    }
}

fn format_fps(fps: f64) -> String {
    let fps = if fps > 0.0 { fps } else { 15.0 };
    if fps.fract() == 0.0 {
        format!("{}", fps as i64)
    } else {
        let s = format!("{fps:.3}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

fn mux_vqa(outdir: &Path, fps: f64, audio: Option<&Path>, dest: &Path) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
    }
    let bin = ffmpeg_bin();
    let pattern = outdir.join("%04d.png");
    let mut cmd = std::process::Command::new(&bin);
    cmd.arg("-framerate")
        .arg(format_fps(fps))
        .arg("-i")
        .arg(&pattern);
    if let Some(a) = audio {
        cmd.arg("-i").arg(a);
    }
    cmd.arg("-c:v")
        .arg("libx264")
        .arg("-pix_fmt")
        .arg("yuv420p")
        .arg("-map")
        .arg("0:v:0");
    if audio.is_some() {
        cmd.arg("-map").arg("1:a:0").arg("-c:a").arg("aac");
    }
    cmd.arg(dest);
    match cmd.output() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(format!(
            "ffmpeg not found (looked for '{bin}'; set CNC_FFMPEG to override); frames kept in {}",
            outdir.display()
        )),
        Err(e) => Err(format!(
            "ffmpeg: cannot run '{bin}': {e}; frames kept in {}",
            outdir.display()
        )),
        Ok(out) if out.status.success() => Ok(()),
        Ok(out) => {
            let stderr = String::from_utf8_lossy(&out.stderr);
            let tail: Vec<&str> = stderr.lines().rev().take(5).collect();
            let tail = tail.into_iter().rev().collect::<Vec<_>>().join("\n");
            Err(format!(
                "ffmpeg failed ({}): {tail}; frames kept in {}",
                out.status,
                outdir.display()
            ))
        }
    }
}

fn decode_wsa_to_dir(
    file: &str,
    bytes: &[u8],
    outdir: &Path,
    opts: &Options,
    claimed: &mut HashSet<PathBuf>,
) -> Result<(), String> {
    let anim = cnc_vqa::decode_wsa(bytes).map_err(|e| format!("{file}: {e}"))?;
    let palette: [u8; 768] = match (anim.palette, opts.palette.as_deref()) {
        (Some(p), _) => p,
        (None, Some(p)) => load_palette(p)?,
        (None, None) => {
            eprintln!("note: WSA has no embedded palette; using grayscale ramp");
            cnc_imaging::grayscale_palette()
        }
    };
    std::fs::create_dir_all(outdir).map_err(|e| format!("{}: {e}", outdir.display()))?;
    let total = anim.frames.len();
    for (i, img) in anim.render_rgba(&palette).iter().enumerate() {
        let dest = outdir.join(format!("{:04}.png", i));
        let conv = cnc_imaging::Image::from_rgba(img.width, img.height, img.rgba.clone())
            .map_err(|e| format!("{e:?}"))?;
        claim_output(claimed, &dest, false)?;
        create_new_empty(&dest)?;
        if let Err(e) = conv.save(&dest) {
            let _ = std::fs::remove_file(&dest);
            return Err(format!("{}: {e}", dest.display()));
        }
        if opts.progress && total >= 50 && (i + 1) % 50 == 0 {
            eprintln!("frame {}/{total}", i + 1);
        }
    }
    println!(
        "{file}: {} frames written to {}",
        anim.frames.len(),
        outdir.display()
    );
    Ok(())
}

fn mix_extract_all(archive_path: &str, outdir: &Path, force: bool) -> Result<(), String> {
    let archive = cnc_mix::MixArchive::open(Path::new(archive_path))
        .map_err(|e| format!("{archive_path}: {e}"))?;
    std::fs::create_dir_all(outdir).map_err(|e| format!("{}: {e}", outdir.display()))?;
    for entry in archive.entries().to_vec() {
        let data = archive
            .read(entry.id)
            .ok_or_else(|| format!("{archive_path}: cannot read {:08X}", entry.id))?;
        let out_name = format!("{:08X}.bin", entry.id);
        let out_path = outdir.join(&out_name);
        if force {
            write_overwrite(&out_path, data)?;
        } else {
            write_new(&out_path, data)?;
        }
        println!("{} -> {}", out_name, out_path.display());
    }
    Ok(())
}

/// Convert one file. Returns the display path of the primary output on
/// success. `claimed` tracks in-batch output collisions across files.
pub fn batch_one(
    src: &Path,
    rel: &Path,
    outdir: &Path,
    claimed: &mut HashSet<PathBuf>,
    opts: &Options,
) -> Result<String, String> {
    let src_str = src.to_string_lossy().into_owned();
    let bytes = read_file(&src_str)?;
    let kind = sniff(&bytes, &src_str);
    let dst_base = outdir.join(rel);
    match kind {
        Kind::Aud => {
            let dst = stem_path(&dst_base).with_extension("wav");
            claim_output(claimed, &dst, false)?;
            ensure_parent(&dst)?;
            let audio = cnc_aud::Audio::decode(&bytes).map_err(|e| format!("{e:?}"))?;
            write_new(&dst, &cnc_aud::wav_bytes(&audio))?;
            Ok(dst.display().to_string())
        }
        Kind::Shp => {
            let dir = stem_path(&dst_base);
            claim_output(claimed, &dir, false)?;
            let shape = cnc_shp::decode(&bytes).map_err(|e| format!("{e}"))?;
            std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            let palette = cnc_imaging::grayscale_palette();
            for f in 0..shape.frame_count() {
                let dest = dir.join(format!("{:04}.png", f));
                claim_output(claimed, &dest, false)?;
                create_new_empty(&dest)?;
                if let Err(e) = shape.render(f, &palette).save(&dest) {
                    let _ = std::fs::remove_file(&dest);
                    return Err(format!("{}: {e}", dest.display()));
                }
            }
            Ok(dir.display().to_string())
        }
        Kind::Vqa => {
            let dir = stem_path(&dst_base);
            claim_output(claimed, &dir, false)?;
            decode_vqa_to_dir(&src_str, &bytes, &dir, rel, opts, claimed)?;
            Ok(dir.display().to_string())
        }
        Kind::Wsa => {
            let dir = stem_path(&dst_base);
            claim_output(claimed, &dir, false)?;
            decode_wsa_to_dir(&src_str, &bytes, &dir, opts, claimed)?;
            Ok(dir.display().to_string())
        }
        Kind::Mix => {
            let dir = stem_path(&dst_base);
            claim_output(claimed, &dir, opts.force)?;
            mix_extract_all(&src_str, &dir, opts.force)?;
            Ok(dir.display().to_string())
        }
        Kind::Pcx | Kind::Tga | Kind::Bmp => {
            let dst = stem_path(&dst_base).with_extension("png");
            claim_output(claimed, &dst, false)?;
            ensure_parent(&dst)?;
            let img = cnc_imaging::load_image(&bytes, &src_str).map_err(|e| format!("{e:?}"))?;
            create_new_empty(&dst)?;
            if let Err(e) = img.save(&dst) {
                let _ = std::fs::remove_file(&dst);
                return Err(format!("{}: {e}", dst.display()));
            }
            Ok(dst.display().to_string())
        }
        other => Err(format!("unsupported kind for batch conversion ({other:?})")),
    }
}

/// Run a full batch. Top-level problems (not a directory, output inside
/// input, too many files, IO errors creating the output directory or
/// walking the input) return `Err(message)` with no binary prefix; the
/// caller adds its own. Per-file failures print
/// `{prefix}: {rel}: {error}` to stderr and are counted in the returned
/// [`Summary`]; the caller maps `failed > 0` to exit code 1.
pub fn run_batch(indir: &Path, outdir: &Path, opts: &Options) -> Result<Summary, String> {
    // cncassets prefixes its batch top-level errors with "batch: ";
    // cncconvert does not. Derived from the per-file prefix.
    let label = if opts.prefix.ends_with("batch") {
        "batch: "
    } else {
        ""
    };
    if !indir.is_dir() {
        return Err(format!("{}: not a directory", indir.display()));
    }
    std::fs::create_dir_all(outdir).map_err(|e| format!("{}: {e}", outdir.display()))?;
    let in_canon = std::fs::canonicalize(indir).unwrap_or_else(|_| indir.to_path_buf());
    let out_canon = std::fs::canonicalize(outdir).unwrap_or_else(|_| outdir.to_path_buf());
    if out_canon.starts_with(&in_canon) {
        return Err(format!(
            "{label}output directory must not be inside input directory"
        ));
    }
    let files = collect_files_recursive(indir).map_err(|e| {
        if e.starts_with("too many files") {
            format!("{label}{e}")
        } else {
            e
        }
    })?;
    let mut claimed = HashSet::new();
    let mut summary = Summary { ok: 0, failed: 0 };
    for src in &files {
        let rel = src
            .strip_prefix(indir)
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|_| src.file_name().map(PathBuf::from).unwrap_or_default());
        match batch_one(src, &rel, outdir, &mut claimed, opts) {
            Ok(dst) => {
                summary.ok += 1;
                println!("ok {} -> {}", rel.display(), dst);
            }
            Err(e) => {
                summary.failed += 1;
                eprintln!("{}: {}: {}", opts.prefix, rel.display(), e);
            }
        }
    }
    println!("batch: {} ok, {} failed", summary.ok, summary.failed);
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    fn temp_tree(tag: &str) -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("cncbatch-{}-{tag}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn collect_recursive_sorted_and_cycle_safe() {
        let root = temp_tree("collect");
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::write(root.join("a.txt"), b"a").unwrap();
        std::fs::write(root.join("sub").join("b.txt"), b"b").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&root, root.join("sub").join("loop")).unwrap();

        let files = collect_files_recursive(&root).unwrap();
        let names: Vec<String> = files
            .iter()
            .map(|p| {
                p.strip_prefix(&root)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert_eq!(names, vec!["a.txt", "sub/b.txt"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn claim_output_collision_exists_force_and_symlink() {
        let root = temp_tree("claim");
        let mut claimed = HashSet::new();

        // Fresh path claims fine; second claim collides in-batch.
        let fresh = root.join("fresh.wav");
        claim_output(&mut claimed, &fresh, false).unwrap();
        let e = claim_output(&mut claimed, &fresh, false).unwrap_err();
        assert!(e.contains("collision"), "{e}");
        // Collision is refused even with force.
        let e = claim_output(&mut claimed, &fresh, true).unwrap_err();
        assert!(e.contains("collision"), "{e}");

        // Existing regular file: refused without force, allowed with.
        let existing = root.join("existing.wav");
        std::fs::write(&existing, b"old").unwrap();
        let e = claim_output(&mut claimed, &existing, false).unwrap_err();
        assert!(e.contains("already exists"), "{e}");
        claim_output(&mut claimed, &existing, true).unwrap();

        #[cfg(unix)]
        {
            // Dangling symlink: refused even with force, never followed.
            let dangling = root.join("dangling.wav");
            std::os::unix::fs::symlink(root.join("nope.wav"), &dangling).unwrap();
            let e = claim_output(&mut claimed, &dangling, true).unwrap_err();
            assert!(e.contains("symlink"), "{e}");
            assert!(!root.join("nope.wav").exists());
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    fn chunk(tag: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(tag);
        out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        out.extend_from_slice(payload);
        if payload.len() % 2 == 1 {
            out.push(0);
        }
        out
    }

    fn synthetic_vqa(audio: bool) -> Vec<u8> {
        let mut h = vec![0u8; 42];
        h[0..2].copy_from_slice(&1u16.to_le_bytes());
        h[4..6].copy_from_slice(&1u16.to_le_bytes());
        h[6..8].copy_from_slice(&4u16.to_le_bytes());
        h[8..10].copy_from_slice(&4u16.to_le_bytes());
        h[10] = 4;
        h[11] = 4;
        h[12] = 10;
        h[13] = 1;
        h[14..16].copy_from_slice(&256u16.to_be_bytes());
        if audio {
            h[24..26].copy_from_slice(&22050u16.to_le_bytes());
            h[26] = 1;
            h[27] = 8;
        }
        let frame = chunk(b"VPTZ", &[0x82, 0x00, 0x00, 0x80]);
        let pal = vec![0u8; 768];
        let mut chunks = vec![chunk(b"VQHD", &h), chunk(b"PALT", &pal), frame];
        if audio {
            chunks.push(chunk(b"SND2", &[0x00, 0x11, 0x22, 0x33]));
        }
        let body_len: usize = 4 + chunks.iter().map(|c| c.len()).sum::<usize>();
        let mut out = Vec::new();
        out.extend_from_slice(b"FORM");
        out.extend_from_slice(&(body_len as u32).to_be_bytes());
        out.extend_from_slice(b"WVQA");
        for c in &chunks {
            out.extend_from_slice(c);
        }
        out
    }

    #[test]
    fn collect_cap_aborts_early() {
        let root = temp_tree("cap");
        for name in ["a.txt", "b.txt", "c.txt"] {
            std::fs::write(root.join(name), b"x").unwrap();
        }
        let e = collect_files_recursive_with_limit(&root, 2).unwrap_err();
        assert!(e.contains("too many files"), "{e}");
        assert_eq!(
            collect_files_recursive_with_limit(&root, 3).unwrap().len(),
            3
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn vqa_frame_symlink_refused() {
        let root = temp_tree("frame-link");
        let outdir = root.join("frames");
        std::fs::create_dir_all(&outdir).unwrap();
        let victim = root.join("victim.png");
        std::fs::write(&victim, b"victim").unwrap();
        std::os::unix::fs::symlink(&victim, outdir.join("0000.png")).unwrap();
        let mut claimed = HashSet::new();
        let opts = Options::default();
        let e = decode_vqa_to_dir(
            "clip.vqa",
            &synthetic_vqa(false),
            &outdir,
            Path::new("clip.vqa"),
            &opts,
            &mut claimed,
        )
        .unwrap_err();
        assert!(e.contains("symlink"), "{e}");
        assert_eq!(std::fs::read(&victim).unwrap(), b"victim");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn vqa_audio_symlink_refused() {
        let root = temp_tree("audio-link");
        let outdir = root.join("frames");
        std::fs::create_dir_all(&outdir).unwrap();
        let victim = root.join("victim.wav");
        std::fs::write(&victim, b"victim").unwrap();
        std::os::unix::fs::symlink(&victim, outdir.join("audio.wav")).unwrap();
        let mut claimed = HashSet::new();
        let opts = Options {
            audio: true,
            ..Options::default()
        };
        let e = decode_vqa_to_dir(
            "clip.vqa",
            &synthetic_vqa(true),
            &outdir,
            Path::new("clip.vqa"),
            &opts,
            &mut claimed,
        )
        .unwrap_err();
        assert!(e.contains("symlink"), "{e}");
        assert_eq!(std::fs::read(&victim).unwrap(), b"victim");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn vqa_mux_symlink_refused_before_ffmpeg() {
        let root = temp_tree("mux-link");
        let outdir = root.join("frames");
        let muxdir = root.join("mux");
        std::fs::create_dir_all(&muxdir).unwrap();
        let victim = root.join("victim.mp4");
        std::fs::write(&victim, b"victim").unwrap();
        std::os::unix::fs::symlink(&victim, muxdir.join("clip.mp4")).unwrap();
        let mut claimed = HashSet::new();
        let opts = Options {
            mux: Some(muxdir.clone()),
            ..Options::default()
        };
        let e = decode_vqa_to_dir(
            "clip.vqa",
            &synthetic_vqa(false),
            &outdir,
            Path::new("clip.vqa"),
            &opts,
            &mut claimed,
        )
        .unwrap_err();
        assert!(e.contains("symlink"), "{e}");
        assert!(!e.contains("ffmpeg"), "{e}");
        assert_eq!(std::fs::read(&victim).unwrap(), b"victim");
        let _ = std::fs::remove_dir_all(&root);
    }
}
