//! Asset dependency graph for C&C Remastered: MIX containment, INI
//! references, palette conventions, audio/video mapping.
//!
//! Reference derivation rules (deterministic, documented per contract):
//!
//! 1. Every `*.MIX` file found becomes an [`NodeKind::Archive`] node;
//!    each index entry gets a node with a `Contains` edge (label =
//!    `offset:0xID`).
//! 2. Typed entry nodes: `entry` nodes whose bytes are sniffed get their
//!    kind upgraded to the detected type (`Shape`, `Audio`, `Video`,
//!    `Image`, `Palette`) — the entry node *is* the typed node, so no
//!    extra indirection edge exists.
//! 3. Name resolution: filename tokens are collected from parsed INI
//!    content (`key=value` values and comma-separated value lists) and
//!    matched against entry ids via `crc_name(name) == entry.id`. One
//!    [`NodeKind::IniKey`] node is created only for keys whose value
//!    actually resolves to an existing entry (avoids noise). Key node
//!    label is `SECTION.KEY`; the `References` edge points INI key node
//!    → target entry node.
//! 4. `movie=`, `sound=`, `voice=`, `image=` keys yield edges with the
//!    matching [`EdgeKind`] (`Video`, `Audio`, `Audio`, `References`)
//!    based on the *resolved target's* detected kind; other resolvable
//!    keys use `References`. (A `voice` file is audio.)
//! 5. Palette convention: a `.PAL` entry gets a `Palette` edge to a
//!    `.SHP` entry when the palette's stem is a prefix of the shape's
//!    stem (e.g. `UNIT.PAL` ↔ `UNITTEM.SHP` uses the `UNIT` prefix) or
//!    the palette name appears in the shape's name. No guess beyond
//!    documented convention.
//!
//! Nested MIX entries: when a MIX entry itself sniffs as MIX, it is
//! opened (from the outer archive's bytes written to a temp file) and
//! recursed up to depth 3, with `Contains` edges from the outer entry
//! node.

mod diff;
mod export;
mod options;
mod scan;

pub use diff::{diff_graphs, ChangedNode, DiffEdge, DiffNode, EdgeKindDelta, GraphDiff};

pub use export::{from_json, to_dot, to_json, to_mermaid, to_tree};
pub use options::ScanOptions;
pub use scan::scan_root;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::path::Path;

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Graph model
// ---------------------------------------------------------------------------

/// Opaque node identifier (index into `Graph::nodes`, but treat as opaque).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub struct NodeId(pub u32);

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
pub enum NodeKind {
    Archive,
    Entry,
    IniSection,
    IniKey,
    Image,
    Shape,
    Audio,
    Video,
    Palette,
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Node {
    pub id: NodeId,
    pub label: String,
    pub kind: NodeKind,
    pub detail: String,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
pub enum EdgeKind {
    Contains,
    References,
    Palette,
    Audio,
    Video,
    Remap,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Edge {
    pub from: NodeId,
    pub to: NodeId,
    pub kind: EdgeKind,
    pub label: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Graph {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
}

/// One directed incidence entry in a [`Graph::adjacency`] index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adjacent {
    pub kind: EdgeKind,
    /// Far endpoint of the edge.
    pub far: NodeId,
    /// `true` when the indexed node is the edge's `from` endpoint,
    /// `false` when it is the `to` endpoint. A self-loop yields both
    /// an outgoing and an incoming entry.
    pub outgoing: bool,
    pub label: String,
}

/// Aggregate counts per node kind / edge kind.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GraphStats {
    pub nodes: usize,
    pub edges: usize,
    pub by_kind: BTreeMap<NodeKind, usize>,
    pub edges_by_kind: BTreeMap<EdgeKind, usize>,
}

impl Graph {
    /// Append a node, returning its id (= current node count).
    pub fn add_node(
        &mut self,
        label: impl Into<String>,
        kind: NodeKind,
        detail: impl Into<String>,
    ) -> NodeId {
        let id = NodeId(self.nodes.len() as u32);
        self.nodes.push(Node {
            id,
            label: label.into(),
            kind,
            detail: detail.into(),
        });
        id
    }

    /// Append an edge between existing node ids.
    pub fn add_edge(&mut self, from: NodeId, to: NodeId, kind: EdgeKind, label: impl Into<String>) {
        self.edges.push(Edge {
            from,
            to,
            kind,
            label: label.into(),
        });
    }

    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(id.0 as usize)
    }

    /// All edges touching `id` (either direction) with the far node.
    ///
    /// O(E) per call: scans every edge. For repeated walks (BFS,
    /// subgraph, multi-node queries) build [`Graph::adjacency`] once
    /// (O(N+E)) and walk the index instead.
    pub fn neighbors(&self, id: NodeId) -> impl Iterator<Item = (&Edge, &Node)> {
        self.edges.iter().filter_map(move |e| {
            let far = if e.from == id {
                e.to
            } else if e.to == id {
                e.from
            } else {
                return None;
            };
            self.node(far).map(|n| (e, n))
        })
    }

    /// Adjacency index: every node mapped to its incident edges in
    /// both directions (see [`Adjacent`]). Built in O(N+E); entries
    /// per node preserve edge order. Edges whose endpoints are not
    /// present in `nodes` are skipped, matching [`Graph::neighbors`].
    pub fn adjacency(&self) -> HashMap<NodeId, Vec<Adjacent>> {
        let mut adj = HashMap::new();
        for n in &self.nodes {
            adj.insert(n.id, Vec::new());
        }
        for e in &self.edges {
            if self.node(e.from).is_none() || self.node(e.to).is_none() {
                continue;
            }
            adj.entry(e.from).or_default().push(Adjacent {
                kind: e.kind,
                far: e.to,
                outgoing: true,
                label: e.label.clone(),
            });
            adj.entry(e.to).or_default().push(Adjacent {
                kind: e.kind,
                far: e.from,
                outgoing: false,
                label: e.label.clone(),
            });
        }
        adj
    }

    pub fn stats(&self) -> GraphStats {
        let mut st = GraphStats {
            nodes: self.nodes.len(),
            edges: self.edges.len(),
            ..Default::default()
        };
        for n in &self.nodes {
            *st.by_kind.entry(n.kind).or_default() += 1;
        }
        for e in &self.edges {
            *st.edges_by_kind.entry(e.kind).or_default() += 1;
        }
        st
    }

    /// Sub-graph within `depth` hops of any root (edges traversed in both
    /// directions, BFS). Node ids are renumbered from 0; edges follow.
    pub fn subgraph(&self, roots: &[NodeId], depth: usize) -> Graph {
        let adj = self.adjacency();
        let mut frontier: HashSet<NodeId> = roots
            .iter()
            .copied()
            .filter(|r| self.node(*r).is_some())
            .collect();
        let mut kept: HashSet<NodeId> = frontier.clone();
        for _ in 0..depth {
            let mut next = HashSet::new();
            for id in &frontier {
                if let Some(edges) = adj.get(id) {
                    for a in edges {
                        next.insert(a.far);
                    }
                }
            }
            frontier = next.difference(&kept).copied().collect();
            kept.extend(next);
        }
        let mut remap: HashMap<NodeId, NodeId> = HashMap::new();
        let mut out = Graph::default();
        for (id, n) in self.nodes.iter().enumerate() {
            let id = NodeId(id as u32);
            if kept.contains(&id) {
                let new_id = out.add_node(n.label.clone(), n.kind, n.detail.clone());
                remap.insert(id, new_id);
            }
        }
        for e in &self.edges {
            if let (Some(f), Some(t)) = (remap.get(&e.from), remap.get(&e.to)) {
                out.add_edge(*f, *t, e.kind, e.label.clone());
            }
        }
        out
    }
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug)]
pub enum DepError {
    Io(String),
    Mix(String),
    Json(String),
    BadGraph(String),
}

impl fmt::Display for DepError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DepError::Io(m) => write!(f, "io: {m}"),
            DepError::Mix(m) => write!(f, "mix: {m}"),
            DepError::Json(m) => write!(f, "json: {m}"),
            DepError::BadGraph(m) => write!(f, "bad graph: {m}"),
        }
    }
}

impl std::error::Error for DepError {}

impl From<std::io::Error> for DepError {
    fn from(e: std::io::Error) -> Self {
        DepError::Io(e.to_string())
    }
}

impl From<cnc_mix::MixError> for DepError {
    fn from(e: cnc_mix::MixError) -> Self {
        DepError::Mix(e.to_string())
    }
}

// ---------------------------------------------------------------------------
// INI parsing (minimal, local)
// ---------------------------------------------------------------------------

/// One parsed INI line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IniLine {
    Section(String),
    KeyValue(String, String),
}

/// Strip a `;` comment, trim whitespace, classify the line.
pub fn parse_ini_line(line: &str) -> Option<IniLine> {
    let line = line.split(';').next().unwrap_or("").trim();
    if line.is_empty() {
        return None;
    }
    if let Some(rest) = line.strip_prefix('[') {
        let name = rest.strip_suffix(']')?.trim();
        if name.is_empty() {
            return None;
        }
        return Some(IniLine::Section(name.to_string()));
    }
    let (k, v) = line.split_once('=')?;
    let k = k.trim();
    if k.is_empty() {
        return None;
    }
    Some(IniLine::KeyValue(k.to_string(), v.trim().to_string()))
}

/// Parse whole INI text into lines in order.
pub fn parse_ini(text: &str) -> Vec<IniLine> {
    text.lines().filter_map(parse_ini_line).collect()
}

/// Extract candidate filename tokens from parsed INI text: values that
/// look like file names (word chars, optional extension), split on commas
/// and whitespace. Uppercased for case-insensitive `crc_name` matching.
pub fn ini_filename_tokens(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in parse_ini(text) {
        if let IniLine::KeyValue(_k, v) = line {
            for tok in v.split([',', ' ', '\t']) {
                let t = tok.trim().trim_matches('"');
                if t.is_empty() {
                    continue;
                }
                // Filename heuristic: [A-Z0-9_\-] body plus optional dot
                // extension. Excludes pure numbers and sentence text.
                let t = t.to_ascii_uppercase();
                if t.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.')
                {
                    out.push(t);
                }
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Kind detection
// ---------------------------------------------------------------------------

/// Detect node kind by magic bytes first, then name extension.
///
/// MIX sniffing validates the header against the file length: a classic
/// MIX's `u32 total size` field equals its own file size and must cover
/// the index, so text/data files whose first bytes merely look nonzero
/// are rejected.
/// Structural SHP check: the `frames + 2` 8-byte entry table must fit and
/// every frame row must carry a known compression code (0x80 LCW, 0x40 XOR
/// base, 0x20 XOR chain) with an in-file offset.
fn shp_layout_plausible(bytes: &[u8], frames: usize) -> bool {
    let table_end = match 14usize.checked_add((frames + 2) * 8) {
        Some(v) if v <= bytes.len() => v,
        _ => return false,
    };
    for i in 0..frames {
        let o = 14 + i * 8;
        let v = u32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]]);
        let fmt = (v >> 24) as u8;
        let off = (v & 0x00FF_FFFF) as usize;
        if !matches!(fmt, 0x80 | 0x40 | 0x20) || off < table_end || off >= bytes.len() {
            return false;
        }
    }
    true
}

/// Canonical format detector for all frontends (CLI `inspect`, asset
/// viewer, dep viewer preview): frontends delegate here and map
/// [`NodeKind`] to their local kind enums, refining only distinctions
/// this enum collapses (VQA vs WSA, PCX/TGA/BMP, FNT, tileset) where
/// their output needs them. Fix detection here once, not per frontend.
///
/// Note: the 8x8 bitmap font tables in `gui/src/font.rs` and
/// `depgui/src/font.rs` are intentionally NOT unified: the two renderers
/// use different bit orders, so sharing the tables would change glyphs.
pub fn detect_kind(name: &str, bytes: &[u8]) -> NodeKind {
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_uppercase())
        .unwrap_or_default();
    match ext.as_str() {
        "MIX" => return NodeKind::Archive,
        "SHP" => return NodeKind::Shape,
        "VQA" | "WSA" => return NodeKind::Video,
        "AUD" => return NodeKind::Audio,
        "PCX" | "TGA" | "BMP" => return NodeKind::Image,
        "PAL" | "PALETTE" => return NodeKind::Palette,
        "INI" | "TXT" | "MAP" => return NodeKind::Other,
        _ => {}
    }
    if bytes.len() >= 6 {
        let first = u16::from_le_bytes([bytes[0], bytes[1]]);
        let total = u32::from_le_bytes([bytes[2], bytes[3], bytes[4], bytes[5]]);
        // Classic MIX: count > 0 and declared total size equals the byte
        // length exactly (cnc_mix::create writes total = file size), so
        // text/data almost never collides. Newer MIX: leading 0, count>0.
        let index_end = 6usize.saturating_add(12 * first as usize);
        let classic =
            first > 0 && index_end <= bytes.len() && total as usize == bytes.len() - index_end;
        // Newer header: 0,0 then u16 flags, u16 count, u32 data size.
        let newer = first == 0 && bytes.len() >= 10 && {
            let flags = u16::from_le_bytes([bytes[2], bytes[3]]);
            let count = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
            let size = u32::from_le_bytes([bytes[6], bytes[7], bytes[8], bytes[9]]) as usize;
            let index_end = 10usize.saturating_add(12 * count);
            let digest = if flags & 0x0001 != 0 { 20 } else { 0 };
            flags & 0x0004 == 0
                && count > 0
                && index_end <= bytes.len()
                && size == bytes.len() - index_end - digest
        };
        // Encrypted newer archive: only the 4-byte plain probe is readable;
        // the rest (key, count/size, index) is ciphertext, so presence of the
        // encrypted flag is the only signature available to a scanner.
        let encrypted = first == 0 && bytes.len() >= 4 && {
            let flags = u16::from_le_bytes([bytes[2], bytes[3]]);
            flags & 0x0002 != 0 && flags & !0x0003 == 0
        };
        if classic || newer || encrypted {
            return NodeKind::Archive;
        }
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"FORM" && &bytes[8..12] == b"WVQA" {
        return NodeKind::Video;
    }
    if bytes.starts_with(b"VQHD") {
        return NodeKind::Video;
    }
    // C&C/RA FNT v3 signature (always 00 05 0e 00 14 00 after the size).
    if bytes.len() >= 20
        && bytes[2..4] == [0x00, 0x05]
        && bytes[4..6] == [0x0E, 0x00]
        && bytes[6..8] == [0x14, 0x00]
        && bytes[14..16] == [0x12, 0x10]
    {
        return NodeKind::Image;
    }
    if bytes.len() >= 128
        && bytes[0] == 0x0A
        && matches!(bytes[1], 0 | 2 | 3 | 4 | 5)
        && matches!(bytes[2], 0 | 1)
    {
        return NodeKind::Image;
    }
    if bytes.len() >= 2 && &bytes[0..2] == b"BM" {
        return NodeKind::Image;
    }
    if bytes.len() >= 18 && &bytes[bytes.len() - 18..] == b"TRUEVISION-XFILE.\0" {
        return NodeKind::Image;
    }
    // Westwood AUD: u16 sample rate, i32 data size, codec byte 11.
    if bytes.len() >= 12 {
        let rate = u16::from_le_bytes([bytes[0], bytes[1]]);
        let data_size = u32::from_le_bytes([bytes[2], bytes[3], bytes[4], bytes[5]]);
        if (4000..=48000).contains(&rate)
            && data_size > 0
            && data_size as usize <= bytes.len().saturating_sub(12)
            && matches!(bytes[11], 0 | 1 | 99)
        {
            return NodeKind::Audio;
        }
    }
    // SHP and WSA share the frames/x/y/w/h header; WSA's offset table ends
    // at the file end (plus optional palette), SHP's entry table is 8-byte.
    if bytes.len() >= 14 {
        let frames = u16::from_le_bytes([bytes[0], bytes[1]]) as usize;
        let w = u16::from_le_bytes([bytes[6], bytes[7]]) as usize;
        let h = u16::from_le_bytes([bytes[8], bytes[9]]) as usize;
        if frames > 0 && w > 0 && h > 0 && w <= 2048 && h <= 2048 {
            let n = frames + 2;
            if let Some(table_end) = 14usize.checked_add(n * 4) {
                if table_end <= bytes.len() {
                    let mut prev = 0usize;
                    let mut monotonic = true;
                    for i in 0..n {
                        let o = 14 + i * 4;
                        let off = u32::from_le_bytes([
                            bytes[o],
                            bytes[o + 1],
                            bytes[o + 2],
                            bytes[o + 3],
                        ]) as usize;
                        if off < table_end || off > bytes.len() + 768 || (i > 0 && off < prev) {
                            monotonic = false;
                            break;
                        }
                        prev = off;
                    }
                    let flags = u16::from_le_bytes([bytes[12], bytes[13]]);
                    let pal = if flags & 1 != 0 { 768 } else { 0 };
                    if monotonic && (prev == bytes.len() || prev + pal == bytes.len()) {
                        return NodeKind::Video;
                    }
                }
            }
            if shp_layout_plausible(bytes, frames) {
                return NodeKind::Shape;
            }
        }
    }
    // C&C / Red Alert 24x24 terrain tileset (icon map + indexed images).
    if cnc_tileset::sniff(bytes) {
        return NodeKind::Image;
    }
    // Raw Westwood palette: exactly 256 RGB triplets, no header.
    if bytes.len() == 768 {
        return NodeKind::Palette;
    }
    NodeKind::Entry
}

// ---------------------------------------------------------------------------
// Tests (synthetic fixtures only)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn tmpdir(name: &str) -> PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let mut p = std::env::temp_dir();
        p.push(format!(
            "cnc-deps-test-{}-{}-{name}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    /// Minimal valid classic MIX via cnc_mix::create.
    fn make_mix(path: &Path, entries: &[(String, Vec<u8>)]) {
        cnc_mix::create(path, entries).unwrap();
    }

    fn lcw_literal(data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < data.len() {
            let n = (data.len() - i).min(63);
            out.push(0x80 | n as u8);
            out.extend_from_slice(&data[i..i + n]);
            i += n;
        }
        out.push(0x80);
        out
    }

    fn shp_bytes() -> Vec<u8> {
        // One 4x4 SHP frame, LCW literal compressed.
        let frames = 1usize;
        let table = 14 + (frames + 2) * 8;
        let blob = lcw_literal(&[1u8; 16]);
        let mut v = Vec::new();
        v.extend_from_slice(&(frames as u16).to_le_bytes());
        v.extend_from_slice(&[0u8; 4]); // x, y
        v.extend_from_slice(&4u16.to_le_bytes());
        v.extend_from_slice(&4u16.to_le_bytes());
        v.extend_from_slice(&16u16.to_le_bytes()); // delta size
        v.extend_from_slice(&0u16.to_le_bytes()); // flags
        v.extend_from_slice(&((table as u32) | (0x80 << 24)).to_le_bytes());
        v.extend_from_slice(&0u32.to_le_bytes());
        v.extend_from_slice(&((table + blob.len()) as u32).to_le_bytes());
        v.extend_from_slice(&0u32.to_le_bytes());
        v.extend_from_slice(&[0u8; 8]);
        v.extend_from_slice(&blob);
        v
    }

    fn aud_bytes() -> Vec<u8> {
        // 22050 Hz mono IMA: header + one 0xDEAF chunk with 4 payload bytes.
        let payload = [0x00u8, 0x11, 0x22, 0x33];
        let mut v = Vec::new();
        v.extend_from_slice(&22050u16.to_le_bytes());
        let data_size = (8 + payload.len()) as u32;
        v.extend_from_slice(&data_size.to_le_bytes());
        v.extend_from_slice(&((payload.len() * 2) as u32).to_le_bytes());
        v.push(0); // flags
        v.push(99); // IMA ADPCM
        v.extend_from_slice(&(payload.len() as u16).to_le_bytes());
        v.extend_from_slice(&((payload.len() * 2) as u16).to_le_bytes());
        v.extend_from_slice(&0xDEAFu32.to_le_bytes());
        v.extend_from_slice(&payload);
        v
    }

    fn pal_bytes() -> Vec<u8> {
        vec![0u8; 768]
    }

    fn ini_text() -> String {
        // Rules-shaped INI: movie/sound/image keys referencing entry names.
        "[Basics]\nFree=yes\n[Waypoints]\nnums=1\n[Sounds]\n;\nintro=INTROVQA\nmovie=INTROVQA\nsound=SOUND1\nboom=SOUND1\ntank=TANK1\npic=PCXPIC\n[Graphics]\npal=TANK1.PAL\n".to_string()
    }

    /// Build root with: outer.mix containing (GAME.INI, TANK1.SHP,
    /// SOUND1.AUD, INTROVQA.VQA-magic? use .VQA name, PCXPIC.PCX, UNIT.PAL)
    /// plus nested.mix embedded inside outer.mix (nested.mmix containing
    /// DEEP.SHP) to test depth-2 recursion.
    fn build_fixture() -> PathBuf {
        let dir = tmpdir("fixture");
        // Simple VQA-ish: name extension drives detection anyway, but give
        // it the FORM-like header? detect_kind uses extension first, so a
        // dummy payload with .VQA name is fine and stays synthetic.
        let vqa = b"FORM\x00\x00\x00\x04WVQA".to_vec();
        let mut pcx: Vec<u8> = vec![0u8; 128];
        pcx[0] = 0x0A;
        pcx[1] = 5;
        pcx[2] = 1;
        let ini = ini_text().into_bytes();

        let nested_entries: Vec<(String, Vec<u8>)> = vec![("DEEP.SHP".into(), shp_bytes())];
        let nested_path = dir.join("nested.tmp.mix");
        make_mix(&nested_path, &nested_entries);
        let nested_bytes = std::fs::read(&nested_path).unwrap();
        let _ = std::fs::remove_file(&nested_path);

        let outer_entries: Vec<(String, Vec<u8>)> = vec![
            ("GAME.INI".into(), ini),
            ("TANK1.SHP".into(), shp_bytes()),
            ("SOUND1.AUD".into(), aud_bytes()),
            ("INTROVQA.VQA".into(), vqa),
            ("PCXPIC.PCX".into(), pcx),
            ("TANK1.PAL".into(), pal_bytes()),
            ("NESTED.MIX".into(), nested_bytes),
        ];
        let mix_path = dir.join("OUTER.MIX");
        make_mix(&mix_path, &outer_entries);
        dir
    }

    #[test]
    fn scan_containment_and_types() {
        let dir = build_fixture();
        let g = scan_root(&dir, &ScanOptions::default()).unwrap();
        // Archive node.
        // Two Archive nodes: the outer file and the nested MIX entry.
        let arch: Vec<_> = g
            .nodes
            .iter()
            .filter(|n| n.kind == NodeKind::Archive)
            .collect();
        assert_eq!(arch.len(), 2, "outer + nested archive: {:?}", g.stats());
        assert!(arch.iter().any(|n| n.label == "OUTER.MIX"));
        // Contains edges: 7 outer entries + 1 entry inside the nested MIX.
        let contains = g
            .edges
            .iter()
            .filter(|e| e.kind == EdgeKind::Contains)
            .count();
        assert_eq!(contains, 8, "contains edges: {contains}");
        // Typed nodes: shape, audio, video, image, palette, nested archive.
        for (kind, want) in [
            (NodeKind::Shape, 2), // TANK1.SHP + DEEP.SHP (nested)
            (NodeKind::Audio, 1),
            (NodeKind::Video, 1),
            (NodeKind::Image, 1),
            (NodeKind::Palette, 1),
        ] {
            let got = g.nodes.iter().filter(|n| n.kind == kind).count();
            assert_eq!(got, want, "kind {kind:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ini_references_and_crc_resolution() {
        let dir = build_fixture();
        let g = scan_root(&dir, &ScanOptions::default()).unwrap();
        // ini key nodes for keys whose values resolved.
        let keys: Vec<&Node> = g
            .nodes
            .iter()
            .filter(|n| n.kind == NodeKind::IniKey)
            .collect();
        let labels: Vec<&str> = keys.iter().map(|n| n.label.as_str()).collect();
        assert!(labels.contains(&"Sounds.intro"), "keys: {labels:?}");
        assert!(labels.contains(&"Sounds.boom"), "keys: {labels:?}");
        assert!(labels.contains(&"Sounds.tank"), "keys: {labels:?}");
        assert!(labels.contains(&"Sounds.pic"), "keys: {labels:?}");
        // Unresolvable value `yes` must not produce a key node.
        assert!(
            !labels.iter().any(|l| l.contains("Free")),
            "keys: {labels:?}"
        );
        // movie -> Video edge kind; sound -> Audio edge kind.
        let has_video_edge = g.edges.iter().any(|e| e.kind == EdgeKind::Video);
        let has_audio_edge = g.edges.iter().any(|e| e.kind == EdgeKind::Audio);
        assert!(has_video_edge, "movie= yields Video edge");
        assert!(has_audio_edge, "sound= yields Audio edge");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn crc_resolution_matches_entry_id() {
        // Direct check: crc_name("TANK1.SHP") equals some entry id, and the
        // INI token TANK1 resolves via crc_name("TANK1")? No — INI tokens
        // are stems; entry ids are crc of full names. The scan matches
        // token directly; here we assert full-name matching works.
        let id = cnc_mix::crc_name("TANK1.SHP");
        let dir = build_fixture();
        let g = scan_root(&dir, &ScanOptions::default()).unwrap();
        assert!(
            g.nodes.iter().any(|n| n.label == format!("{id:08X}")),
            "entry node for TANK1.SHP id {id:08X} exists"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nested_mix_recursed() {
        let dir = build_fixture();
        let g = scan_root(&dir, &ScanOptions::default()).unwrap();
        // NESTED.MIX entry node kind Archive, with a Contains child DEEP.SHP.
        // Find the entry node whose detail mentions OUTER.MIX and whose kind
        // is Archive, then its children.
        let nested_arch: Vec<&Node> = g
            .nodes
            .iter()
            .filter(|n| n.kind == NodeKind::Archive && n.detail.contains("OUTER.MIX:"))
            .collect();
        assert_eq!(nested_arch.len(), 1, "nested archive entry node");
        let nid = nested_arch[0].id;
        let kids: Vec<&Node> = g.neighbors(nid).map(|(_, n)| n).collect();
        assert!(
            kids.iter().any(|n| n.kind == NodeKind::Shape),
            "nested shape found"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn json_roundtrip() {
        let dir = build_fixture();
        let g = scan_root(&dir, &ScanOptions::default()).unwrap();
        let text = to_json(&g);
        let g2 = from_json(&text).unwrap();
        assert_eq!(g.nodes.len(), g2.nodes.len());
        assert_eq!(g.edges.len(), g2.edges.len());
        for (a, b) in g.nodes.iter().zip(g2.nodes.iter()) {
            assert_eq!(a.id, b.id);
            assert_eq!(a.label, b.label);
            assert_eq!(a.kind, b.kind);
            assert_eq!(a.detail, b.detail);
        }
        for (a, b) in g.edges.iter().zip(g2.edges.iter()) {
            assert_eq!(a.from, b.from);
            assert_eq!(a.to, b.to);
            assert_eq!(a.kind, b.kind);
            assert_eq!(a.label, b.label);
        }
        // And the roundtrip is stable (same JSON out).
        assert_eq!(to_json(&g2), text);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cycle_safe_tree() {
        let mut g = Graph::default();
        let a = g.add_node("A", NodeKind::Archive, "");
        let b = g.add_node("B", NodeKind::Entry, "");
        g.add_edge(a, b, EdgeKind::Contains, "");
        g.add_edge(b, a, EdgeKind::Contains, "back");
        let t = to_tree(&g, a, 10);
        assert!(t.contains("(cycle)"), "tree detects cycle:\n{t}");
        // Terminates (test completing is the assertion).
        let t2 = to_tree(&g, a, 1);
        assert!(!t2.contains("back"), "depth respected");
    }

    #[test]
    fn subgraph_depth() {
        let mut g = Graph::default();
        let a = g.add_node("A", NodeKind::Archive, "");
        let b = g.add_node("B", NodeKind::Entry, "");
        let c = g.add_node("C", NodeKind::Entry, "");
        let d = g.add_node("D", NodeKind::Entry, "");
        g.add_edge(a, b, EdgeKind::Contains, "");
        g.add_edge(b, c, EdgeKind::Contains, "");
        g.add_edge(c, d, EdgeKind::Contains, "");
        let sg = g.subgraph(&[a], 2);
        assert_eq!(sg.nodes.len(), 3, "A,B,C within depth 2");
        assert_eq!(sg.edges.len(), 2);
        // Node ids renumbered from 0.
        assert_eq!(sg.nodes[0].id, NodeId(0));
        // All edges must stay within the subgraph.
        for e in &sg.edges {
            assert!(sg.node(e.from).is_some() && sg.node(e.to).is_some());
        }
    }

    #[test]
    fn adjacency_and_subgraph_cycle() {
        let mut g = Graph::default();
        let a = g.add_node("A", NodeKind::Archive, "");
        let b = g.add_node("B", NodeKind::Entry, "");
        let c = g.add_node("C", NodeKind::Entry, "");
        let d = g.add_node("D", NodeKind::Entry, "");
        let s = g.add_node("S", NodeKind::Entry, "");
        g.add_edge(a, b, EdgeKind::Contains, "ab");
        g.add_edge(b, c, EdgeKind::Contains, "bc");
        g.add_edge(c, a, EdgeKind::Contains, "ca");
        g.add_edge(c, d, EdgeKind::Contains, "cd");
        g.add_edge(s, s, EdgeKind::References, "self");

        let adj = g.adjacency();
        let out_a: Vec<(NodeId, bool)> = adj[&a].iter().map(|x| (x.far, x.outgoing)).collect();
        assert_eq!(out_a, vec![(b, true), (c, false)], "A: out to B, in from C");
        let self_adj = &adj[&s];
        assert_eq!(self_adj.len(), 2, "self-loop yields out+in entries");
        assert!(self_adj.iter().any(|x| x.outgoing && x.far == s));
        assert!(self_adj.iter().any(|x| !x.outgoing && x.far == s));
        assert!(adj[&d].iter().any(|x| !x.outgoing && x.far == c));

        let labels = |sg: &Graph| -> Vec<String> {
            let mut v: Vec<String> = sg.nodes.iter().map(|n| n.label.clone()).collect();
            v.sort();
            v
        };
        let sg0 = g.subgraph(&[a], 0);
        assert_eq!(labels(&sg0), vec!["A".to_string()]);
        assert_eq!(sg0.edges.len(), 0);
        let sg1 = g.subgraph(&[a], 1);
        assert_eq!(
            labels(&sg1),
            vec!["A".to_string(), "B".to_string(), "C".to_string()],
            "cycle neighbours within 1 hop"
        );
        assert_eq!(sg1.edges.len(), 3, "all cycle edges kept");
        let sg2 = g.subgraph(&[a], 2);
        assert_eq!(
            labels(&sg2),
            vec![
                "A".to_string(),
                "B".to_string(),
                "C".to_string(),
                "D".to_string()
            ]
        );
        assert_eq!(sg2.edges.len(), 4);
        // Depth beyond graph size terminates on the cycle.
        let sg9 = g.subgraph(&[a], 9);
        assert_eq!(
            labels(&sg9),
            vec![
                "A".to_string(),
                "B".to_string(),
                "C".to_string(),
                "D".to_string()
            ]
        );
    }

    #[test]
    fn detect_kind_by_magic_and_name() {
        assert_eq!(detect_kind("A.MIX", &[]), NodeKind::Archive);
        assert_eq!(detect_kind("A.SHP", &[]), NodeKind::Shape);
        assert_eq!(detect_kind("A.vqa", &[]), NodeKind::Video);
        assert_eq!(detect_kind("A.WSA", &[]), NodeKind::Video);
        assert_eq!(detect_kind("A.aud", &[]), NodeKind::Audio);
        assert_eq!(detect_kind("A.PCX", &[0x0A]), NodeKind::Image);
        assert_eq!(detect_kind("A.PAL", &[]), NodeKind::Palette);
        let mut shp = vec![0u8; 14 + 3 * 8];
        shp[0..2].copy_from_slice(&1u16.to_le_bytes());
        shp[6..8].copy_from_slice(&4u16.to_le_bytes());
        shp[8..10].copy_from_slice(&4u16.to_le_bytes());
        let table = 14 + 3 * 8;
        shp[14..18].copy_from_slice(&((table as u32) | (0x80 << 24)).to_le_bytes());
        shp.extend_from_slice(&[0x90]);
        shp.extend_from_slice(&[1u8; 16]);
        shp.push(0x80);
        assert_eq!(detect_kind("", &shp), NodeKind::Shape);
        let mut aud = vec![0u8; 16];
        aud[0..2].copy_from_slice(&22050u16.to_le_bytes());
        aud[2..6].copy_from_slice(&4u32.to_le_bytes());
        aud[11] = 99;
        assert_eq!(detect_kind("", &aud), NodeKind::Audio);
        let mut wsa = vec![0u8; 14 + 3 * 4];
        wsa[0..2].copy_from_slice(&1u16.to_le_bytes());
        wsa[6..8].copy_from_slice(&4u16.to_le_bytes());
        wsa[8..10].copy_from_slice(&4u16.to_le_bytes());
        let end = (wsa.len() as u32).to_le_bytes();
        for i in 0..3 {
            wsa[14 + i * 4..18 + i * 4].copy_from_slice(&end);
        }
        assert_eq!(detect_kind("", &wsa), NodeKind::Video);
        assert_eq!(detect_kind("", b"random"), NodeKind::Entry);
        // Classic MIX: count=1, index 12 bytes, declared data size 4.
        let mut mix = vec![1u8, 0, 4, 0, 0, 0];
        mix.extend_from_slice(&[0u8; 12]);
        mix.extend_from_slice(&[0u8; 4]);
        assert_eq!(detect_kind("", &mix), NodeKind::Archive);
        // Encrypted newer archive: 4-byte plain probe only.
        assert_eq!(
            detect_kind("", &[0, 0, 2, 0, 0xAA, 0xBB, 0xCC, 0xDD]),
            NodeKind::Archive
        );
    }

    #[test]
    fn remastered_lores_style_shp_is_shape() {
        let mut b = Vec::new();
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        let data_off = 14 + 3 * 8;
        b.extend_from_slice(&((0x80u32 << 24) | data_off as u32).to_le_bytes());
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&3u32.to_le_bytes());
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&[0u8; 16]);
        b.extend_from_slice(&[0x84, 1, 2, 3, 4, 0x80]);
        assert_eq!(detect_kind("", &b), NodeKind::Shape);
    }

    #[test]
    fn encrypted_probe_wins_over_media_heuristics() {
        let bytes = [
            0x00, 0x00, 0x02, 0x00, 0x56, 0x20, 0x28, 0xC8, 0x0B, 0x27, 0x35, 0x63, 0x8B, 0x2A,
            0xF6, 0x24,
        ];
        assert_eq!(detect_kind("", &bytes), NodeKind::Archive);
    }

    #[test]
    fn ini_parser_basics() {
        let lines = parse_ini("[S] ; comment\nk=v ; trail\n; whole line\n\nx=y");
        assert_eq!(
            lines,
            vec![
                IniLine::Section("S".into()),
                IniLine::KeyValue("k".into(), "v".into()),
                IniLine::KeyValue("x".into(), "y".into()),
            ]
        );
    }

    #[test]
    fn graph_neighbors_both_directions() {
        let mut g = Graph::default();
        let a = g.add_node("A", NodeKind::Archive, "");
        let b = g.add_node("B", NodeKind::Entry, "");
        g.add_edge(a, b, EdgeKind::Contains, "x");
        let from_a: Vec<_> = g.neighbors(a).collect();
        let from_b: Vec<_> = g.neighbors(b).collect();
        assert_eq!(from_a.len(), 1);
        assert_eq!(from_b.len(), 1);
    }

    #[test]
    fn dot_and_mermaid_wellformed() {
        let dir = build_fixture();
        let g = scan_root(&dir, &ScanOptions::default()).unwrap();
        let dot = to_dot(&g, None);
        assert!(dot.starts_with("digraph"));
        assert!(dot.trim_end().ends_with('}'));
        assert!(dot.contains("n0"));
        let dot_refs = to_dot(&g, Some(EdgeKind::References));
        let refs = g
            .edges
            .iter()
            .filter(|e| e.kind == EdgeKind::References)
            .count();
        assert_eq!(dot_refs.matches(" -> ").count(), refs, "filter respected");
        let m = to_mermaid(&g, None);
        assert!(m.starts_with("flowchart"));
        assert!(m.contains("n0"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bad_graph_json_rejected() {
        // Edge to missing node.
        let text = r#"{"nodes":[],"edges":[{"from":0,"to":1,"kind":"Contains","label":""}]}"#;
        assert!(from_json(text).is_err());
        assert!(from_json("not json").is_err());
    }

    #[test]
    fn palette_edge_derived() {
        let dir = build_fixture();
        let g = scan_root(&dir, &ScanOptions::default()).unwrap();
        // Single palette in fixture -> palette edges to shapes.
        let pal_edges = g
            .edges
            .iter()
            .filter(|e| e.kind == EdgeKind::Palette)
            .count();
        assert!(pal_edges > 0, "palette edges present: {pal_edges}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
