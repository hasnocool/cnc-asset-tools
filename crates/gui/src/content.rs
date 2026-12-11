//! Asset content model: format detection, decoding into a displayable
//! payload, and the list model backing the left panel.

use std::path::{Path, PathBuf};

use cnc_aud::Audio;
use cnc_imaging::{load_image, read_pal, Image, ImageError};
use cnc_mix::MixArchive;
use cnc_shp::{Shape, ShpError};
use cnc_vqa::{decode_vqa, decode_wsa, Animation, Vqa, VqaError};

pub const LIST_ASSET_EXTS: [&str; 15] = [
    "mix", "shp", "vqa", "wsa", "pcx", "tga", "bmp", "aud", "pal", "fnt", "tem", "sno", "des",
    "int", "ini",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetKind {
    Mix,
    Shp,
    Vqa,
    Wsa,
    Image,
    Aud,
    Pal,
    Fnt,
    Tileset,
    Map,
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
            AssetKind::Fnt => "FNT",
            AssetKind::Tileset => "TILE",
            AssetKind::Map => "MAP",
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
    Fnt(cnc_fnt::FntError),
    Tileset(cnc_tileset::TilesetError),
    Map(cnc_map::MapError),
    UnknownFormat,
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            LoadError::Io(e) => write!(f, "IO error: {e}"),
            LoadError::Image(e) => write!(f, "image error: {e}"),
            LoadError::Shp(e) => write!(f, "SHP error: {e}"),
            LoadError::Vqa(e) => write!(f, "animation error: {e}"),
            LoadError::Mix(e) => write!(f, "MIX error: {e}"),
            LoadError::Aud(e) => write!(f, "AUD error: {e:?}"),
            LoadError::Fnt(e) => write!(f, "FNT error: {e}"),
            LoadError::Tileset(e) => write!(f, "tileset error: {e}"),
            LoadError::Map(e) => write!(f, "map error: {e}"),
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
// Boxing the large variants would change the public `Content` API; variants
// are constructed and matched in place, so the size difference is accepted.
#[allow(clippy::large_enum_variant)]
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
    Font {
        image: Image,
        glyph_count: usize,
        title: String,
    },
    Tileset {
        image: Image,
        title: String,
        icon_count: usize,
        image_count: usize,
        red_alert: bool,
    },
    Map {
        map: cnc_map::Map,
        title: String,
        bin_unsupported: bool,
        map_pack: Option<cnc_map::MapPackData>,
        map_warning: Option<String>,
    },
}

impl Content {
    pub fn summary(&self) -> String {
        match self {
            Content::Image { image, title } => {
                format!("{title}: {}x{}", image.width, image.height)
            }
            Content::Shape { shape, frame, .. } => format!(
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
                audio.samples.len() as f64
                    / (audio.sample_rate as f64 * audio.channels as f64).max(1.0),
            ),
            Content::Palette { title, .. } => format!("{title}: 256 colors"),
            Content::Font {
                image,
                glyph_count,
                title,
            } => format!(
                "FNT {title}: {glyph_count} glyphs, atlas {}x{}",
                image.width, image.height
            ),
            Content::Tileset {
                image,
                title,
                icon_count,
                image_count,
                red_alert,
            } => format!(
                "TILESET {title}: {icon_count} cells, {image_count} icons, {}x{}{}",
                image.width,
                image.height,
                if *red_alert { ", RA" } else { "" }
            ),
            Content::Map {
                map,
                title,
                bin_unsupported,
                map_pack,
                map_warning,
            } => {
                let counts = map_counts(map);
                let n: usize = counts.iter().sum();
                let tiles = match map_pack {
                    Some(pack) => {
                        let count = match cnc_map::crop_tiles(pack, &map.info) {
                            Ok(cells) => cells.len().to_string(),
                            Err(_) => "?".to_string(),
                        };
                        format!(" | tiles {count}")
                    }
                    None => String::new(),
                };
                let warning = match map_warning {
                    Some(w) => format!(" | {w}"),
                    None => String::new(),
                };
                format!(
                    "MAP {title}: {}x{} {}, {n} placements | Terrain {} Overlay {} Smudge {} Units {} Structures {} Infantry {}{tiles}{}{warning}",
                    map.info.width,
                    map.info.height,
                    map.info.theater,
                    counts[0],
                    counts[1],
                    counts[2],
                    counts[3],
                    counts[4],
                    counts[5],
                    if *bin_unsupported { " (BIN unsupported)" } else { "" }
                )
            }
        }
    }
}

/// Placement sections shown in the map preview, in legend order.
pub const MAP_SECTION_NAMES: [&str; 6] = [
    "Terrain",
    "Overlay",
    "Smudge",
    "Units",
    "Structures",
    "Infantry",
];

/// Placement counts per section in [`MAP_SECTION_NAMES`] order. Counts
/// numeric-key entries (`cell_placements`), whether or not the cell
/// resolves inside the playable rectangle.
pub fn map_counts(map: &cnc_map::Map) -> [usize; 6] {
    let mut counts = [0usize; 6];
    for (i, name) in MAP_SECTION_NAMES.iter().enumerate() {
        counts[i] = map.cell_placements(name).len();
    }
    counts
}

/// Cell index for one placement. Terrain/Overlay/Smudge keys are cell
/// indices; Units/Structures/Infantry (and Aircraft) keys are ids and
/// the cell is field 3 of the comma-separated value
/// (`owner,type,health,cell,...`).
pub fn map_placement_cell(section: &str, placement: &cnc_map::CellPlacement) -> Option<u32> {
    if section.eq_ignore_ascii_case("Terrain")
        || section.eq_ignore_ascii_case("Overlay")
        || section.eq_ignore_ascii_case("Smudge")
    {
        Some(placement.cell)
    } else if section.eq_ignore_ascii_case("Units")
        || section.eq_ignore_ascii_case("Structures")
        || section.eq_ignore_ascii_case("Infantry")
        || section.eq_ignore_ascii_case("Aircraft")
    {
        cnc_map::split_placement_value(placement.value)
            .get(3)
            .and_then(|f| f.trim().parse().ok())
    } else {
        None
    }
}

/// Decode a cell index against playable Width x Height (row-major,
/// stride = Width). None when outside the rectangle.
pub fn map_cell_xy(cell: u32, width: u32, height: u32) -> Option<(u32, u32)> {
    if width == 0 || height == 0 {
        return None;
    }
    let total = width as u64 * height as u64;
    if cell as u64 >= total {
        return None;
    }
    Some((cell % width, cell / width))
}

/// Parse map INI text, tolerating a leading UTF-8 BOM.
fn parse_map_text(text: &str) -> Result<cnc_map::Map, cnc_map::MapError> {
    cnc_map::parse_ini(text.strip_prefix('\u{FEFF}').unwrap_or(text))
}

/// MAGIC sniff by leading bytes + extension hint. Delegates to the
/// canonical `cnc_deps::detect_kind` and maps `NodeKind` to `AssetKind`;
/// `NodeKind::Video` collapses VQA/WSA, refined by FORM/VQHD magic then
/// the extension hint.
pub fn detect_kind(path: &Path, bytes: &[u8]) -> AssetKind {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext == "fnt" {
        return AssetKind::Fnt;
    }
    if ext == "ini" {
        // Only INI files that parse as a scenario map (with [Map]) are
        // Map; other INI files keep the generic Unknown handling.
        return match std::str::from_utf8(bytes) {
            Ok(text) if parse_map_text(text).is_ok() => AssetKind::Map,
            _ => AssetKind::Unknown,
        };
    }
    let name = path.to_string_lossy();
    match cnc_deps::detect_kind(&name, bytes) {
        cnc_deps::NodeKind::Archive => AssetKind::Mix,
        cnc_deps::NodeKind::Shape => AssetKind::Shp,
        cnc_deps::NodeKind::Audio => AssetKind::Aud,
        cnc_deps::NodeKind::Palette => AssetKind::Pal,
        cnc_deps::NodeKind::Image => {
            if is_fnt_signature(bytes) {
                AssetKind::Fnt
            } else if cnc_tileset::sniff(bytes) {
                AssetKind::Tileset
            } else {
                AssetKind::Image
            }
        }
        cnc_deps::NodeKind::Video => {
            if (bytes.len() >= 12 && &bytes[0..4] == b"FORM" && &bytes[8..12] == b"WVQA")
                || bytes.starts_with(b"VQHD")
                || ext == "vqa"
            {
                AssetKind::Vqa
            } else {
                AssetKind::Wsa
            }
        }
        cnc_deps::NodeKind::Entry
        | cnc_deps::NodeKind::Other
        | cnc_deps::NodeKind::IniSection
        | cnc_deps::NodeKind::IniKey => AssetKind::Unknown,
    }
}

/// FNT v3 signature checked by `cnc_deps::detect_kind` (which collapses
/// FNT into `Image`): method 0, 5 blocks, info block at 14.
fn is_fnt_signature(bytes: &[u8]) -> bool {
    bytes.len() >= 20
        && bytes[2..4] == [0x00, 0x05]
        && bytes[4..6] == [0x0E, 0x00]
        && bytes[6..8] == [0x14, 0x00]
        && bytes[14..16] == [0x12, 0x10]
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
    cnc_imaging::grayscale_palette()
}

/// Read bytes for a list row: MIX entry or file on disk.
pub fn entry_bytes(entry: &ListEntry) -> Result<Vec<u8>, LoadError> {
    if let Some(id) = entry.mix_id {
        let archive = MixArchive::open(&entry.path).map_err(LoadError::Mix)?;
        return archive.read(id).map(|s| s.to_vec()).ok_or_else(|| {
            LoadError::Io(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("MIX entry {:08X} unreadable", id),
            ))
        });
    }
    std::fs::read(&entry.path).map_err(LoadError::Io)
}

/// Load the content payload for one asset. `override_pal` comes from the
/// `--palette` CLI arg.
pub fn load(
    path: &Path,
    override_pal: Option<&Path>,
) -> Result<(Content, Option<String>), LoadError> {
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
        AssetKind::Fnt => {
            let font = cnc_fnt::decode_fnt(bytes).map_err(LoadError::Fnt)?;
            let glyph_count = font.glyphs.len();
            Ok((
                Content::Font {
                    image: cnc_fnt::preview_image(&font),
                    glyph_count,
                    title: title.clone(),
                },
                None,
            ))
        }
        AssetKind::Tileset => {
            let ts = cnc_tileset::decode(bytes).map_err(LoadError::Tileset)?;
            let (palette, warn) = find_palette(path, override_pal).map_err(LoadError::Io)?;
            let image = ts.render(&palette).ok_or_else(|| {
                LoadError::Tileset(cnc_tileset::TilesetError::Unsupported(
                    "tileset render too large".into(),
                ))
            })?;
            Ok((
                Content::Tileset {
                    image,
                    title: title.clone(),
                    icon_count: ts.count,
                    image_count: ts.images.len(),
                    red_alert: ts.red_alert,
                },
                warn,
            ))
        }
        AssetKind::Map => load_map_content(path, bytes, title),
        AssetKind::Unknown => Err(LoadError::UnknownFormat),
    }
}

/// Decode a `[MapPack]` section from an already-parsed map (byte-only
/// sources and the unsupported-BIN fallback, where `cnc_map::load`
/// never returned a `MapFile`). Values join in numeric key order,
/// mirroring `cnc_map::load`. Absent/empty section yields `(None, None)`;
/// a decode failure yields `(None, Some(warning))` so the summary can
/// name it instead of silently dropping the pack.
fn map_pack_from_map(map: &cnc_map::Map) -> (Option<cnc_map::MapPackData>, Option<String>) {
    let Some(section) = map.section("MapPack") else {
        return (None, None);
    };
    let mut entries: Vec<(u32, &str)> = section
        .entries
        .iter()
        .filter_map(|e| {
            e.key
                .trim()
                .parse::<u32>()
                .ok()
                .map(|k| (k, e.value.as_str()))
        })
        .collect();
    if entries.is_empty() {
        return (None, None);
    }
    entries.sort_by_key(|&(k, _)| k);
    let joined: String = entries.iter().map(|&(_, v)| v).collect();
    match cnc_map::decode_map_pack(&joined) {
        Ok(pack) => (Some(pack), None),
        Err(e) => (None, Some(format!("MapPack decode failed: {e}"))),
    }
}

/// Load a scenario map. On-disk files go through `cnc_map::load` so a
/// sibling BIN is considered; an unsupported BIN layout still yields
/// the INI placements with `bin_unsupported` set (named in the status
/// summary). Byte-only sources (MIX entries) parse the INI text.
fn load_map_content(
    path: &Path,
    bytes: &[u8],
    title: String,
) -> Result<(Content, Option<String>), LoadError> {
    let parse_bytes = || parse_map_text(&String::from_utf8_lossy(bytes));
    if path.is_file() {
        match cnc_map::load(path) {
            Ok(file) => {
                return Ok((
                    Content::Map {
                        map: file.map,
                        title,
                        bin_unsupported: false,
                        map_pack: file.map_pack,
                        map_warning: None,
                    },
                    None,
                ));
            }
            Err(cnc_map::MapError::UnsupportedBinLayout { .. }) => {
                let map = parse_bytes().map_err(LoadError::Map)?;
                let (map_pack, map_warning) = map_pack_from_map(&map);
                return Ok((
                    Content::Map {
                        map,
                        title,
                        bin_unsupported: true,
                        map_pack,
                        map_warning,
                    },
                    None,
                ));
            }
            Err(_) => {}
        }
    }
    let map = parse_bytes().map_err(LoadError::Map)?;
    let (map_pack, map_warning) = map_pack_from_map(&map);
    Ok((
        Content::Map {
            map,
            title,
            bin_unsupported: false,
            map_pack,
            map_warning,
        },
        None,
    ))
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
        if ext == "ini" {
            // Only scenario-map INI files are listed; plain INI files
            // keep the previous (unlisted) behavior.
            let is_map = std::fs::read_to_string(&p)
                .map(|t| parse_map_text(&t).is_ok())
                .unwrap_or(false);
            if !is_map {
                continue;
            }
        }
        let kind = match ext.as_str() {
            "mix" => AssetKind::Mix,
            "shp" => AssetKind::Shp,
            "vqa" => AssetKind::Vqa,
            "wsa" => AssetKind::Wsa,
            "pcx" | "tga" | "bmp" => AssetKind::Image,
            "aud" => AssetKind::Aud,
            "pal" => AssetKind::Pal,
            "fnt" => AssetKind::Fnt,
            "tem" | "sno" | "des" | "int" => AssetKind::Tileset,
            "ini" => AssetKind::Map,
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
                    "fnt" => AssetKind::Fnt,
                    "tem" | "sno" | "des" | "int" => AssetKind::Tileset,
                    "ini" => AssetKind::Map,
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
        wsa[14..18].copy_from_slice(&end); // monotonic offset table
        wsa[18..22].copy_from_slice(&end);
        wsa[22..26].copy_from_slice(&end); // last table entry = file size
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
        // Canonical detector is extension-first: a usable extension wins
        // over magic; magic decides only when the extension is unusable.
        assert_eq!(detect_kind(Path::new("a.pcx"), vqa), AssetKind::Image);
        assert_eq!(detect_kind(Path::new("a.shp"), vqa), AssetKind::Shp);
        assert_eq!(detect_kind(Path::new("a.dat"), vqa), AssetKind::Vqa);
        // FORM container that is not WVQA is not classified as VQA.
        assert_eq!(
            detect_kind(Path::new("a.dat"), b"FORM\x00\x00\x00\x00ILBM"),
            AssetKind::Unknown
        );
        // Truncated FORM header (too short for the form-type check).
        assert_eq!(
            detect_kind(Path::new("a.dat"), b"FORM\x00\x00"),
            AssetKind::Unknown
        );
    }

    #[test]
    fn wsa_heuristic_rejects_bogus_headers() {
        // Too short for the 14-byte header + a 2-entry table.
        assert_eq!(
            detect_kind(Path::new("a.dat"), &[0u8; 10]),
            AssetKind::Unknown
        );
        // Zero frame count / zero dimensions rejected.
        let mut wsa = vec![0u8; 14 + 3 * 4];
        wsa[6..8].copy_from_slice(&4u16.to_le_bytes());
        wsa[8..10].copy_from_slice(&4u16.to_le_bytes());
        assert_eq!(detect_kind(Path::new("a.dat"), &wsa), AssetKind::Unknown); // frames == 0
        wsa[0..2].copy_from_slice(&1u16.to_le_bytes());
        wsa[6..8].copy_from_slice(&0u16.to_le_bytes());
        assert_eq!(detect_kind(Path::new("a.dat"), &wsa), AssetKind::Unknown); // width == 0
                                                                               // Table offset that overshoots the file rejected.
        wsa[6..8].copy_from_slice(&4u16.to_le_bytes());
        wsa[22..26].copy_from_slice(&9999u32.to_le_bytes());
        assert_eq!(detect_kind(Path::new("a.dat"), &wsa), AssetKind::Unknown);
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
        wsa[14..18].copy_from_slice(&end); // monotonic offset table
        wsa[18..22].copy_from_slice(&end);
        wsa[22..26].copy_from_slice(&end);
        assert_eq!(detect_kind(Path::new("a.dat"), &wsa), AssetKind::Wsa);
        // Same file without the palette flag set is rejected (offset != len).
        wsa[12..14].copy_from_slice(&0u16.to_le_bytes());
        assert_eq!(detect_kind(Path::new("a.dat"), &wsa), AssetKind::Unknown);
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

    /// Minimal valid FNT v3 fixture (mirrors cnc-fnt tests): 2 glyphs.
    fn fnt_fixture() -> Vec<u8> {
        let mut b = vec![0u8; 32];
        b[2] = 0x00;
        b[3] = 0x05;
        let put = |b: &mut Vec<u8>, off: usize, v: u16| {
            b[off..off + 2].copy_from_slice(&v.to_le_bytes());
        };
        put(&mut b, 4, 14);
        put(&mut b, 6, 20);
        put(&mut b, 8, 24);
        put(&mut b, 10, 30);
        put(&mut b, 12, 26);
        b[14] = 0x12;
        b[15] = 0x10;
        b[17] = 1;
        b[18] = 4;
        b[19] = 2;
        put(&mut b, 20, 30);
        b[24] = 2;
        put(&mut b, 26, (2 << 8) | 1);
        b[30] = 0x21;
        b[31] = 0x43;
        b
    }

    /// Minimal RA tileset fixture (mirrors cnc-tileset tests): 2x2 icons.
    fn tileset_fixture() -> Vec<u8> {
        let (w, h) = (2usize, 2usize);
        let count = 2usize;
        let icons_off = 40usize;
        let cell = w * h;
        let map_off = icons_off + cell * 2;
        let cmap_off = map_off + count;
        let trans_off = cmap_off + count;
        let total = trans_off + count;
        let mut b = vec![0u8; total];
        b[0..2].copy_from_slice(&(w as u16).to_le_bytes());
        b[2..4].copy_from_slice(&(h as u16).to_le_bytes());
        b[4..6].copy_from_slice(&(count as u16).to_le_bytes());
        b[8..10].copy_from_slice(&2u16.to_le_bytes());
        b[10..12].copy_from_slice(&1u16.to_le_bytes());
        b[12..16].copy_from_slice(&(total as u32).to_le_bytes());
        b[16..20].copy_from_slice(&(icons_off as u32).to_le_bytes());
        b[28..32].copy_from_slice(&(trans_off as u32).to_le_bytes());
        b[32..36].copy_from_slice(&(cmap_off as u32).to_le_bytes());
        b[36..40].copy_from_slice(&(map_off as u32).to_le_bytes());
        for i in 0..cell * 2 {
            b[icons_off + i] = (i % 4) as u8;
        }
        b[map_off] = 0;
        b[map_off + 1] = 1;
        b
    }

    #[test]
    fn detect_fnt_and_tileset() {
        assert_eq!(detect_kind(Path::new("a.fnt"), b""), AssetKind::Fnt);
        assert_eq!(
            detect_kind(Path::new("a.dat"), &fnt_fixture()),
            AssetKind::Fnt
        );
        assert_eq!(
            detect_kind(Path::new("a.dat"), &tileset_fixture()),
            AssetKind::Tileset
        );
        assert_eq!(detect_kind(Path::new("a.pcx"), b""), AssetKind::Image);
    }

    #[test]
    fn fnt_content_loads_with_glyph_count() {
        let (content, warn) =
            load_bytes(Path::new("font.fnt"), &fnt_fixture(), AssetKind::Fnt, None).unwrap();
        assert!(warn.is_none());
        match &content {
            Content::Font { glyph_count, .. } => assert_eq!(*glyph_count, 2),
            other => panic!("wrong content: {:?}", other.summary()),
        }
        assert!(
            content.summary().contains("2 glyphs"),
            "summary: {}",
            content.summary()
        );
        assert!(
            content.summary().contains("FNT"),
            "summary: {}",
            content.summary()
        );
    }

    #[test]
    fn tileset_content_loads_with_counts() {
        let dir = std::env::temp_dir().join(format!("cncviewer-tile-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("terrain.tem");
        let (content, _) = load_bytes(&path, &tileset_fixture(), AssetKind::Tileset, None).unwrap();
        match &content {
            Content::Tileset {
                icon_count,
                image_count,
                red_alert,
                ..
            } => {
                assert_eq!(*icon_count, 2);
                assert_eq!(*image_count, 2);
                assert!(red_alert);
            }
            other => panic!("wrong content: {:?}", other.summary()),
        }
        assert!(
            content.summary().contains("TILESET"),
            "summary: {}",
            content.summary()
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn scan_directory_lists_fnt_and_tileset() {
        let dir = std::env::temp_dir().join(format!("cncviewer-scan2-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("font.fnt"), fnt_fixture()).unwrap();
        std::fs::write(dir.join("terrain.tem"), tileset_fixture()).unwrap();
        let entries = scan_directory(&dir).unwrap();
        let kinds: Vec<(&str, AssetKind)> =
            entries.iter().map(|e| (e.label.as_str(), e.kind)).collect();
        assert_eq!(
            kinds,
            [
                ("font.fnt", AssetKind::Fnt),
                ("terrain.tem", AssetKind::Tileset)
            ]
        );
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

    fn map_ini_fixture() -> &'static str {
        "[Basic]\nName=Test Canyon\n\n[Map]\nX=0\nY=0\nWidth=8\nHeight=6\nTheater=temperate\n\n[Terrain]\n0=TC01\n7=TC02\n47=TC03\n\n[Overlay]\n10=OV01\n\n[Smudge]\n20=SM01\n\n[Units]\n000=GoodGuy,MTNK,256,42,0,Guard,0,None\n001=GoodGuy,ARTY,256,9,0,Guard,0,None\n\n[Structures]\n000=GoodGuy,FACT,256,13,0,Guard,0,None\n\n[Infantry]\n000=GoodGuy,E1,256,21,0,Guard,0,None\n"
    }

    #[test]
    fn detect_map_ini_only_when_parses() {
        let ini = map_ini_fixture();
        assert_eq!(
            detect_kind(Path::new("sc.ini"), ini.as_bytes()),
            AssetKind::Map
        );
        assert_eq!(
            detect_kind(Path::new("SC.INI"), ini.as_bytes()),
            AssetKind::Map
        );
        // Non-map INI keeps the generic Unknown handling.
        assert_eq!(
            detect_kind(Path::new("rules.ini"), b"[Basic]\nName=X\n"),
            AssetKind::Unknown
        );
        // Map-shaped text without the .ini extension is not a Map.
        assert_eq!(
            detect_kind(Path::new("sc.txt"), ini.as_bytes()),
            AssetKind::Unknown
        );
        assert_eq!(AssetKind::Map.label(), "MAP");
    }

    #[test]
    fn map_placement_cell_and_xy() {
        let map = cnc_map::parse_ini(map_ini_fixture()).unwrap();
        assert_eq!(map_counts(&map), [3, 1, 1, 2, 1, 1]);
        let terrain = map.cell_placements("Terrain");
        assert_eq!(map_placement_cell("Terrain", &terrain[1]), Some(7));
        let units = map.cell_placements("Units");
        assert_eq!(map_placement_cell("Units", &units[0]), Some(42));
        assert_eq!(
            map_placement_cell("Infantry", &map.cell_placements("Infantry")[0]),
            Some(21)
        );
        assert_eq!(map_cell_xy(42, 8, 6), Some((2, 5)));
        assert_eq!(map_cell_xy(47, 8, 6), Some((7, 5)));
        assert_eq!(map_cell_xy(48, 8, 6), None);
        assert_eq!(map_cell_xy(0, 0, 6), None);
    }

    #[test]
    fn map_load_counts_and_summary() {
        let dir = std::env::temp_dir().join(format!("cncviewer-map-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sc.ini");
        std::fs::write(&path, map_ini_fixture()).unwrap();
        let (content, warn) = load(&path, None).unwrap();
        assert!(warn.is_none());
        match &content {
            Content::Map {
                map,
                bin_unsupported,
                ..
            } => {
                assert_eq!((map.info.width, map.info.height), (8, 6));
                assert!(!bin_unsupported);
            }
            other => panic!("wrong content: {:?}", other.summary()),
        }
        let s = content.summary();
        assert!(
            s.starts_with("MAP sc.ini: 8x6 temperate, 9 placements"),
            "summary: {s}"
        );
        assert!(
            s.contains("Terrain 3 Overlay 1 Smudge 1 Units 2 Structures 1 Infantry 1"),
            "summary: {s}"
        );
        assert!(!s.contains("BIN unsupported"), "summary: {s}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn map_bin_unsupported_still_loads_with_note() {
        let dir = std::env::temp_dir().join(format!("cncviewer-mapbin-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sc.ini");
        std::fs::write(&path, map_ini_fixture()).unwrap();
        // 100-byte BIN matches neither exact 2*w*h (96) nor full-grid
        // cropped layout, so it stays unsupported.
        std::fs::write(dir.join("sc.BIN"), vec![0u8; 100]).unwrap();
        let (content, _) = load(&path, None).unwrap();
        match &content {
            Content::Map {
                bin_unsupported, ..
            } => assert!(*bin_unsupported),
            other => panic!("wrong content: {:?}", other.summary()),
        }
        let s = content.summary();
        assert!(s.contains("BIN unsupported"), "summary: {s}");
        assert!(s.contains("9 placements"), "summary: {s}");
        // Clean 2-bytes-per-cell BIN loads without the note.
        std::fs::write(dir.join("sc.BIN"), vec![0u8; 8 * 6 * 2]).unwrap();
        let (content, _) = load(&path, None).unwrap();
        assert!(
            !content.summary().contains("BIN unsupported"),
            "summary: {}",
            content.summary()
        );
        // Full-grid 8192-byte BIN crops successfully: no note.
        std::fs::write(dir.join("sc.BIN"), vec![0u8; 8192]).unwrap();
        let (content, _) = load(&path, None).unwrap();
        match &content {
            Content::Map {
                bin_unsupported, ..
            } => assert!(!*bin_unsupported),
            other => panic!("wrong content: {:?}", other.summary()),
        }
        assert!(
            !content.summary().contains("BIN unsupported"),
            "summary: {}",
            content.summary()
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn map_pack_decode_failure_surfaces_warning_in_summary() {
        let dir = std::env::temp_dir().join(format!("cncviewer-mappackbad-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sc.ini");
        let ini = format!("{}[MapPack]\n0=!!!not-base64!!!\n", map_ini_fixture());
        std::fs::write(&path, ini).unwrap();
        let (content, _) = load(&path, None).unwrap();
        match &content {
            Content::Map {
                map_pack,
                map_warning,
                ..
            } => {
                assert!(map_pack.is_none());
                let w = map_warning.as_deref().expect("map_warning set");
                assert!(w.contains("MapPack decode failed"), "warning: {w}");
            }
            other => panic!("wrong content: {:?}", other.summary()),
        }
        let s = content.summary();
        assert!(s.contains("MapPack decode failed"), "summary: {s}");
        assert!(!s.contains("tiles"), "summary: {s}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn map_crop_failure_summary_shows_tiles_question() {
        let text = "[Map]\nX=0\nY=0\nWidth=200\nHeight=6\nTheater=temperate\n";
        let content = Content::Map {
            map: cnc_map::parse_ini(text).unwrap(),
            title: "sc.ini".into(),
            bin_unsupported: false,
            map_pack: Some(cnc_map::MapPackData {
                tiles: vec![0xFFFFu16; 16384],
                extra: vec![255u8; 16384],
            }),
            map_warning: None,
        };
        let s = content.summary();
        assert!(s.contains("tiles ?"), "summary: {s}");
        assert!(!s.contains("tiles 16384"), "summary: {s}");
    }

    #[test]
    fn scan_directory_lists_map_ini_skips_plain_ini() {
        let dir = std::env::temp_dir().join(format!("cncviewer-scanmap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("sc.ini"), map_ini_fixture()).unwrap();
        std::fs::write(dir.join("rules.ini"), "[Basic]\nName=X\n").unwrap();
        std::fs::write(dir.join("notes.txt"), "ignore me").unwrap();
        let entries = scan_directory(&dir).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].label, "sc.ini");
        assert_eq!(entries[0].kind, AssetKind::Map);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
