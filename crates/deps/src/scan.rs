//! Root scanning: walk directories for `*.MIX`, build the graph.
//! With `ScanOptions::loose`, non-MIX files also become typed nodes.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use cnc_mix::{crc_name, MixArchive};

use crate::{detect_kind, parse_ini, DepError, EdgeKind, Graph, NodeId, NodeKind, ScanOptions};

/// Max recursion depth for nested MIX archives (outer archive = depth 0).
const MAX_MIX_DEPTH: usize = 3;

/// Scan `root` recursively for `*.MIX` archives and derive the graph.
/// With `opts.loose`, every non-MIX file also becomes a typed node
/// (detail `loose:<path> size=<n>`), registered by `crc_name(file name)`
/// so loose INI references resolve to loose files and MIX entries alike.
pub fn scan_root(root: &Path, opts: &ScanOptions) -> Result<Graph, DepError> {
    if !root.exists() {
        return Err(DepError::Io(format!("{} does not exist", root.display())));
    }
    let mut mix_files = Vec::new();
    let mut loose_files: Vec<PathBuf> = Vec::new();
    let mut visited = HashSet::new();
    if opts.loose {
        let mut all_files = Vec::new();
        collect_all_files(root, &mut all_files, &mut visited);
        all_files.sort();
        for p in all_files {
            if p.extension()
                .and_then(|x| x.to_str())
                .is_some_and(|x| x.eq_ignore_ascii_case("MIX"))
            {
                mix_files.push(p);
            } else {
                loose_files.push(p);
            }
        }
    } else {
        collect_mixes(root, &mut mix_files, &mut visited);
        mix_files.sort();
    }
    let mut g = Graph::default();
    // Dedupe identical archives by (file name, size).
    let mut seen: HashMap<(String, u64), NodeId> = HashMap::new();
    // crc id -> entry node id across all archives (first wins on dupes).
    let mut entry_by_id: HashMap<u32, NodeId> = HashMap::new();
    let mut entry_count = 0usize;
    // INI-looking entry bytes harvested during the first (only) read
    // of each archive; retained until references resolve against the
    // complete entry index. Only INI payloads are kept, never whole
    // archives, and each archive is dropped at the end of its turn.
    let mut ini_entries = Vec::new();

    for path in &mix_files {
        let meta = match std::fs::metadata(path) {
            Ok(m) => m,
            Err(e) => return Err(DepError::Io(format!("{}: {e}", path.display()))),
        };
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let key = (name, meta.len());
        if opts.dedupe_archives && seen.contains_key(&key) {
            continue;
        }
        let archive_node = g.add_node(key.0.clone(), NodeKind::Archive, path.display().to_string());
        if opts.dedupe_archives {
            seen.insert(key, archive_node);
        }

        let archive = match MixArchive::open(path) {
            Ok(a) => a,
            Err(e) => {
                // Unreadable (e.g. encrypted) archive: keep the node,
                // note why, move on.
                g.nodes[archive_node.0 as usize]
                    .detail
                    .push_str(&format!(" [unreadable: {e}]"));
                continue;
            }
        };

        scan_archive_entries(
            &mut g,
            &archive,
            archive_node,
            0,
            &mut entry_by_id,
            &mut entry_count,
            opts,
        );

        if opts.parse_ini {
            collect_ini_entries(&archive, path, &mut ini_entries);
        }
    }

    let mut entry_names: HashMap<u32, String> = HashMap::new();
    if opts.loose {
        scan_loose_files(
            &mut g,
            &loose_files,
            &mut entry_by_id,
            &mut entry_names,
            &mut entry_count,
            &mut ini_entries,
            opts,
        );
    }
    if opts.parse_ini {
        derive_ini_references(&mut g, &entry_by_id, &mut entry_names, &ini_entries);
        derive_palette_edges(&mut g, &entry_by_id, &entry_names);
    }
    if opts.max_entries > 0 && entry_count >= opts.max_entries {
        eprintln!(
            "cncdeps: entry cap {} reached; some entries were not scanned (use --max-entries)",
            opts.max_entries
        );
    }
    Ok(g)
}

fn collect_mixes(dir: &Path, out: &mut Vec<PathBuf>, visited: &mut HashSet<PathBuf>) {
    // Symlink-cycle guard: canonicalize once per directory and skip any
    // directory already visited (a symlink loop would otherwise recurse
    // until stack overflow). Fall back to the raw path if canonicalize
    // fails; read_dir below then handles the error.
    let key = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    if !visited.insert(key) {
        return;
    }
    let rd = match std::fs::read_dir(dir) {
        Ok(rd) => rd,
        // Unreadable subdirectory: skip rather than fail the whole scan.
        Err(_) => return,
    };
    let mut dirs = Vec::new();
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            dirs.push(p);
        } else if p
            .extension()
            .and_then(|x| x.to_str())
            .is_some_and(|x| x.eq_ignore_ascii_case("MIX"))
        {
            out.push(p);
        }
    }
    dirs.sort();
    for d in dirs {
        collect_mixes(&d, out, visited);
    }
}

/// Like `collect_mixes` but collects every file. Same canonicalized
/// visited guard, so symlink loops terminate.
fn collect_all_files(dir: &Path, out: &mut Vec<PathBuf>, visited: &mut HashSet<PathBuf>) {
    let key = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    if !visited.insert(key) {
        return;
    }
    let rd = match std::fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(_) => return,
    };
    let mut dirs = Vec::new();
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            dirs.push(p);
        } else {
            out.push(p);
        }
    }
    dirs.sort();
    for d in dirs {
        collect_all_files(&d, out, visited);
    }
}

/// Add typed nodes for loose files, register each by `crc_name(name)`,
/// and harvest loose INI payloads for reference derivation. Respects
/// `max_entries` (shared with archive entries). Unreadable files are
/// skipped rather than failing the scan.
#[allow(clippy::too_many_arguments)]
fn scan_loose_files(
    g: &mut Graph,
    loose_files: &[PathBuf],
    entry_by_id: &mut HashMap<u32, NodeId>,
    entry_names: &mut HashMap<u32, String>,
    entry_count: &mut usize,
    ini_entries: &mut Vec<IniEntry>,
    opts: &ScanOptions,
) {
    for path in loose_files {
        if opts.max_entries > 0 && *entry_count >= opts.max_entries {
            break;
        }
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if name.is_empty() {
            continue;
        }
        let kind = detect_kind(&name, &bytes);
        let detail = format!("loose:{} size={}", path.display(), bytes.len());
        let node = g.add_node(name.clone(), kind, detail);
        *entry_count += 1;
        let upper = name.to_ascii_uppercase();
        let id = crc_name(&upper);
        entry_by_id.entry(id).or_insert(node);
        entry_names.entry(id).or_insert(upper);
        if opts.parse_ini {
            let is_ini_ext = path
                .extension()
                .and_then(|x| x.to_str())
                .is_some_and(|x| x.eq_ignore_ascii_case("INI"));
            if is_ini_ext || looks_like_ini(&bytes) {
                ini_entries.push(IniEntry {
                    bytes,
                    detail: format!("loose:{}", path.display()),
                });
            }
        }
    }
}

/// Add nodes + Contains edges for one archive's entries. `depth` 0 = the
/// archive as scanned from disk; nested MIX entries recurse while
/// `depth + 1 < MAX_MIX_DEPTH`.
fn scan_archive_entries(
    g: &mut Graph,
    archive: &MixArchive,
    archive_node: NodeId,
    depth: usize,
    entry_by_id: &mut HashMap<u32, NodeId>,
    entry_count: &mut usize,
    opts: &ScanOptions,
) {
    for entry in archive.entries() {
        if opts.max_entries > 0 && *entry_count >= opts.max_entries {
            break;
        }
        *entry_count += 1;
        let bytes = archive.read(entry.id).unwrap_or(&[]);
        let kind = detect_kind("", bytes);
        let label = format!("{:08X}", entry.id);
        let detail = format!(
            "{}:{} offset={} size={}",
            archive.path().display(),
            entry.id,
            entry.offset,
            entry.size
        );
        let node = g.add_node(label, kind, detail);
        g.add_edge(
            archive_node,
            node,
            EdgeKind::Contains,
            format!("offset {}", entry.offset),
        );
        entry_by_id.entry(entry.id).or_insert(node);

        if kind == NodeKind::Archive && depth + 1 < MAX_MIX_DEPTH {
            if let Ok(nested) = MixArchive::from_data(bytes.to_vec()) {
                recurse_entries(
                    g,
                    &nested,
                    archive.path(),
                    &[entry.id],
                    node,
                    depth + 1,
                    entry_by_id,
                    entry_count,
                    opts,
                );
            }
        }
    }
}

/// Recurse through one nested archive level. `chain` is the id path from the
/// root archive to `nested`; append each sub id so every detail is readable
/// regardless of depth.
#[allow(clippy::too_many_arguments)]
fn recurse_entries(
    g: &mut Graph,
    nested: &MixArchive,
    root_path: &Path,
    chain: &[u32],
    outer_node: NodeId,
    depth: usize,
    entry_by_id: &mut HashMap<u32, NodeId>,
    entry_count: &mut usize,
    opts: &ScanOptions,
) {
    for sub in nested.entries() {
        if opts.max_entries > 0 && *entry_count >= opts.max_entries {
            break;
        }
        *entry_count += 1;
        let sub_bytes = nested.read(sub.id).unwrap_or(&[]);
        let kind = detect_kind("", sub_bytes);
        let label = format!("{:08X}", sub.id);
        let mut node_chain = chain.to_vec();
        node_chain.push(sub.id);
        let chain_text = node_chain
            .iter()
            .map(|id| id.to_string())
            .collect::<Vec<_>>()
            .join("!");
        let detail = format!(
            "{}:{} offset={} size={}",
            root_path.display(),
            chain_text,
            sub.offset,
            sub.size
        );
        let node = g.add_node(label, kind, detail);
        g.add_edge(
            outer_node,
            node,
            EdgeKind::Contains,
            format!("nested offset {}", sub.offset),
        );
        entry_by_id.entry(sub.id).or_insert(node);

        if kind == NodeKind::Archive && depth + 1 < MAX_MIX_DEPTH {
            if let Ok(inner) = MixArchive::from_data(sub_bytes.to_vec()) {
                recurse_entries(
                    g,
                    &inner,
                    root_path,
                    &node_chain,
                    node,
                    depth + 1,
                    entry_by_id,
                    entry_count,
                    opts,
                );
            }
        }
    }
}

/// INI-looking entry bytes harvested from an archive during its
/// single read in `scan_root`, before the archive is dropped.
struct IniEntry {
    bytes: Vec<u8>,
    detail: String,
}

/// Copy INI-looking entries out of an already-open archive. Mirrors
/// the old second pass exactly: every top-level entry is considered
/// (regardless of the entry cap), in archive order.
fn collect_ini_entries(archive: &MixArchive, path: &Path, out: &mut Vec<IniEntry>) {
    for entry in archive.entries() {
        let Some(bytes) = archive.read(entry.id) else {
            continue;
        };
        if looks_like_ini(bytes) {
            out.push(IniEntry {
                bytes: bytes.to_vec(),
                detail: format!("{}!{:08X}", path.display(), entry.id),
            });
        }
    }
}

/// Derive INI reference edges: INI text found inside archives yields
/// key nodes whose values resolve (crc_name) to entry ids.
fn derive_ini_references(
    g: &mut Graph,
    entry_by_id: &HashMap<u32, NodeId>,
    entry_names: &mut HashMap<u32, String>,
    ini_entries: &[IniEntry],
) {
    for ini in ini_entries {
        let text = String::from_utf8_lossy(&ini.bytes);
        let mut section = String::new();
        for line in parse_ini(&text) {
            match line {
                crate::IniLine::Section(s) => section = s,
                crate::IniLine::KeyValue(k, v) => {
                    let edge_kind = match k.to_ascii_uppercase().as_str() {
                        "MOVIE" => EdgeKind::Video,
                        "SOUND" | "VOICE" => EdgeKind::Audio,
                        _ => EdgeKind::References,
                    };
                    for tok in split_tokens(&v) {
                        let resolved = resolve_token(&tok, entry_by_id);
                        let Some((target, full_name)) = resolved else {
                            continue;
                        };
                        entry_names.entry(target).or_insert(full_name);
                        let key_label = if section.is_empty() {
                            k.clone()
                        } else {
                            format!("{section}.{k}")
                        };
                        let key_node = g.add_node(key_label, NodeKind::IniKey, ini.detail.clone());
                        if let Some(&target_node) = entry_by_id.get(&target) {
                            g.add_edge(key_node, target_node, edge_kind, k.clone());
                        }
                    }
                }
            }
        }
    }
}

/// Resolve an INI filename token to an entry id: try the token verbatim
/// (it may already carry an extension), then the token plus each known
/// extension. Game INIs reference stems (`movie=INTRO`) while mix ids are
/// crc'd from full names (`INTRO.VQA`).
fn resolve_token(tok: &str, entry_by_id: &HashMap<u32, NodeId>) -> Option<(u32, String)> {
    fn hit(s: String, entry_by_id: &HashMap<u32, NodeId>) -> Option<(u32, String)> {
        let id = crc_name(&s);
        entry_by_id.contains_key(&id).then_some((id, s))
    }
    if let Some(found) = hit(tok.to_string(), entry_by_id) {
        return Some(found);
    }
    for ext in [
        "SHP", "VQA", "WSA", "AUD", "PCX", "TGA", "BMP", "PAL", "MIX", "INI", "TXT",
    ] {
        if let Some(found) = hit(format!("{tok}.{ext}"), entry_by_id) {
            return Some(found);
        }
    }
    None
}

fn split_tokens(v: &str) -> Vec<String> {
    v.split([',', ' ', '\t'])
        .map(|t| t.trim().trim_matches('"').to_ascii_uppercase())
        .filter(|t| {
            !t.is_empty()
                && t.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.')
        })
        .collect()
}

fn looks_like_ini(bytes: &[u8]) -> bool {
    if bytes.is_empty() || bytes.len() > 4 * 1024 * 1024 || bytes.contains(&0) {
        return false;
    }
    let head = &bytes[..bytes.len().min(512)];
    let text = String::from_utf8_lossy(head);
    text.lines().any(|l| {
        let l = l.trim();
        (l.starts_with('[') && l.contains(']'))
            || l.split_once('=').is_some_and(|(k, _)| !k.trim().is_empty())
    })
}

/// Palette convention: link a Palette node to Shape nodes via resolved
/// name prefix — `UNIT.PAL` covers `UNIT*.SHP` (theater convention). Only
/// when a resolvable name for the shape starts with the palette stem
/// (or palette stem minus a theater suffix like TEM/SNO/INT) do we add
/// the edge; otherwise no guess.
fn derive_palette_edges(
    g: &mut Graph,
    entry_by_id: &HashMap<u32, NodeId>,
    entry_names: &HashMap<u32, String>,
) {
    // Only names recovered from INI tokens are known (entry labels are hex
    // ids). Pair a palette with shapes whose stem equals or extends the
    // palette stem, e.g. TANK1.PAL covers TANK1.SHP / TANK1A.SHP.
    let mut shapes: Vec<(NodeId, String)> = Vec::new();
    let mut palettes: Vec<(NodeId, String)> = Vec::new();
    for (entry_id, node_id) in entry_by_id {
        let Some(name) = entry_names.get(entry_id) else {
            continue;
        };
        match g.node(*node_id).map(|n| n.kind) {
            Some(NodeKind::Shape) => shapes.push((*node_id, name.clone())),
            Some(NodeKind::Palette) => palettes.push((*node_id, name.clone())),
            _ => {}
        }
    }
    shapes.sort_by_key(|(id, _)| id.0);
    palettes.sort_by_key(|(id, _)| id.0);
    for (pal_node, pal_name) in &palettes {
        let pal_stem = pal_name
            .split('.')
            .next()
            .unwrap_or("")
            .to_ascii_uppercase();
        if pal_stem.is_empty() {
            continue;
        }
        for (shape_node, shape_name) in &shapes {
            let shape_stem = shape_name
                .split('.')
                .next()
                .unwrap_or("")
                .to_ascii_uppercase();
            if shape_stem == pal_stem || shape_stem.starts_with(&pal_stem) {
                g.add_edge(*shape_node, *pal_node, EdgeKind::Palette, pal_name.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collect_mixes_terminates_on_symlink_loop() {
        #[cfg(unix)]
        {
            let root = std::env::temp_dir().join(format!(
                "cnc_deps_scan_loop_{}_{}",
                std::process::id(),
                "collect_mixes_terminates_on_symlink_loop"
            ));
            let _ = std::fs::remove_dir_all(&root);
            let sub = root.join("sub");
            std::fs::create_dir_all(&sub).unwrap();
            std::fs::write(root.join("a.MIX"), b"").unwrap();
            std::fs::write(sub.join("b.MIX"), b"").unwrap();
            std::os::unix::fs::symlink(&root, sub.join("loop")).unwrap();
            std::os::unix::fs::symlink(&sub, root.join("again")).unwrap();

            let mut out = Vec::new();
            let mut visited = HashSet::new();
            collect_mixes(&root, &mut out, &mut visited);

            let _ = std::fs::remove_dir_all(&root);
            assert_eq!(out.len(), 2, "each MIX found once despite loops: {out:?}");
        }
    }

    #[test]
    fn loose_scan_typed_nodes_and_ini_refs_nonloose_unchanged() {
        let root = std::env::temp_dir().join(format!(
            "cnc_deps_scan_loose_{}_{}",
            std::process::id(),
            "loose_scan"
        ));
        let _ = std::fs::remove_dir_all(&root);
        let sub = root.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(root.join("RULES.INI"), b"[Sounds]\nboom=BOOM\ntank=TANK1\n").unwrap();
        std::fs::write(root.join("TANK1.SHP"), b"synthetic shp").unwrap();
        std::fs::write(root.join("BOOM.AUD"), b"synthetic aud").unwrap();
        cnc_mix::create(
            &sub.join("INNER.MIX"),
            &[("DEEP.SHP".to_string(), b"deep".to_vec())],
        )
        .unwrap();

        let loose_opts = ScanOptions {
            loose: true,
            ..Default::default()
        };
        let g = scan_root(&root, &loose_opts).unwrap();
        let by_label = |label: &str| g.nodes.iter().find(|n| n.label == label);
        let shp = by_label("TANK1.SHP").expect("loose SHP node");
        assert_eq!(shp.kind, NodeKind::Shape);
        assert!(shp.detail.starts_with("loose:"), "detail: {}", shp.detail);
        let aud = by_label("BOOM.AUD").expect("loose AUD node");
        assert_eq!(aud.kind, NodeKind::Audio);
        assert!(by_label("RULES.INI").is_some(), "loose INI node");
        assert!(by_label("INNER.MIX").is_some(), "nested MIX archive node");
        let deep_id = format!("{:08X}", crc_name("DEEP.SHP"));
        assert!(
            by_label(&deep_id).is_some(),
            "MIX entry recursed in loose mode"
        );
        let has_ref = |from_label: &str, to: NodeId| {
            g.nodes.iter().filter(|n| n.label == from_label).any(|k| {
                g.edges
                    .iter()
                    .any(|e| e.from == k.id && e.to == to && e.kind == EdgeKind::References)
            })
        };
        assert!(
            has_ref("Sounds.boom", aud.id),
            "INI->loose AUD References edge"
        );
        assert!(
            has_ref("Sounds.tank", shp.id),
            "INI->loose SHP References edge"
        );

        let g2 = scan_root(&root, &ScanOptions::default()).unwrap();
        assert!(
            g2.nodes.iter().all(|n| n.label != "TANK1.SHP"),
            "non-loose: no loose SHP"
        );
        assert!(
            g2.nodes.iter().all(|n| n.label != "BOOM.AUD"),
            "non-loose: no loose AUD"
        );
        assert!(
            g2.nodes.iter().all(|n| n.label != "RULES.INI"),
            "non-loose: no loose INI"
        );
        assert!(
            g2.nodes.iter().any(|n| n.label == "INNER.MIX"),
            "non-loose: MIX still scanned"
        );
        assert!(
            g2.nodes.iter().all(|n| n.kind != NodeKind::IniKey),
            "non-loose: no loose INI keys"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
