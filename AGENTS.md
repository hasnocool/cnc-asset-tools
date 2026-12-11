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
    pub fn render(&self, frame: usize, palette: &[u8; 768]) -> Image; // transparent index 0; applies `remap` when `Some` (decode never sets it)
}
```
Decode TD/RA SHP (implemented layout, `crates/shp/src/lib.rs:3-17,83-116`): 14-byte header — `u16 frames`, `u16 x`, `u16 y`, `u16 width`, `u16 height`, `u16 delta_size`, `u16 flags` — then a `frames + 2` entry table of 8-byte rows: `u24 data_offset`, `u8 data_format`, `u24 reference`, `u8 reference_format` (the 4th byte is read as part of the row but unused; only `data_offset`/`data_format`/`reference` are extracted, `crates/shp/src/lib.rs:104-112`). Frame formats: `0x80` LCW (LCW-compressed indices); `0x40` XOR base (raw, not LCW-wrapped, XOR-delta commands applied to the earlier LCW frame whose `data_offset` equals the row's `reference`; unknown reference returns named `ShpError::Unsupported`, `crates/shp/src/lib.rs:143-169`); `0x20` XOR chain (raw XOR-delta applied to the immediately previous frame, `crates/shp/src/lib.rs:171-191`); any other format returns named `ShpError::Unsupported` (`crates/shp/src/lib.rs:193-197`) — there is no uncompressed frame format. The optional embedded palette (flag bit 0) is not parsed; frame offsets are absolute and already include it (`crates/shp/src/lib.rs:114-116`). Render: index 0 transparent; `render` applies `ShapeFrame.remap` when `Some` (`crates/shp/src/lib.rs:330-333`), but `decode` always sets `remap: None` (`crates/shp/src/lib.rs:209-212`), so decoded TD/RA frames render with no remap. Real-file verification (265 TD shapes, OpenRA `afld.shp`) `[external, not reproducible here]` (README convention).
Tests: build synthetic SHP (LCW-compressed tiny frame; XOR-base/chain frames as raw XOR-delta streams) and assert dimensions/indices/render.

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
AUD: Westwood header `u16 sample_rate`/`u32 data_size`/`u32 output_size`/`u8 flags` (bit 0 stereo, bit 1 16-bit)/`u8 codec` (`crates/aud/src/lib.rs:48-67`), followed by chunks of `u16 compressed_size`/`u16 output_size`/`u32 0xDEAF` magic + payload (`crates/aud/src/lib.rs:87,157-186`). Codecs: 0=raw PCM, 1=Westwood delta ADPCM (2-bit and 4-bit delta runs, plus literal-copy and repeat-value commands; there are no separate codec ids 2/3, `crates/aud/src/lib.rs:188-194`), 99=IMA ADPCM. Other codec ids return `AudError::UnsupportedCompression(other)` (`crates/aud/src/lib.rs:147`). 8-bit sources are widened as `(sample - 128) << 8`; output is interleaved 16-bit PCM (`crates/aud/src/lib.rs:16-17,113-121,135-143`). Codec 99 concatenates all chunk payloads into one stream before decoding, so predictor/step state persists across chunks (`crates/aud/src/lib.rs:125-131`).
`ima::decode_blocks`: raw IMA ADPCM nibble stream, low nibble first; one byte per channel per frame (each channel byte yields two samples, low then high nibble), with independent per-channel predictor/step state persisting across the whole stream (`crates/aud/src/lib.rs:287-317`); `block_align` is accepted for API compatibility and ignored — Westwood streams have no per-block headers, so pass `0` (`crates/aud/src/lib.rs:290-294`). Real-file verification (TD `AUD.MIX` entry sample-identical to ffmpeg) `[external, not reproducible here]` (README convention).
Tests: PCM roundtrip, each ADPCM variant on a synthetic block, WAV header assertions.

### cnc-vqa (`src/lib.rs`)
```rust
pub struct Animation { pub width: u32, pub height: u32, pub fps: f64, pub frames: Vec<Vec<u8>>, pub palette: Option<[u8; 768]>, pub frame_palettes: Vec<Option<[u8; 768]>> } // frames = index maps, len w*h; frame_palettes aligned with frames (WSA: vec![palette; frames])
impl Animation { pub fn frame_palette(&self, i: usize, fallback: Option<[u8; 768]>) -> Option<[u8; 768]>; pub fn render_rgba(&self, palette: &[u8; 768]) -> Vec<Image>; } // render_rgba: index 0 stays opaque (no transparent index)
pub struct VqaAudio { pub sample_rate: u32, pub channels: u8, pub samples: Vec<i16> }
pub struct Vqa { pub animation: Animation, pub audio: Option<VqaAudio> }
pub fn decode_vqa(bytes: &[u8]) -> Result<Vqa, VqaError>;
pub fn decode_wsa(bytes: &[u8]) -> Result<Animation, VqaError>;
```
VQA: IFF container (`FORM`/`WVQA` optional; chunk sizes big-endian, odd payloads padded, `crates/vqa/src/lib.rs:476-505`) with a required `VQHD` header (`crates/vqa/src/lib.rs:362-367`). Version is the `u16` at `VQHD[0..2]`: only paletted v1/v2 are accepted; any other version (incl. VQA3 high-colour) returns named `VqaError::Unsupported` (`crates/vqa/src/lib.rs:153-158`); there is no `CVID 0x57/0x74` magic check. `fps` is `VQHD[12]` when in `1..=30`, else `15.0` (`crates/vqa/src/lib.rs:173-176`). Chunks: `FINF` ignored; `PALT` (only when `>= 768` bytes, 6-bit values expanded to 8-bit, `crates/vqa/src/lib.rs:376-384`); `CPL0`/`CPLZ` palette, `CBF0`/`CBFZ` full codebook, `CBP0`/`CBPZ` partial codebook accumulated and applied after the frame, `VPTZ`/`VPRZ` (Format80 frame data into a persistent decode buffer) and `VPTR` (raw copy into that buffer), `VQFR` (v2 frame group whose subchunks are processed as one group), `VQFL` (v2 full codebook, raw copy), `SND0`/`SND1`/`SND2` audio (`crates/vqa/src/lib.rs:10-15,373-411,214-284`). VQA frame/codebook decompression is the crate-internal Format80 (`crates/vqa/src/lib.rs:507-611`), not `cnc_lcw`; there is no VPTZ-XOR-with-previous-frame step — frames render from the persistent decode buffer + codebook (`crates/vqa/src/lib.rs:240-255,302-353`). Unknown chunks are ignored (`crates/vqa/src/lib.rs:409`). Audio: `SND0`/`SND1` are raw PCM (8-bit widened `(b - 128) << 8`, or 16-bit LE per `VQHD[27]`); `SND2` payloads are concatenated and decoded as one IMA stream via `cnc_aud::ima::decode_blocks(&adpcm, 0, channels)` so predictor/step state persists across chunks (`crates/vqa/src/lib.rs:437-465`); sample rate is `VQHD[24..26]` LE (0 falls back to 22050), channels `VQHD[26]` clamped to `1..=2` (`crates/vqa/src/lib.rs:437-440`). WSA: 14-byte header (`u16 frames`, x/y, `u16 width` at `[6..8]`, `u16 height` at `[8..10]`, delta size, `u16 flags` at `[12..14]`), then `frames + 2` `u32` offsets at byte 14 (`crates/vqa/src/lib.rs:623-650`); optional embedded 768-byte palette when `flags & 0x01` (6-bit expanded to 8-bit; otherwise caller supplies `.PAL`, `crates/vqa/src/lib.rs:653-665`); each frame is LCW (`cnc_lcw_decode::uncompress`) then Westwood XOR-delta applied to a persistent buffer (first frame with offset 0 starts from a cleared buffer), `crates/vqa/src/lib.rs:667-684`; `fps` is hardcoded `15.0` (`crates/vqa/src/lib.rs:688`) and `frame_palettes` is `vec![palette; frames]` (`crates/vqa/src/lib.rs:691`). Real-file verification (Remastered movies pixel-identical to ffmpeg on sampled frames; WSA TD animations) `[external, not reproducible here]` (README convention).
Tests: hand-built minimal VQA v1 file with one VPTZ frame; WSA two-frame XOR chain. Use small synthetic data.
Unsupported: VQA version other than paletted v1/v2 (incl. VQA3 high-colour) and oversized/nonconforming geometry return named `VqaError::Unsupported` (`crates/vqa/src/lib.rs:154-172`); unknown chunks are ignored, not errors (`crates/vqa/src/lib.rs:409`).

## CLI contract (bin `cncassets`, crates/cli/src/main.rs)
Hand-rolled arg parsing (no clap). Commands:
```
cncassets discover [--json]
cncassets inspect [--json] <file>                      # sniff MIX/SHP/VQA/WSA/AUD/PCX/TGA/BMP/PAL
cncassets mix list [--json] <archive>
cncassets mix find [--json] <archive> <name>
cncassets mix extract <archive> <outdir> [--name <n>]...
cncassets mix create [--encrypted] [--digest] <archive> <file>...  # --digest: SHA1(data section)
cncassets mix add <archive> <name> <file>      # classic MIX only; appends <file> as <name>
cncassets mix remove <archive> <name>          # classic MIX only
cncassets mix replace <archive> <name> <file>  # classic MIX only; keeps entry position
cncassets shp info [--json] <file>
cncassets shp render <file> [--frame N|--all] [--palette <pal>] <out.png|outdir>
cncassets shp build <out.shp> --palette <pal> <frame1> [frame2...]
cncassets aud info [--json] <file>
cncassets aud decode <file> <out.wav>
cncassets aud encode [--codec <pcm|ima|westwood>] <in.wav> <out.aud>
cncassets vqa info [--json] <file>
cncassets vqa decode <file> <outdir> [--palette <pal>] [--audio <out.wav>] [--mux <out.mp4>]
cncassets wsa decode <file> [--palette <pal>] <outdir>
cncassets vqa encode <indir> <out.vqa> [--palette <pal>] [--fps N]
cncassets wsa encode <indir> <out.wsa> [--palette <pal>] [--fps N]
cncassets img info [--json] <file>
cncassets img convert <in> <out.{png,tga,bmp,ppm}>
cncassets pal info [--json] <file>
cncassets pal convert <in.pal|in.txt> <out.txt|out.pal>
cncassets tileset info [--json] <file>
cncassets tileset render <file> [--palette <pal>] <out.png>
cncassets tileset dump <file> <outdir>
cncassets fnt info [--json] <file>
cncassets fnt render <file> <out.png>
cncassets map info [--json] <file>
cncassets map dump <file> <outdir>
cncassets batch <indir> <outdir>
cncconvert [--force] <indir> <outdir>  # standalone bin (crates/convert), parity with `cncassets batch` plus --force; exit 0 all ok, 1 any file failed/runtime, 2 usage; hidden --completions/--man (parity with cncassets/cncdeps)
cncassets mod build <moddir> <outdir>
cncassets --completions <bash|zsh|fish>        # hidden: print shell completion script
cncassets --man                                # hidden: print man page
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
cncdeps scan <root> [--loose] [--no-ini] [--max-entries N=100000] [--out graph.json]
cncdeps stats [--json] <graph.json>
cncdeps query [--json] <graph.json> <node-label-or-id> [--refs] [--deps] [--path <target>]
cncdeps tree <graph.json> <root> [--depth N=5]
cncdeps dot <graph.json> [--edge contains|references|palette|audio|video|remap] [--out file]
cncdeps mermaid <graph.json> [--edge KIND] [--out file]
cncdeps diff [--json] <a.json> <b.json>
cncdeps --completions <bash|zsh|fish>        # hidden: print shell completion script
cncdeps --man                                # hidden: print man page
```
`scan` prints stats + node/edge counts; `--out` writes JSON; `--loose` also scans loose asset files (not only MIX archives). `stats`/`query`/`diff` accept `--json` (one JSON object mirroring the text fields). Exit 0 success, 1 runtime error, 2 usage error; errors print `error: {msg}` on stderr. `diff` exits 0 when identical, 1 when differences are found (report on stdout) or on load/runtime error (`error: ...` on stderr), 2 on usage error.

## cncdepview GUI (`crates/depgui/src/main.rs`)
winit + softbuffer. Args (from `USAGE` in code): `cncdepview PATH [flags]`
where PATH is a graph JSON or an asset root (scanned synchronously before
the window opens; `scanning {path} ...` on stderr). Headless flags:
`--render OUT.png`, `--preview LABEL`, `--preview-frame N`,
`--select LABEL`, `--overview`, `--expand`, `--audit`, `--debug`,
`--logs`, `--log FILE`, `--audio-position SECS`, `--help`/`-h`.
Interaction (from `draw_view` footer + `handle_key`): pan (arrows/WASD or
mouse drag), zoom (`+`/`-` and mouse wheel, clamped 0.1..4.0), click node
select, `f` toggle focus one-hop neighbourhood, `t` layered layout,
`g` spring layout, `k` cycle edge-kind filter forward, `K` (Shift+K)
cycle edge-kind filter in reverse, `j` cycle node-kind filter, `/` search
(type query; Enter jumps to next match and stays in search, repeated
Enter cycles with wrap-around; case-insensitive substring on node labels;
status shows `{k}/{n} matches`; Esc cancels search), `h` toggle legend,
`l` toggle log panel, `v` toggle preview panel, `p` play/pause preview
media, `x` export current still to a unique
`cncdepview_preview_{epoch_millis}_{counter}.png` (never overwrites),
`n` next archive, `r` reset view, `q` quit. Esc clears search, then
preview, then log panel, and quits only when nothing is left to clear.
Letter bindings are case-insensitive except `K`. Header line: counts,
filter/kind/layout, status; selected node label/kind/detail below it.
Kind colors distinct; legend panel top-right (`h`). Cycle-safe rendering;
BFS layers for layered layout, seeded spring relaxation for spring.
Full mockups: `docs/UX_UI.md` (`cncdepview` section) is the source of
truth for on-screen text.

## cncviewer GUI (`crates/gui/src/main.rs`)
winit + softbuffer. Args: `cncviewer [path] [--palette <file.pal>]
[--scale <1|2>]`; path may be a MIX archive, SHP, VQA, WSA, PCX/TGA/BMP
image, AUD, PAL, FNT, tileset, MAP (scenario INI), or a directory
(scanned for known assets). Files can be dropped onto the window.
Kinds (list tags): `MIX`, `SHP`, `VQA`, `WSA`, `IMAGE`, `AUD`, `PAL`,
`FNT`, `TILE`, `MAP`, `?` (unknown MIX entry). MAP preview: Width x
Height cell grid with theater base tint and placement markers in legend
order Terrain, Overlay, Smudge, Units, Structures, Infantry; status
`MAP {title}: {w}x{h} {theater}, {n} placements | ...` plus
` (BIN unsupported)` when the sibling BIN layout is unsupported.
Interaction: arrows/PgUp/PgDn/Home/End select, Enter/dbl-click preview,
Space play/pause, `,`/`.` and Left/Right (no list) step frames, `s` save
PNG (or SHP in paint mode), `p` paint mode (Shape only; `[`/`]` cycle
palette index 0..255, 0 = transparent/erase; click/drag or arrow keys
paint), `a` export-all frames as unique
`cncviewer_{epoch_millis}_{slot}_{counter}_f{frame:04}.png`, `r` reopen
last successfully opened path, `/` type-to-search over list labels
(case-insensitive substring; Enter next match with wrap; Esc cancels),
`F2` toggle font scale 1x/2x (also `--scale`), Esc close, `q` quit,
mouse wheel navigate/step, click preview play/pause. AUD playback uses
the shared `cnc-audio-backend` crate: in-process rodio primary,
temp-WAV child player (`pw-play`/`paplay`/`ffplay`/`aplay`) fallback
when no output device is available. Full mockups: `docs/UX_UI.md`
(`cncviewer` section) is the source of truth for on-screen text.

## cncconvert CLI (`crates/convert/src/main.rs`)
Standalone recursive batch converter over the shared `cnc-batch` core
(same core as `cncassets batch`): `cncconvert [--force] <indir> <outdir>`.
Mirrors relative paths under outdir (must not be inside indir; at most
10000 files): AUD->WAV, SHP/VQA/WSA->frame PNGs, PCX/TGA/BMP->PNG,
MIX->extracted entries. Per-file ok/fail lines; processing continues
after failures. Exit 0 all succeeded, 1 any file failed or runtime
error, 2 usage error; errors print `cncconvert: {msg}` on stderr.
`--force` only affects MIX extraction (symlink outputs refused even
with `--force`). Hidden `--completions <bash|zsh|fish>` and `--man`
print completions or a man page — parity with `cncassets`/`cncdeps`
(both have completions/man). Divergence from `cncassets batch`:
per-file failures print `cncconvert: {rel}: {error}`, top-level errors
carry no `batch:` label, and `--force` is accepted here only.

## Wave-2 verification
- `cargo test -p cnc-deps` (synthetic INI + MIX fixtures: containment + reference edges, crc name match, JSON roundtrip, subgraph/tree cycle safety).
- CLI smoke on a small real MIX dir (SETUP.MIX) and on full install if time permits.
- GUI: must open, render graph, and respond to keys (PTY can't drive GPU; verify winit event loop compiles + manual run under X11 if DISPLAY set; report unverified).
