# cnc-asset-tools — build contracts

C&C Remastered asset tooling. Workspace root: `~/Projects/cnc-asset-tools`.
Extracted game assets live outside this repo; tools operate on any path.

## Rules
- Rust 2021, no new external deps beyond those in the crate manifests (already written; do not edit manifests except adding `cnc-aud`/`cnc-imaging` path deps if your crate needs them — coordinate via contract below).
- Reuse migrated format crates via the path deps already in manifests.
- Every crate ships unit tests with **synthetic** byte fixtures (no game assets in repo).
- No stubs/placeholders. Unsupported format variants must return explicit `Err` naming the variant, and be documented in the crate doc comment.
- Do not touch crates outside your assignment.

## Assigned crates (wave 1)
| Crate | Dir | Owner slice |
|---|---|---|
| cnc-imaging | crates/imaging | imaging+shp lane |
| cnc-shp | crates/shp | imaging+shp lane |
| cnc-mix | crates/mix | mix+cli lane |
| cnc-asset-tools (bin `cncassets`) | crates/cli | mix+cli lane |
| cnc-aud | crates/aud | aud lane |
| cnc-vqa | crates/vqa | vqa lane |
| cnc-lcw-decode | crates/lcw | bounds-checked LCW (Format80) decoder used by shp/vqa |
| cnc-tileset | crates/tileset | TD/RA terrain tileset decode + render |
| cncviewer (bin) | crates/gui | asset viewer GUI (`cncviewer`) |

## Frozen cross-crate API (implement exactly; callers are written against this)

### cnc-imaging (`src/lib.rs`)
```rust
pub struct Image { pub width: u32, pub height: u32, pub rgba: Vec<u8> } // len = w*h*4

impl Image {
    pub fn new(width: u32, height: u32) -> Image;                 // zeroed (transparent)
    pub fn from_rgba(width: u32, height: u32, rgba: Vec<u8>) -> Result<Image, ImageError>;
    pub fn from_indices(w: u32, h: u32, indices: &[u8], palette: &[u8; 768], transparent: Option<u8>) -> Image;
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4];
    pub fn set_pixel(&mut self, x: u32, y: u32, px: [u8; 4]);
    pub fn save(&self, path: &std::path::Path) -> std::io::Result<()>; // by ext: png/tga/bmp/ppm
}

pub fn load_image(bytes: &[u8], hint_name: &str) -> Result<Image, ImageError>; // sniffs PCX magic 0x0A, TGA (footer or hint ext), BMP 8/24/32-bit
pub fn parse_pal(bytes: &[u8]) -> Result<[u8; 768], ImageError>;  // raw 768-byte RGB triplet palette; tolerate trailing bytes
pub fn read_pal(path: &std::path::Path) -> std::io::Result<[u8; 768]>;

pub mod pcx { pub fn decode(bytes: &[u8]) -> Result<(Image, Option<[u8;768]>), ImageError>; }
pub mod tga { pub fn read(bytes: &[u8]) -> Result<Image, ImageError>; }

#[derive(Debug)]
pub enum ImageError { /* variants: BadMagic, Unsupported(String), Truncated, Io(...) */ }
```
Behavior: `from_indices` maps index 0..=255 via palette; if `transparent == Some(i)` that index becomes `[0,0,0,0]`; others opaque (`A=255`).
PCX: RLE; 1/4/8-bit planes; 8-bit paletted with 257-byte VGA palette trailer; 24-bit BGR planes. Return palette when present.
TGA: uncompressed + RLE, types 1/2/3, 8-bit paletted / 24-bit BGR / 32-bit BGRA, origin flags. BMP read: 8-bit paletted (BITMAPINFOHEADER, palette BGRA entries), 24-bit, 32-bit BI_RGB.

### cnc-shp (`src/lib.rs`)
```rust
pub struct Shape { pub width: u16, pub height: u16, pub frames: Vec<ShapeFrame> }
pub struct ShapeFrame { pub remap: Option<[u8; 256]>, pub indices: Vec<u8> } // len = w*h; remap always None currently (kept for API compatibility; TD/RA files carry no per-frame remap table)

pub fn decode(bytes: &[u8]) -> Result<Shape, ShpError>;
impl Shape {
    pub fn frame_count(&self) -> usize;
    pub fn render(&self, frame: usize, palette: &[u8; 768]) -> Image; // transparent index 0 via remap-aware lookup
}
```
Decode TD/RA SHP (implemented layout): 14-byte header — `u16 frames`, `u16 x`, `u16 y`, `u16 width`, `u16 height`, `u16 delta_size`, `u16 flags` — then a `frames + 2` entry table of 8-byte rows: `u24 data_offset`, `u8 data_format`, `u24 reference`, `u8 reference_format`. Frame formats: `0x80` LCW, `0x40` XOR base (LCW XOR delta applied to the LCW frame at the row's reference offset), `0x20` XOR chain (delta applied to the previous frame); unknown formats return a named `ShpError::Unsupported`. The optional embedded palette (flag bit) is skipped, as the games do. Render: index 0 transparent, no remap applied (`ShapeFrame.remap` is always `None`).
Tests: build synthetic SHP (LCW-compressed tiny frame via known LCW stream or uncompressed path) and assert dimensions/indices/render.

### cnc-mix (`src/lib.rs`)
```rust
pub struct MixEntry { pub id: u32, pub offset: u32, pub size: u32 }
pub struct MixArchive { /* path, raw bytes or reader */ }
impl MixArchive {
    pub fn open(path: &std::path::Path) -> Result<MixArchive, MixError>;
    pub fn entries(&self) -> &[MixEntry];
    pub fn read(&self, id: u32) -> Option<&[u8]>;               // decrypt/digest-strip like cnc_mixfile
    pub fn find_name(&self, name: &str) -> Option<u32>;
    pub fn read_by_name(&self, name: &str) -> Option<&[u8]>;
}
pub fn create(path: &std::path::Path, entries: &[(String, Vec<u8>)]) -> std::io::Result<()>; // classic header u16 count, u32 data-section size; ids via crc_name
pub fn crc_name(name: &str) -> u32;   // Red Alert mixfile ID algorithm (CRC-32/Mix, uppercase, case-insensitive)
pub fn discover_install() -> Option<std::path::PathBuf>; // env CNC_STEAM_DATA first; else parse ~/.steam/steam/steamapps/libraryfolders.vdf for CnCRemastered
pub fn mixes_in(dir: &std::path::Path) -> Vec<std::path::PathBuf>; // *.MIX, case-insensitive, sorted
pub enum MixError { ... }
```
`open` parses classic (6-byte) and newer (10-byte, digest/encrypted flags) headers natively. Encrypted newer indexes are decrypted with the game's RSA key plus the vendored `cnc_pkstraw`/`cnc_blwstraw` wire code (see `crates/mix/src/lib.rs` module doc); a trailing SHA-1 digest, when flagged, is stripped. `MixError::Encrypted` is returned only when the key exchange itself fails.
`create`: name→crc id; file offsets 6+12*n; order preserved; header size field = data-section size (sum of entry sizes, not total file size).

### cnc-aud (`src/lib.rs`)
```rust
pub struct Audio { pub sample_rate: u32, pub channels: u8, pub samples: Vec<i16> } // interleaved
pub fn decode(bytes: &[u8]) -> Result<Audio, AudError>;
pub fn wav_bytes(audio: &Audio) -> Vec<u8>;               // 16-bit PCM WAV
pub fn write_wav(path: &std::path::Path, audio: &Audio) -> std::io::Result<()>;
pub mod ima { pub fn decode_blocks(data: &[u8], block_align: usize, channels: usize) -> Vec<i16>; }
```
AUD: Westwood header `u16 sample_rate`/`i32 data_size`/`i32 output_size`/`u8 flags` (bit 0 stereo, bit 1 16-bit)/`u8 codec`, followed by chunks of `u16 compressed_size`/`u16 output_size`/`u32 0xDEAF` magic + payload. Codecs: 0=PCM, 1=Westwood delta ADPCM (2-bit and 4-bit runs folded into codec 1; there are no separate codec ids 2/3), 99=IMA ADPCM. Other codec ids return `AudError::UnsupportedCompression`.
`ima::decode_blocks`: raw IMA ADPCM nibble stream (low nibble first); `block_align` is accepted for API compatibility and ignored — Westwood streams have no per-block headers, and predictor/step state persists across the whole stream.
Tests: PCM roundtrip, each ADPCM variant on a synthetic block, WAV header assertions.

### cnc-vqa (`src/lib.rs`)
```rust
pub struct Animation { pub width: u32, pub height: u32, pub fps: f64, pub frames: Vec<Vec<u8>>, pub palette: Option<[u8; 768]> } // frames = index maps, len w*h
impl Animation { pub fn render_rgba(&self, palette: &[u8; 768]) -> Vec<Image>; }
pub struct VqaAudio { pub sample_rate: u32, pub channels: u8, pub samples: Vec<i16> }
pub struct Vqa { pub animation: Animation, pub audio: Option<VqaAudio> }
pub fn decode_vqa(bytes: &[u8]) -> Result<Vqa, VqaError>;
pub fn decode_wsa(bytes: &[u8]) -> Result<Animation, VqaError>;
```
VQA v1 (`CVID` 0x57) and v2 (`CVID` 0x74): FINF/PALT chunk parsing, frame chunks VPTZ/VQFL/CBPZ (v1) and VQFR/SND2 (v2), LCW subchunks via `cnc_lcw`, VPTZ XOR with previous frame, codebook expansion (VQFL/CBPZ). Audio: SND2 IMA ADPCM via `cnc_aud::ima::decode_blocks`. WSA: LCW-compressed frames with XOR delta chain, no palette embedded (caller supplies .PAL); fps from flags/rate handler default 15 (verify spec).
Tests: hand-built minimal VQA v1 file with one uncompressed/VPTZ frame + one LCW chunk? At minimum FINF/PALT parse and a one-frame VPTZ decode; WSA two-frame XOR chain. Use small synthetic data.
Unsupported (e.g. truecolor v2 frames, unknown chunk) → named `VqaError` variant.

## CLI contract (bin `cncassets`, crates/cli/src/main.rs)
Hand-rolled arg parsing (no clap). Commands:
```
cncassets discover [--json]
cncassets inspect <file>                      # sniff MIX/SHP/VQA/WSA/AUD/PCX/TGA/BMP/PAL
cncassets mix list <archive>
cncassets mix find <archive> <name>
cncassets mix extract <archive> <outdir> [--name <n>]...
cncassets mix create <archive> <file>...      # ids from file stems
cncassets shp info <file>
cncassets shp render <file> [--frame N|--all] [--palette <pal>] <out.png|outdir>
cncassets aud info <file>
cncassets aud decode <file> <out.wav>
cncassets vqa info <file>
cncassets vqa decode <file> <outdir> [--palette <pal>] [--audio <out.wav>]
cncassets wsa decode <file> [--palette <pal>] <outdir>
cncassets img info <file>
cncassets img convert <in> <out.{png,tga,bmp,ppm}>
```
Exit 0 on success, 1 on runtime error, 2 on usage error (unified across `cncassets`/`cncdeps`/`cncdepview`; errors print `cncassets: {msg}` on stderr). `extract` writes `<id:08X>.bin` unless `--name` resolves a crc id (then `<NAME>.<ext>` unknown ext: `.bin`). `shp render` default palette: `--palette` required unless file embeds one; if absent, use grayscale ramp (documented).
`--json` prints machine-readable discovery paths.

## Verification
- `cargo test -p <yourcrate>` green before reporting.
- The CLI/GUI crates are integrated at the join by the orchestrator; if your slice owns cli, ensure it compiles once sibling APIs land (rerun `cargo build -p cnc-asset-tools`).
- No game assets available locally: tests use synthetic fixtures. Real install path only from `CNC_STEAM_DATA`.

# Wave 2 contracts (deps tool + GUIs)

## cnc-deps (`crates/deps/src/lib.rs`)
Graph of asset mappings. Frozen API:
```rust
pub struct NodeId(pub u32);
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum NodeKind { Archive, Entry, IniSection, IniKey, Image, Shape, Audio, Video, Palette, Other }
#[derive(Debug, Clone)]
pub struct Node { pub id: NodeId, pub label: String, pub kind: NodeKind, pub detail: String } // detail = path/MIX:offset/size/type summary
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EdgeKind { Contains, References, Palette, Audio, Video, Remap }
#[derive(Debug, Clone)]
pub struct Edge { pub from: NodeId, pub to: NodeId, pub kind: EdgeKind, pub label: String }
#[derive(Debug, Default, Clone)]
pub struct Graph { pub nodes: Vec<Node>, pub edges: Vec<Edge> }
impl Graph {
    pub fn add_node(&mut self, label: impl Into<String>, kind: NodeKind, detail: impl Into<String>) -> NodeId;
    pub fn add_edge(&mut self, from: NodeId, to: NodeId, kind: EdgeKind, label: impl Into<String>);
    pub fn node(&self, id: NodeId) -> Option<&Node>;
    pub fn neighbors(&self, id: NodeId) -> impl Iterator<Item = (&Edge, &Node)>; // both directions
    pub fn stats(&self) -> GraphStats; // counts per kind/edge
    pub fn subgraph(&self, roots: &[NodeId], depth: usize) -> Graph;
}
#[derive(Debug, Clone, Default)]
pub struct ScanOptions { pub parse_ini: bool, pub max_entries: usize, pub dedupe_archives: bool } // defaults: true, 100_000, true
pub fn scan_root(root: &std::path::Path, opts: &ScanOptions) -> Result<Graph, DepError>; // install dir or asset dir; walks *.MIX (case-insensitive), recurses nested MIX entries up to depth 3, dedupes identical archives by (size, sha-less) name+size hash
pub fn to_json(graph: &Graph) -> String;                 // stable, serde_json pretty
pub fn from_json(text: &str) -> Result<Graph, DepError>;
pub fn to_dot(graph: &Graph, kind: Option<EdgeKind>) -> String;
pub fn to_mermaid(graph: &Graph, kind: Option<EdgeKind>) -> String;   // flowchart, safe node ids `n{id}`
pub fn to_tree(graph: &Graph, root: NodeId, max_depth: usize) -> String; // ASCII tree, cycle-safe
pub fn detect_kind(name: &str, bytes: &[u8]) -> NodeKind; // by magic: MIX, SHP, VQA, WSA, AUD, PCX, TGA, PAL
pub enum DepError { Io(String), Mix(String), Json(String), BadGraph(String) }
```
Reference derivation rules (deterministic, documented in module doc):
1. Every MIX file/archive node; Contains edges for its entries (label = offset/hex id).
2. Entry → typed node (Shape/Audio/Video/Image/Palette) by `detect_kind` on the entry's first bytes + name extension if resolvable; keep Entry node and a References edge? Simpler: entry node itself carries kind (Entry replaced by typed kind). Document choice.
3. Name resolution: collect candidate filenames from INI content tokens (`name=...`, section headers, comma lists) AND from archive entry hex ids; `crc_name(name) == entry.id` links INI key node → entry node (References). INI nodes: one node per (section, key) only for keys whose value resolves to an existing entry (avoids noise).
4. Shapes get Palette edges when a palette entry (`.PAL`) exists whose name prefix matches the shape's theater/name convention documented per game; otherwise no edge (do not guess).
5. `movie=`, `sound=`, `voice=`, `image=` keys map to Video/Audio/Shape edges based on resolved target kind.
Nested MIX entries are recursed with Contains edges from the outer entry node.

## cncdeps CLI (`crates/depcli/src/main.rs`)
Hand-rolled parser. Commands:
```
cncdeps scan <root> [--no-ini] [--max-entries N] [--out graph.json]
cncdeps stats <graph.json>
cncdeps query <graph.json> <node-label-or-id> [--refs] [--deps] [--path <target>]
cncdeps tree <graph.json> <root> [--depth N]
cncdeps dot <graph.json> [--edge contains|references|palette|audio|video|remap] [--out file]
cncdeps mermaid <graph.json> [--edge K] [--out file]
```
`scan` prints stats + node/edge counts; `--out` writes JSON. Exit 0 success, 1 runtime error, 2 usage error.

## cncdepview GUI (`crates/depgui/src/main.rs`)
winit 0.30 + softbuffer 0.4. Args: `cncdepview [graph.json | asset-root]`; if root given, scan with defaults in background thread? (scan can take seconds; do it synchronously before window with a terminal progress line; window then opens).
Interaction: pan (arrows/WASD or mouse drag), zoom (±), click node select, `f` toggle focus-neighborhood (selected + 1 hop), `t` tree layout vs `g` force layout, `k`/`K` cycle edge-kind filter (forward/reverse), `j` cycle node-kind filter, `/` search (type query; Enter jumps to the next match and stays in search — repeated Enter cycles matches with wrap-around; case-insensitive substring match on node labels only; status shows `{k}/{n} matches`; Esc cancels search), `h` toggle legend, `x` export current still to `cncdepview_preview.png`, `q` quit, left-click drag. Header line: counts, selected node label/kind/detail. Kind colors distinct; legend line. Cycle-safe rendering; nodes positioned via simple deterministic algorithm (BFS layers from roots for tree; spring relaxation a few hundred iterations for force, seeded positions). Render text labels only for nodes near cursor/selected + archives (perf).
```
## Wave-2 verification
- `cargo test -p cnc-deps` (synthetic INI + MIX fixtures: containment + reference edges, crc name match, JSON roundtrip, subgraph/tree cycle safety).
- CLI smoke on a small real MIX dir (SETUP.MIX) and on full install if time permits.
- GUI: must open, render graph, and respond to keys (PTY can't drive GPU; verify winit event loop compiles + manual run under X11 if DISPLAY set; report unverified).
