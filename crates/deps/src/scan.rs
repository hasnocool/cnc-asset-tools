//! Root scanning: walk directories for `*.MIX`, build the graph.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use cnc_mix::{crc_name, MixArchive};

use crate::{detect_kind, parse_ini, DepError, EdgeKind, Graph, NodeId, NodeKind, ScanOptions};

/// Max recursion depth for nested MIX archives (outer archive = depth 0).
const MAX_MIX_DEPTH: usize = 3;

/// Scan `root` recursively for `*.MIX` archives and derive the graph.
pub fn scan_root(root: &Path, opts: &ScanOptions) -> Result<Graph, DepError> {
    if !root.exists() {
        return Err(DepError::Io(format!("{} does not exist", root.display())));
    }
    let mut mix_files = Vec::new();
    let mut visited = HashSet::new();
    collect_mixes(root, &mut mix_files, &mut visited);
    mix_files.sort();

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

    if opts.parse_ini {
        let mut entry_names: HashMap<u32, String> = HashMap::new();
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
            .map_or(false, |x| x.eq_ignore_ascii_case("MIX"))
        {
            out.push(p);
        }
    }
    dirs.sort();
    for d in dirs {
        collect_mixes(&d, out, visited);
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
    path: PathBuf,
    entry_id: u32,
    bytes: Vec<u8>,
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
                path: path.to_path_buf(),
                entry_id: entry.id,
                bytes: bytes.to_vec(),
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
                        let key_node = g.add_node(
                            key_label,
                            NodeKind::IniKey,
                            format!("{}!{:08X}", ini.path.display(), ini.entry_id),
                        );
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
            || l.split_once('=')
                .map_or(false, |(k, _)| !k.trim().is_empty())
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
}
