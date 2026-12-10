//! Asset content model: format detection, decoding into a displayable
//! payload, and the list model backing the left panel.

use std::path::{Path, PathBuf};

use cnc_aud::Audio;
use cnc_imaging::{load_image, read_pal, Image, ImageError};
use cnc_mix::MixArchive;
use cnc_shp::{Shape, ShpError};
use cnc_vqa::{decode_vqa, decode_wsa, Animation, Vqa, VqaError};

pub const LIST_ASSET_EXTS: [&str; 9] =
    ["mix", "shp", "vqa", "wsa", "pcx", "tga", "bmp", "aud", "pal"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetKind {
    Mix,
    Shp,
    Vqa,
    Wsa,
    Image,
    Aud,
    Pal,
    Unknown,
}

impl AssetKind {
    pub fn label(self) -> &'static str {
        match self {
            AssetKind::Mix => "MIX",
            AssetKind::Shp => "SHP",
            AssetKind::Vqa => "VQA",
            AssetKind::Wsa => "WSA",
            AssetKind::Image => "IMAGE",
            AssetKind::Aud => "AUD",
            AssetKind::Pal => "PAL",
            AssetKind::Unknown => "?",
        }
    }
}

#[derive(Debug)]
pub enum LoadError {
    Io(std::io::Error),
    Image(ImageError),
    Shp(ShpError),
    Vqa(VqaError),
    Mix(cnc_mix::MixError),
    Aud(cnc_aud::AudError),
    UnknownFormat,
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LoadError::Io(e) => write!(f, "IO error: {e}"),
            LoadError::Image(e) => write!(f, "image error: {e}"),
            LoadError::Shp(e) => write!(f, "SHP error: {e}"),
            LoadError::Vqa(e) => write!(f, "animation error: {e}"),
            LoadError::Mix(e) => write!(f, "MIX error: {e}"),
            LoadError::Aud(e) => write!(f, "AUD error: {e:?}"),
            LoadError::UnknownFormat => write!(f, "unrecognized format"),
        }
    }
}

impl From<std::io::Error> for LoadError {
    fn from(e: std::io::Error) -> Self {
        LoadError::Io(e)
    }
}

/// One row in the left list panel: MIX entry (readable via `source`) or a
/// directory's asset file (readable from disk).
#[derive(Debug, Clone)]
pub struct ListEntry {
    pub label: String,
    pub path: PathBuf,
    /// `None` for plain files (data read from `path`); MIX entry CRC id when
    /// the row lives inside the currently open archive.
    pub mix_id: Option<u32>,
    pub kind: AssetKind,
}

/// What is currently loaded and previewed.
pub enum Content {
    Image {
        image: Image,
        title: String,
    },
    Shape {
        shape: Shape,
        frame: usize,
        palette: [u8; 768],
        palette_warning: Option<String>,
    },
    Animation {
        anim: Animation,
        frame: usize,
        playing: bool,
        palette: [u8; 768],
        palette_warning: Option<String>,
    },
    Audio {
        audio: Audio,
        title: String,
    },
    Palette {
        palette: [u8; 768],
        title: String,
    },
}

impl Content {
    pub fn summary(&self) -> String {
        match self {
            Content::Image { image, title } => {
                format!("{title}: {}x{}", image.width, image.height)
            }
            Content::Shape {
                shape, frame, ..
            } => format!(
                "SHP: {}x{}, frame {}/{}",
                shape.width,
                shape.height,
                frame + 1,
                shape.frame_count()
            ),
            Content::Animation { anim, frame, .. } => format!(
                "ANIM: {}x{}, {:.0} fps, frame {}/{}",
                anim.width,
                anim.height,
                anim.fps,
                frame + 1,
                anim.frames.len()
            ),
            Content::Audio { audio, .. } => format!(
                "AUD: {} Hz, {} ch, {:.2} s",
                audio.sample_rate,
                audio.channels,
                audio.samples.len() as f64 / (audio.sample_rate as f64 * audio.channels as f64).max(1.0),
            ),
            Content::Palette { title, .. } => format!("{title}: 256 colors"),
        }
    }
}

/// MAGIC sniff by leading bytes + extension hint.
pub fn detect_kind(path: &Path, bytes: &[u8]) -> AssetKind {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if bytes.len() >= 12 && &bytes[0..4] == b"FORM" {
        // Westwood IFF container: "FORM" <size> "WVQA" (VQA video).
        if &bytes[8..12] == b"WVQA" {
            return AssetKind::Vqa;
        }
    }
    match ext.as_str() {
        "mix" => return AssetKind::Mix,
        "shp" => return AssetKind::Shp,
        "vqa" => return AssetKind::Vqa,
        "wsa" => return AssetKind::Wsa,
        "pcx" | "tga" | "bmp" => return AssetKind::Image,
        "aud" => return AssetKind::Aud,
        "pal" => return AssetKind::Pal,
        _ => {}
    }
    // No usable extension: WSA has no magic, so validate its header/table.
    if looks_like_wsa(bytes) {
        return AssetKind::Wsa;
    }
    AssetKind::Unknown
}

/// WSA header heuristic: frame count, sane dimensions, and a table that
/// fits the file (command & conquer header layout). Distinguishes WSA from
/// the identical-looking SHP header by validating the offset table.
fn looks_like_wsa(bytes: &[u8]) -> bool {
    if bytes.len() < 14 {
        return false;
    }
    let frames = u16::from_le_bytes([bytes[0], bytes[1]]) as usize;
    let w = u16::from_le_bytes([bytes[6], bytes[7]]) as usize;
    let h = u16::from_le_bytes([bytes[8], bytes[9]]) as usize;
    if frames == 0 || w == 0 || h == 0 || w > 2048 || h > 2048 {
        return false;
    }
    let table = 14usize;
    let Some(end) = table.checked_add((frames + 2) * 4) else {
        return false;
    };
    if end > bytes.len() {
        return false;
    }
    let last = end - 4;
    let last_off = u32::from_le_bytes([
        bytes[last],
        bytes[last + 1],
        bytes[last + 2],
        bytes[last + 3],
    ]) as usize;
    let flags = u16::from_le_bytes([bytes[12], bytes[13]]);
    let pal = if flags & 1 != 0 { 768 } else { 0 };
    last_off == bytes.len() || last_off + pal == bytes.len()
}

/// Find a palette for SHP/WSA: `--palette` override, then sibling `.PAL` with
/// matching stem, then any sibling `.PAL`, else grayscale ramp + warning.
pub fn find_palette(
    path: &Path,
    override_pal: Option<&Path>,
) -> Result<([u8; 768], Option<String>), std::io::Error> {
    if let Some(p) = override_pal {
        return read_pal(p).map(|pal| (pal, None));
    }
    let dir = path.parent().unwrap_or(Path::new("."));
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        let mut names: Vec<PathBuf> = rd
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| {
                p.extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("pal"))
                    .unwrap_or(false)
            })
            .collect();
        names.sort();
        candidates = names;
    }
    // Prefer exact stem match, then any sibling.
    candidates.sort_by_key(|p| {
        let s = p
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if s == stem {
            0
        } else {
            1
        }
    });
    for cand in candidates {
        match read_pal(&cand) {
            Ok(pal) => return Ok((pal, None)),
            Err(_) => continue,
        }
    }
    Ok((
        grayscale_ramp(),
        Some("no palette found; using grayscale ramp".to_string()),
    ))
}

pub fn grayscale_ramp() -> [u8; 768] {
    let mut pal = [0u8; 768];
    for i in 0..256usize {
        let v = i as u8;
        pal[i * 3] = v;
        pal[i * 3 + 1] = v;
        pal[i * 3 + 2] = v;
    }
    pal
}

/// Read bytes for a list row: MIX entry or file on disk.
pub fn entry_bytes(entry: &ListEntry) -> Result<Vec<u8>, LoadError> {
    if let Some(id) = entry.mix_id {
        let archive = MixArchive::open(&entry.path).map_err(LoadError::Mix)?;
        return archive
            .read(id)
            .map(|s| s.to_vec())
            .ok_or_else(|| LoadError::Io(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("MIX entry {:08X} unreadable", id),
            )));
    }
    std::fs::read(&entry.path).map_err(LoadError::Io)
}

/// Load the content payload for one asset. `override_pal` comes from the
/// `--palette` CLI arg.
pub fn load(path: &Path, override_pal: Option<&Path>) -> Result<(Content, Option<String>), LoadError> {
    let bytes = std::fs::read(path).map_err(LoadError::Io)?;
    let kind = detect_kind(path, &bytes);
    load_bytes(path, &bytes, kind, override_pal)
}

/// Decode bytes with a caller-supplied kind (used for MIX entries, where the
/// virtual name may lack a usable extension).
pub fn load_bytes(
    path: &Path,
    bytes: &[u8],
    kind: AssetKind,
    override_pal: Option<&Path>,
) -> Result<(Content, Option<String>), LoadError> {
    let title = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("<unnamed>")
        .to_string();
    match kind {
        AssetKind::Mix => {
            // An archive cannot be "previewed" as an image; treat as error
            // to preview and let the caller list its entries instead.
            Err(LoadError::UnknownFormat)
        }
        AssetKind::Shp => {
            let shape = cnc_shp::decode(bytes).map_err(LoadError::Shp)?;
            let (palette, warn) = find_palette(path, override_pal).map_err(LoadError::Io)?;
            Ok((
                Content::Shape {
                    shape,
                    frame: 0,
                    palette,
                    palette_warning: warn.clone(),
                },
                warn,
            ))
        }
        AssetKind::Vqa => {
            let vqa: Vqa = decode_vqa(bytes).map_err(LoadError::Vqa)?;
            let (palette, mut warn) = match vqa.animation.palette {
                Some(p) => (p, None),
                None => find_palette(path, override_pal).map_err(LoadError::Io)?,
            };
            let _ = &mut warn;
            Ok((
                Content::Animation {
                    anim: vqa.animation,
                    frame: 0,
                    playing: true,
                    palette,
                    palette_warning: warn.clone(),
                },
                warn,
            ))
        }
        AssetKind::Wsa => {
            let anim: Animation = decode_wsa(bytes).map_err(LoadError::Vqa)?;
            let (palette, warn) = match anim.palette {
                Some(p) => (p, None),
                None => find_palette(path, override_pal).map_err(LoadError::Io)?,
            };
            Ok((
                Content::Animation {
                    anim,
                    frame: 0,
                    playing: true,
                    palette,
                    palette_warning: warn.clone(),
                },
                warn,
            ))
        }
        AssetKind::Image => {
            let image = load_image(bytes, &title).map_err(LoadError::Image)?;
            Ok((
                Content::Image {
                    image,
                    title: title.clone(),
                },
                None,
            ))
        }
        AssetKind::Aud => {
            let audio = Audio::decode(bytes).map_err(LoadError::Aud)?;
            Ok((
                Content::Audio {
                    audio,
                    title: title.clone(),
                },
                None,
            ))
        }
        AssetKind::Pal => {
            let palette = cnc_imaging::parse_pal(bytes).map_err(LoadError::Image)?;
            Ok((
                Content::Palette {
                    palette,
                    title: title.clone(),
                },
                None,
            ))
        }
        AssetKind::Unknown => Err(LoadError::UnknownFormat),
    }
}

/// Scan a directory for known asset files, sorted by name.
pub fn scan_directory(dir: &Path) -> Result<Vec<ListEntry>, std::io::Error> {
    let mut entries = Vec::new();
    for res in std::fs::read_dir(dir)? {
        let p = res?.path();
        if !p.is_file() {
            continue;
        }
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();
        if !LIST_ASSET_EXTS.contains(&ext.as_str()) {
            continue;
        }
        let kind = match ext.as_str() {
            "mix" => AssetKind::Mix,
            "shp" => AssetKind::Shp,
            "vqa" => AssetKind::Vqa,
            "wsa" => AssetKind::Wsa,
            "pcx" | "tga" | "bmp" => AssetKind::Image,
            "aud" => AssetKind::Aud,
            "pal" => AssetKind::Pal,
            _ => continue,
        };
        let label = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("?")
            .to_string();
        entries.push(ListEntry {
            label,
            path: p,
            mix_id: None,
            kind,
        });
    }
    entries.sort_by(|a, b| a.label.cmp(&b.label));
    Ok(entries)
}

/// Build the list panel for a MIX archive: one row per entry, named when its
/// CRC id matches a known filename via `find_name` over a candidate name
/// list; otherwise hex id.
pub fn mix_entries(archive: &MixArchive, hint_names: &[&str]) -> Vec<ListEntry> {
    let mut rows = Vec::new();
    for e in archive.entries() {
        let mut label = format!("{:08X}.bin", e.id);
        let mut kind = AssetKind::Unknown;
        for name in hint_names {
            if cnc_mix::crc_name(name) == e.id {
                label = name.to_string();
                let p = Path::new(name);
                let ext = p
                    .extension()
                    .and_then(|x| x.to_str())
                    .map(|x| x.to_ascii_lowercase())
                    .unwrap_or_default();
                kind = match ext.as_str() {
                    "shp" => AssetKind::Shp,
                    "vqa" => AssetKind::Vqa,
                    "wsa" => AssetKind::Wsa,
                    "pcx" | "tga" | "bmp" => AssetKind::Image,
                    "aud" => AssetKind::Aud,
                    "pal" => AssetKind::Pal,
                    _ => AssetKind::Unknown,
                };
                break;
            }
        }
        rows.push(ListEntry {
            label,
            path: archive.path().to_path_buf(),
            mix_id: Some(e.id),
            kind,
        });
    }
    rows
}

/// Every entry readable? — never fails hard; per-entry errors surface at
/// preview time.
pub fn is_listable(entry: &ListEntry) -> bool {
    entry.kind != AssetKind::Unknown || entry.mix_id.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grayscale_ramp_is_monotonic() {
        let pal = grayscale_ramp();
        assert_eq!(pal[0..3], [0, 0, 0]);
        assert_eq!(pal[255 * 3..255 * 3 + 3], [255, 255, 255]);
        assert_eq!(pal[128 * 3], 128);
    }

    #[test]
    fn detect_by_extension_and_magic() {
        assert_eq!(detect_kind(Path::new("a.SHP"), b""), AssetKind::Shp);
        assert_eq!(detect_kind(Path::new("a.pal"), b""), AssetKind::Pal);
        assert_eq!(
            detect_kind(Path::new("a.vqa"), b"FORM\x00\x00\x00\x00WVQA"),
            AssetKind::Vqa
        );
        let mut wsa = vec![0u8; 14 + 3 * 4];
        wsa[0..2].copy_from_slice(&1u16.to_le_bytes()); // frames
        wsa[6..8].copy_from_slice(&4u16.to_le_bytes()); // width
        wsa[8..10].copy_from_slice(&4u16.to_le_bytes()); // height
        let end = (wsa.len() as u32).to_le_bytes();
        wsa[22..26].copy_from_slice(&end); // last table entry = file size
        assert_eq!(detect_kind(Path::new("a.wsa"), &wsa), AssetKind::Wsa);
        // VQA by magic even with odd extension
        assert_eq!(
            detect_kind(Path::new("a.dat"), b"FORM\x00\x00\x00\x00WVQA"),
            AssetKind::Vqa
        );
        // WSA by header even with odd extension
        assert_eq!(detect_kind(Path::new("a.dat"), &wsa), AssetKind::Wsa);
        assert_eq!(detect_kind(Path::new("a.xyz"), b""), AssetKind::Unknown);
    }

    #[test]
    fn detect_image_audio_mix_extensions() {
        assert_eq!(detect_kind(Path::new("a.pcx"), b""), AssetKind::Image);
        assert_eq!(detect_kind(Path::new("A.TGA"), b""), AssetKind::Image);
        assert_eq!(detect_kind(Path::new("a.bmp"), b""), AssetKind::Image);
        assert_eq!(detect_kind(Path::new("a.aud"), b""), AssetKind::Aud);
        assert_eq!(detect_kind(Path::new("a.MIX"), b""), AssetKind::Mix);
    }

    #[test]
    fn vqa_magic_beats_extension() {
        let vqa = b"FORM\x00\x00\x00\x00WVQA";
        // Magic sniff wins even when the extension claims another image type.
        assert_eq!(detect_kind(Path::new("a.pcx"), vqa), AssetKind::Vqa);
        assert_eq!(detect_kind(Path::new("a.shp"), vqa), AssetKind::Vqa);
        // FORM container that is not WVQA is not classified as VQA.
        assert_eq!(
            detect_kind(Path::new("a.dat"), b"FORM\x00\x00\x00\x00ILBM"),
            AssetKind::Unknown
        );
        // Truncated FORM header (too short for the form-type check).
        assert_eq!(detect_kind(Path::new("a.dat"), b"FORM\x00\x00"), AssetKind::Unknown);
    }

    #[test]
    fn wsa_heuristic_rejects_bogus_headers() {
        // Too short for the 14-byte header + a 2-entry table.
        assert!(!looks_like_wsa(&[0u8; 10]));
        // Zero frame count / zero dimensions rejected.
        let mut wsa = vec![0u8; 14 + 3 * 4];
        wsa[6..8].copy_from_slice(&4u16.to_le_bytes());
        wsa[8..10].copy_from_slice(&4u16.to_le_bytes());
        assert!(!looks_like_wsa(&wsa)); // frames == 0
        wsa[0..2].copy_from_slice(&1u16.to_le_bytes());
        wsa[6..8].copy_from_slice(&0u16.to_le_bytes());
        assert!(!looks_like_wsa(&wsa)); // width == 0
        // Table offset that overshoots the file rejected.
        wsa[6..8].copy_from_slice(&4u16.to_le_bytes());
        wsa[22..26].copy_from_slice(&9999u32.to_le_bytes());
        assert!(!looks_like_wsa(&wsa));
    }

    #[test]
    fn wsa_heuristic_accepts_palette_trailer() {
        // Same layout but file ends with a 768-byte palette (flags bit 0 set)
        // and last offset points 768 bytes before EOF.
        let mut wsa = vec![0u8; 14 + 3 * 4 + 768];
        wsa[0..2].copy_from_slice(&1u16.to_le_bytes());
        wsa[6..8].copy_from_slice(&4u16.to_le_bytes());
        wsa[8..10].copy_from_slice(&4u16.to_le_bytes());
        wsa[12..14].copy_from_slice(&1u16.to_le_bytes()); // palette flag
        let end = ((wsa.len() - 768) as u32).to_le_bytes();
        wsa[22..26].copy_from_slice(&end);
        assert!(looks_like_wsa(&wsa));
        assert_eq!(detect_kind(Path::new("a.dat"), &wsa), AssetKind::Wsa);
        // Same file without the palette flag set is rejected (offset != len).
        wsa[12..14].copy_from_slice(&0u16.to_le_bytes());
        assert!(!looks_like_wsa(&wsa));
    }

    #[test]
    fn scan_directory_lists_known_assets() {
        let dir = std::env::temp_dir().join(format!("cncviewer-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("b.SHP"), b"\x00\x10\x00\x10\x00\x00\x00\x00").unwrap();
        std::fs::write(dir.join("a.pal"), vec![7u8; 768]).unwrap();
        std::fs::write(dir.join("c.txt"), b"ignore me").unwrap();
        let entries = scan_directory(&dir).unwrap();
        let names: Vec<&str> = entries.iter().map(|e| e.label.as_str()).collect();
        assert_eq!(names, ["a.pal", "b.SHP"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn mix_entries_label_by_crc() {
        let dir = std::env::temp_dir().join(format!("cncviewer-mix-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.mix");
        cnc_mix::create(&path, &[("THING.SHP".to_string(), vec![1, 2, 3])]).unwrap();
        let archive = MixArchive::open(&path).unwrap();
        let rows = mix_entries(&archive, &["THING.SHP", "OTHER.PCX"]);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].label, "THING.SHP");
        assert_eq!(rows[0].kind, AssetKind::Shp);
        assert!(rows[0].mix_id.is_some());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn pal_content_parses() {
        let dir = std::env::temp_dir().join(format!("cncviewer-pal-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("p.pal");
        std::fs::write(&path, vec![3u8; 768]).unwrap();
        let (content, warn) = load(&path, None).unwrap();
        assert!(warn.is_none());
        match content {
            Content::Palette { palette, .. } => assert_eq!(palette[0], 3),
            other => panic!("wrong content: {:?}", other.summary()),
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn image_content_loads_pcx() {
        // Minimal 8x1 8-bit PCX with a 768-byte palette trailer is complex;
        // use BMP 24-bit instead: 'BM' header + pixel data.
        let dir = std::env::temp_dir().join(format!("cncviewer-bmp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("x.bmp");
        // 1x1 24-bit BMP
        let mut bmp: Vec<u8> = Vec::new();
        bmp.extend_from_slice(b"BM");
        bmp.extend_from_slice(&70u32.to_le_bytes());
        bmp.extend_from_slice(&[0; 4]); // reserved
        bmp.extend_from_slice(&54u32.to_le_bytes()); // pixel offset
        bmp.extend_from_slice(&40u32.to_le_bytes()); // BITMAPINFOHEADER size
        bmp.extend_from_slice(&1i32.to_le_bytes()); // width
        bmp.extend_from_slice(&1i32.to_le_bytes()); // height
        bmp.extend_from_slice(&1u16.to_le_bytes()); // planes
        bmp.extend_from_slice(&24u16.to_le_bytes()); // bpp
        bmp.extend_from_slice(&[0u8; 24]); // rest of header
        bmp.extend_from_slice(&[255, 0, 0, 0]); // BGRX
        std::fs::write(&path, &bmp).unwrap();
        let (content, _) = load(&path, None).unwrap();
        match content {
            Content::Image { image, .. } => {
                assert_eq!((image.width, image.height), (1, 1));
                assert_eq!(&image.rgba[0..3], &[0, 0, 255]); // BMP stores BGR: B=255 -> blue
            }
            other => panic!("wrong content: {:?}", other.summary()),
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn aud_content_decodes_pcm() {
        let dir = std::env::temp_dir().join(format!("cncviewer-aud-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("s.aud");
        let mut data: Vec<u8> = Vec::new();
        data.extend_from_slice(&22050u16.to_le_bytes());
        data.extend_from_slice(&12u32.to_le_bytes()); // compressed data size
        data.extend_from_slice(&4u32.to_le_bytes()); // output bytes
        data.push(0x02); // 16-bit mono
        data.push(0); // PCM
        data.extend_from_slice(&4u16.to_le_bytes()); // chunk compressed
        data.extend_from_slice(&4u16.to_le_bytes()); // chunk output
        data.extend_from_slice(&0xDEAFu32.to_le_bytes());
        data.extend_from_slice(&100i16.to_le_bytes());
        data.extend_from_slice(&(-100i16).to_le_bytes());
        std::fs::write(&path, &data).unwrap();
        let (content, _) = load(&path, None).unwrap();
        match content {
            Content::Audio { audio, .. } => {
                assert_eq!(audio.sample_rate, 22050);
                assert_eq!(audio.samples, vec![100, -100]);
            }
            other => panic!("wrong content: {:?}", other.summary()),
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn load_unknown_errors() {
        let dir = std::env::temp_dir().join(format!("cncviewer-unk-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("x.xyz");
        std::fs::write(&path, b"zzzz").unwrap();
        match load(&path, None) {
            Err(LoadError::UnknownFormat) => {}
            other => panic!("expected UnknownFormat, got {:?}", other.map(|_| ())),
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
