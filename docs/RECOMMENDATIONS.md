# cnc-asset-tools — recommendations for new tools and additions

Evidence-backed audit of capability gaps. Every item cites code or docs
read for this document. No item is proposed on taste alone: each names
the missing surface, the file that proves it missing, and the existing
crate it builds on.

Scope read: `README.md`, `AGENTS.md`, `docs/UX_UI.md`,
`docs/audit-ui.md`, `docs/audit-project.md`, all `crates/*/Cargo.toml`,
`lib.rs` doc comments for imaging/shp/mix/aud/vqa/lcw/tileset/deps, and
the command surfaces of `cncassets` (`crates/cli/src/main.rs`),
`cncdeps` (`crates/depcli/src/main.rs`), `cncdepview`
(`crates/depgui/src/main.rs`, `preview.rs`), `cncviewer`
(`crates/gui/src/main.rs`, `content.rs`, `render.rs`).

## Status note: audits are partly stale

`docs/audit-ui.md` and `docs/audit-project.md` predate fixes now in
code. Verified landed, so NOT re-recommended below:

- `--json` on inspect/list/info/stats/query, subcommand `--help`,
  strict flag validation (`crates/cli/src/main.rs:87,114-134,397`;
  `crates/depcli/src/main.rs:75,98-103,135`).
- `cncdepview --help`, `ExitCode` 0/1/2 headless failures, on-screen
  legend (`h`), repeatable search with match counts
  (`crates/depgui/src/main.rs:656,733,1353,2073-2302`).
- `cncviewer` mouse support, `/` search, `F2`/`--scale` font scaling
  (`crates/gui/src/main.rs:53-57,316-395,516`).
- Imaging pixel caps and checked arithmetic
  (`crates/imaging/src/lib.rs:11-36`); SHP/VQA total-pixel budgets
  (`crates/shp/src/lib.rs:38-52`, `crates/vqa/src/lib.rs:33-52`).
- Shared detector: cli/gui delegate to `cnc_deps::detect_kind`
  (`crates/cli/src/main.rs:316-340`, `crates/gui/src/content.rs:149-154`).
- Graph adjacency index (`crates/deps/src/lib.rs:160-222`); single-read
  scan (`crates/deps/src/scan.rs:29-33`); CI exists
  (`.github/workflows/ci.yml`); `Cargo.lock` present in repo root.

Residual audit items still open are folded into the groups below where
they imply a tool or surface (fuzzing, AGENTS.md reconciliation).

External claims are marked `[external]`. Only two were verified by web
search for this document: XCC Mixer / XCC MIX Editor edit and create
MIX files [external: ModEnc MIX page], and OS SHP Builder builds TS/RA2
shapes [external: ModEnc OS SHP Builder page]. No other external tool
claim is relied on.

Effort: S = days, one crate, no new format work. M = one new surface
plus tests, or one encoder for a known format. L = new encoder/editor
or encrypted-write path, needs round-trip proof against real files.

## Group 1 — New tools

### N1. `cncmodpack` — loose mod directory to validated MIX set

- What: point at a loose mod folder (INI + loose assets, no MIX yet),
  validate every INI reference resolves, build one or more MIX files,
  then rescan and report unresolved names.
- Evidence: `cncdeps scan` walks `*.MIX` only
  (`crates/deps/src/scan.rs:13,114-116`); `cncassets mix create` builds
  a single classic archive from a file list with no reference check
  (`crates/cli/src/main.rs:119`, `crates/mix/src/lib.rs:384`); INI
  reference derivation exists but only over INI bytes inside archives
  (`crates/deps/src/scan.rs:245-282`).
- User value: mod authors currently hand-assemble file lists and find
  missing references only in-game. This is the missing front door of
  the whole toolchain.
- Effort: L. Loose-tree walk, INI token resolution reuse, MIX build,
  rescan report. Three existing subsystems composed, none written.
- Dependencies: `cnc-mix`, `cnc-deps`, `cnc-tileset` (already path deps
  of cli/deps; no new crates).
- Risks: loose-file override semantics of the real game are not
  documented in-repo; pack layout choices (one MIX vs per-type) need a
  stated convention before code.
- Priority: P1. Highest-leverage gap: every other tool assumes MIXes
  already exist.
- Status: DONE — shipped as `cncassets mod build` (not a standalone `cncmodpack` binary;
  `crates/cli/src/main.rs:185,2945`); see also I1.

### N2. `cncconvert` — batch conversion over a directory tree

- What: recursive batch mode for the conversions that exist one file
  at a time: AUD to WAV, VQA/WSA to frames, SHP render all frames,
  image convert, MIX extract. One input tree, one output tree,
  per-file success/failure lines, non-zero exit if any file fails.
- Evidence: every `cncassets` conversion takes exactly one input file
  (`crates/cli/src/main.rs:141-156` usage block); the only multi-file
  paths are inside a single archive or a single animation
  (`mix extract`, `shp render --all`, `vqa decode`).
- User value: extracting a full install or a mod is hundreds of
  invocations today. Batch is the difference between a demo tool and
  a daily tool.
- Effort: M. Loop plus error aggregation over existing single-file
  commands; no new format code.
- Dependencies: `cncassets` internals (`cnc-mix`, `cnc-shp`, `cnc-aud`,
  `cnc-vqa`, `cnc-imaging`).
- Risks: partial-failure semantics must be decided up front (continue
  vs stop, exit code); output-tree collisions on duplicate stems.
- Priority: P1.
- Status: DONE — standalone `cncconvert` binary (`crates/convert`), parity with `batch`.

### N3. SHP builder (`cncassets shp build`, later GUI mode)

- What: encode indexed PNG/TGA frames plus a palette into a TD/RA SHP
  the decoder can read back, with frame-format choice (LCW base,
  XOR base, XOR chain).
- Evidence: `cnc-shp` is decode-only — `decode` and `render` are the
  whole public surface (`crates/shp/src/lib.rs:83,319-324`); LCW is
  decompress-only (`crates/lcw/src/lib.rs:33` `uncompress`, no
  compressor). External precedent: OS SHP Builder exists for TS/RA2
  shapes [external], but nothing in-repo writes TD/RA SHP.
- User value: modders can extract and view shapes but cannot ship a
  new or edited unit sprite. This closes the read/write asymmetry.
- Effort: L. Needs an LCW compressor (see A8), palette quantization
  policy (index mapping from RGBA input), and round-trip tests.
- Dependencies: `cnc-lcw-decode` (new compressor), `cnc-shp`,
  `cnc-imaging`.
- Risks: palette quantization quality is a product decision, not a
  bug fix; XOR-chain encoding must match game expectations exactly or
  frames corrupt silently in-game.
- Priority: P2. Blocked on A8; do not start before it.
- Status: DONE — shipped as `cncassets shp build` (`crates/cli/src/main.rs:159`);
  GUI paint mode shipped separately under R3.

### N4. `cncpal` — palette inspect/convert/edit tool

- What: read a `.PAL`, dump it as text/JSON/HTML swatches, convert
  between raw 768-byte and common text forms, write a `.PAL` back.
  Later: merge/remap two palettes.
- Evidence: palettes are read-only everywhere — `parse_pal` /
  `read_pal` with no writer (`crates/imaging/src/lib.rs:182,194`);
  both GUIs only display swatches (`crates/gui/src/render.rs:450`,
  `crates/depgui/src/preview.rs:573-577`).
- User value: palettes gate every SHP/VQA render; today a wrong or
  missing palette means grayscale fallback with no way to inspect or
  fix the file.
- Effort: S for inspect/convert/write; M if remap/merge included.
- Dependencies: `cnc-imaging` only.
- Risks: low. Format is a flat 768-byte triplet array.
- Priority: P2. Small, unblocks N3 quantization work.
- Status: DONE — shipped as `pal info`/`pal convert` subcommands (not a `cncpal`
  binary; `crates/cli/src/main.rs:174-176`); pal merge/remap shipped.

### N5. `cnc-fnt` crate plus font render/convert surface

- What: promote FNT v3 decode out of the depview preview into a real
  crate; add `cncassets fnt info/render` (glyph atlas PNG, per-glyph
  PNGs) and a `cncviewer` preview kind.
- Evidence: FNT decode exists only as a private function in the GUI
  (`crates/depgui/src/preview.rs:636-760` `decode_fnt`); the CLI can
  only describe a font (`crates/cli/src/main.rs:622-630`); `cncviewer`
  has no FNT content kind (`crates/gui/src/content.rs:100-143` lists
  image/anim/audio/palette only). README claims 23 real fonts decode
  (`README.md:45`) — through the depview path only.
- User value: fonts are user-facing text in-game; modders replacing
  UI text need to see and eventually rebuild glyphs.
- Effort: M. Decode already written once; extraction plus CLI/GUI
  wiring plus tests.
- Dependencies: new `cnc-fnt` crate on `cnc-imaging`; consumers cli,
  gui, depgui.
- Risks: low. Extraction must not break depview preview behaviour.
- Priority: P2.
- Status: DONE — `cnc-fnt` crate (`crates/fnt`), `fnt info`/`fnt render`
  (`crates/cli/src/main.rs:181-183`), viewer FNT kind (`crates/gui/src/content.rs:26,528`).

### N6. Tileset/map tool (`cncassets tileset render/info`)

- What: CLI surface for the existing tileset decoder: render the icon
  atlas to PNG, dump the RA icon map and land-type colour map, report
  TD vs RA layout.
- Evidence: `cnc-tileset` decodes and renders
  (`crates/tileset/src/lib.rs:101,196`) and depview previews it
  (`crates/depgui/src/preview.rs:763-793`), but the CLI only sniffs
  and describes it (`crates/cli/src/main.rs:327-328,605-608`); there
  is no `tileset` subcommand in the usage block
  (`crates/cli/src/main.rs:141-156`). `cncviewer` has no tileset kind.
- User value: terrain work is core modding; today it requires opening
  the graph GUI and finding the right node.
- Effort: S-M. Decoder and renderer exist; CLI wiring plus map dump.
- Dependencies: `cnc-tileset`, `cnc-imaging` (already cli deps).
- Risks: low. RA map semantics beyond dims/colour map are parsed but
  not interpreted in-repo; do not invent interpretation.
- Priority: P2.
- Status: DONE — shipped as `tileset info`/`render`/`dump`
  (`crates/cli/src/main.rs:177-180`).

### N7. `cncdiff` — graph and install comparison

- What: compare two graph JSONs (or two installs): added/removed
  entries, changed sizes, newly unresolved INI references, decode
  coverage delta from `--audit` output.
- Evidence: `cncdeps` has scan/stats/query/tree/dot/mermaid and no
  comparison command (`crates/depcli/src/main.rs:110`); depview
  `--audit` reports coverage for one graph only (`README.md:128-133`).
- User value: mod updates and Remastered patches are exactly
  "what changed" questions; today they need manual JSON diffing.
- Effort: M. Graph model already serializes stably
  (`crates/deps/src/lib.rs` export module); diff is set operations
  plus a report format.
- Dependencies: `cnc-deps` only.
- Risks: node identity across scans must be label+kind based, not
  `NodeId` (ids are positional); state that in the design.
- Priority: P2.
- Status: DONE — shipped as `cncdeps diff` (not a standalone `cncdiff` binary;
  `crates/depcli/src/main.rs:656`).

### N8. AUD encoder (`cncassets aud encode`)

- What: WAV to AUD. Phase 1: codec 0 (raw PCM) only. Phase 2:
  Westwood ADPCM / IMA if round-trip tests pass.
- Evidence: `cnc-aud` decodes codecs 0/1/99 and writes WAV
  (`crates/aud/src/lib.rs:99,362`); no encoder exists. Chunk layout
  is documented in the crate doc (`crates/aud/src/lib.rs:1-20`).
- User value: custom sounds/voices for mods; today audio is
  extract-only, same asymmetry as SHP.
- Effort: S for PCM-only (header + chunks, no compression);
  M-L for ADPCM (encoder must match decoder predictor behaviour in
  `westwood_sample` / `ima::decode_blocks`, `crates/aud/src/lib.rs:195,293`).
- Dependencies: `cnc-aud` only.
- Risks: ADPCM encoder output that decodes correctly here may still
  differ from game-produced streams; PCM phase avoids the risk.
- Priority: P3 for ADPCM, P2 for PCM-only phase 1.
- Status: DONE — AUD ADPCM encode for IMA and Westwood codecs (`aud encode --codec`);
  game bit-exactness unverified.

### N9. Unknown-format triage harness

- What: a `--audit`-adjacent report that clusters the untyped entries
  by header signature and prints head bytes plus per-decoder failure
  reasons, so remaining formats can be identified one family at a
  time.
- Evidence: 352 untyped binaries remain after the full-install audit,
  in named families (`README.md:60-63,131-133`): 0xFA-header payloads,
  FF00 8 KiB masks, 320x200 screen-media records, `00000F01` tables,
  increasing-u16 offset tables, XCC text headers. Depview `--audit`
  already logs heads and reasons per asset (`README.md:128-130`) but
  emits no clustered summary.
- User value: converts "91.9% decode" into a worklist; each family
  identified raises coverage measurably.
- Effort: S-M. Clustering over existing audit diagnostics.
- Dependencies: `cnc-deps` detect path, `cncdepview --audit` internals.
- Risks: none to shipped behaviour; report-only.
- Priority: P3. Valuable, but only after N1/N2 serve known formats.
- Status: DONE — `cncdepview --audit` clustered untyped/failed summary
  (`crates/depgui/src/main.rs:2072,2297`).

### N10. VQA v3 (high-colour) decoder

- What: decode VQA version 3 files currently rejected as unsupported.
- Evidence: `README.md:51` ("VQA version 3 is rejected with
  Unsupported"); `crates/vqa/src/lib.rs` doc lists VQA3 high-colour
  as not supported with named errors.
- User value: unknown until a v3 sample is in hand. No v3 file is
  referenced anywhere in-repo.
- Effort: L, and only estimable after a sample exists.
- Dependencies: `cnc-vqa`, `cnc-lcw-decode`.
- Risks: high. Spec and sample both missing; building blind repeats
  the AGENTS.md-vs-code drift problem (`docs/audit-project.md` F13).
- Priority: Later. Revisit when a v3 sample is available.
- Status: BLOCKED confirmed — sweep of all Steam installs found zero VQA v3
  samples (zero VQA != v2; movies are Bink2); decoder still rejects v3.

## Group 2 — Additions to existing tools

### A1. `cncassets` subcommands for tileset, FNT, palette

- What: `tileset info/render`, `fnt info/render`, `pal info/convert`
  subcommands, matching the existing `shp`/`aud`/`vqa` pattern.
- Evidence: usage block has no such subcommands
  (`crates/cli/src/main.rs:141-156`); tileset/FNT/palette handling is
  inspect-only (`crates/cli/src/main.rs:480-481,605-630`).
- User value: parity — every decoded format reachable from the CLI,
  scriptable without a GUI.
- Effort: S each once N5/N6 land; M total.
- Dependencies: `cnc-tileset`, `cnc-imaging`, new `cnc-fnt` (N5).
- Risks: low.
- Priority: P2. Directly enables N2 batch over these formats.
- Status: DONE — `tileset`/`fnt`/`pal` subcommands shipped
  (`crates/cli/src/main.rs:174-183`).

### A2. In-place MIX editing (`mix add/remove/replace`)

- What: modify an existing classic MIX without extract-and-recreate:
  add a file, replace an entry by name, remove an entry, list with
  resolved names where INI tokens provide them.
- Evidence: `cnc-mix` writes only whole new classic archives
  (`crates/mix/src/lib.rs:384` `create`, 6-byte header);
  `README.md:54-56` states writing is classic unencrypted only.
  External precedent: XCC MIX Editor edits MIX files [external].
- User value: the daily modding operation. Extract-recreate loses
  entry order and any archive-level properties.
- Effort: M for classic in-place edit (parse, splice, rewrite);
  L for encrypted/digest writing (reverse of the RSA/Blowfish read
  path in `crates/mix/src/lib.rs:260-330`, using vendored
  `cnc_pkstraw`/`cnc_blwstraw`).
- Dependencies: `cnc-mix` only.
- Risks: in-place rewrite must be atomic (temp file + rename) or a
  crash corrupts the user's archive; encrypted writing is unproven
  until a written archive reopens in the game.
- Priority: P2 classic; Later encrypted until classic ships.
- Status: DONE (classic + encrypted write, digest) — `mix create --encrypted [--digest]`;
  digest = SHA1(data section), verified vs 2 real files by probe, synthetic tests;
  game acceptance unverified; plain-digest 0x0001 not written.

### A3. `cncviewer` parity: FNT, tileset, AUD playback, frame export

- What: (a) FNT atlas and tileset atlas preview kinds, reusing
  depview decoders; (b) AUD playback with playhead, reusing
  depview's `AudioTrack`; (c) export-all-frames and a frame strip;
  (d) recent-files slot.
- Evidence: viewer content kinds stop at image/anim/audio-waveform/
  palette (`crates/gui/src/content.rs:100-143,342-354`); depview
  already has FNT (`crates/depgui/src/preview.rs:755`), tileset
  (`:763`), and audio playback (`:56-165` `AudioTrack`, temp-WAV
  child process). `docs/UX_UI.md:750,779,808` reserves future slots
  for recent files, frame strip, and playback scrubber — planned,
  not implemented.
- User value: two GUIs currently show different format sets for the
  same assets; users must know which binary to open.
- Effort: M. Mostly extraction of depview preview code into shared
  use, plus viewer wiring.
- Dependencies: `cnc-gui` (viewer), `cnc-depgui` preview module,
  `cnc-fnt` (N5), `cnc-tileset`.
- Risks: `AudioTrack` shells out to an external player via temp WAV
  (`crates/depgui/src/preview.rs:52-87`); porting it inherits that
  fragility. Decide on a real audio backend first (see I2).
- Priority: P2.
- Status: DONE — FNT/tileset kinds, rodio AUD playback, export-all-frames,
  recent-file slot shipped (`crates/gui/src/content.rs:26-27,528-549`;
  `crates/gui/src/main.rs:1088,1141`); frame strip shipped (`crates/gui/src/render.rs:878+`).

### A4. `cncdepview`/`cncdeps`: loose-directory scan mode

- What: `scan_root` gains a loose mode: walk a directory tree of
  loose files (not just `*.MIX`), type each file, and derive INI
  references from loose INI files.
- Evidence: scan walks `*.MIX` only (`crates/deps/src/scan.rs:13,114-116`);
  INI references derive only from INI entries inside archives
  (`crates/deps/src/scan.rs:245-282`).
- User value: prerequisite for N1 validation and for inspecting a mod
  folder before packing. Also serves users with extracted installs.
- Effort: M. Reuse `detect_kind` and `parse_ini`; new walk and node
  provenance (loose path vs archive entry).
- Dependencies: `cnc-deps` only.
- Risks: graph schema change (new provenance in `detail` strings);
  keep JSON compatible or version it.
- Priority: P1. N1 depends on it.
- Status: DONE — loose scan shipped (`ScanOptions::loose`, `crates/deps/src/scan.rs:2,15`;
  `cncdeps --loose`).

### A5. LCW compressor in `cnc-lcw-decode`

- What: `compress(src, dest)` inverse of `uncompress`, even if
  literal-only (no back-references) in v1.
- Evidence: crate exposes only `uncompress`
  (`crates/lcw/src/lib.rs:33`); SHP/VQA/WSA all consume it decode-side
  (`crates/shp/src/lib.rs:223-225`, `crates/vqa/src/lib.rs:679`).
- User value: none directly; it is the foundation every encoder
  (N3, A2 encrypted path, any WSA/VQA write) stands on.
- Effort: S for literal-only (valid stream, poor ratio); M for
  back-reference matching.
- Dependencies: `cnc-lcw-decode` only.
- Risks: literal-only output is game-valid but bloated; label it
  honestly in docs so nobody ships it as final.
- Priority: P1 as foundation. Cheapest unblock in this document.
- Status: DONE — `compress` shipped (`crates/lcw/src/lib.rs:44`); back-reference
  matching shipped via N12.

### A6. PCX and PAL writers in `cnc-imaging`

- What: `Image::save` gains `.pcx`; add `write_pal`.
- Evidence: save supports png/tga/bmp/ppm by extension
  (`crates/imaging/src/lib.rs:144`); PCX is read-only
  (`crates/imaging/src/pcx.rs` decode only); no PAL writer exists
  (grep: no `write_pal`/`save_pal` in `crates/`).
- User value: round-trip image workflows (convert to game-native PCX
  for modding; write palettes for N4/N3).
- Effort: S. PCX 8-bit paletted writer mirrors the reader layout in
  `crates/imaging/src/pcx.rs:5-8`.
- Dependencies: `cnc-imaging` only.
- Risks: low; round-trip test against own reader.
- Priority: P3. Nice-to-have until N3/N4 need it.
- Status: DONE — `save_pcx` and `write_pal` shipped
  (`crates/imaging/src/lib.rs:148,215`).

### A7. Fuzzing harness for all decoders

- What: `cargo fuzz` targets (new dev-dependency `cargo-fuzz` /
  `libfuzzer-sys`, named here per contract) feeding arbitrary bytes
  to every `decode` entry point: imaging, shp, mix, aud, vqa, lcw,
  tileset, deps `from_json`.
- Evidence: `docs/audit-project.md` F1/F2/F4 were panics/DoS found by
  hand probes (BMP short file, PCX `bytes_per_line`, JSON id padding);
  no fuzz target exists in the workspace today. Test counts are
  healthy (197 `#[test]` across crates) but fixtures are happy-path
  synthetic (`AGENTS.md:9`).
- User value: every input here is an untrusted game/mod file; fuzzing
  is the systematic version of the audit probes.
- Effort: M. Harness wiring is mechanical; triage is the real cost.
- Dependencies: new `cargo-fuzz` tooling only; no runtime deps.
- Risks: CI time; keep fuzz runs nightly/short, not per-push.
- Priority: P2. Prevents the exact defect class this repo keeps
  shipping.
- Status: DONE — fuzz targets for all decoders (15 targets in `fuzz/fuzz_targets/`),
  including fnt/map/png via D2 and meg/ted/mappack; long fuzz DONE (15 targets
  x 30s clean, ~11M runs, 0 crashes).

### A8. Reconcile `AGENTS.md` frozen specs with implemented formats

- What: update the wave-1 contract sections for SHP/AUD/VQA-IMA to
  the implemented layouts, mark real-file verification claims
  `[external, not reproducible here]` as README already does.
- Evidence: `docs/audit-project.md` F13 and contract matrix: AGENTS.md
  SHP header, AUD header/codecs, and IMA block-header specs diverge
  from `crates/shp/src/lib.rs:1-20`, `crates/aud/src/lib.rs:1-20`.
  `AGENTS.md:55-112` still states the old specs.
- User value: contributors and future agents build against AGENTS.md;
  wrong specs produce wrong code.
- Effort: S. Documentation only.
- Dependencies: none.
- Risks: none. This is the cheapest item in the document.
- Priority: P2 (do first; see build order).
- Status: DONE — wave-1 and wave-2 specs reconciled (see Wave 5 D4).

## Group 3 — Integrations and workflow

### I1. Mod-pack pipeline command (`cncassets mod build`)

- What: one command chaining A4 loose scan, reference validation,
  MIX build (A2), rescan, and `--audit`-style decode check, with a
  single pass/fail report.
- Evidence: all stages exist separately — scan
  (`crates/deps/src/scan.rs:13`), INI derivation (`:271-282`), MIX
  create (`crates/mix/src/lib.rs:384`), audit decode
  (`README.md:128-133`) — but no command composes them; `cncassets`
  usage has no mod command (`crates/cli/src/main.rs:141-156`).
- User value: "build my mod and tell me if it is valid" in one step,
  instead of four tools and manual glue.
- Effort: M once N1/A4 exist; L before them. Sequence-dependent.
- Dependencies: `cnc-mix`, `cnc-deps`, cli internals.
- Risks: pipeline failure reporting must distinguish pack errors
  from validation errors or users cannot act on it.
- Priority: P2, after N1.
- Status: DONE — shipped as `cncassets mod build` (`crates/cli/src/main.rs:185`);
  same surface as N1.

### I2. Real audio backend for the GUIs

- What: replace depview's temp-WAV-plus-external-player playback
  with an in-process backend (new dependency: `rodio` or `cpal` —
  named here; neither is in any manifest today).
- Evidence: `AudioTrack` writes a temp WAV and spawns a child player,
  stopping it on drop (`crates/depgui/src/preview.rs:52-87,165`);
  no audio crate appears in `crates/depgui/Cargo.toml` or
  `crates/gui/Cargo.toml` (winit + softbuffer only). `AGENTS.md:7`
  forbids new deps beyond manifests without coordination — this item
  is that coordination request.
- User value: reliable AUD/VQA-audio playback in both GUIs (A3b
  depends on it); no orphan player processes.
- Effort: M. Backend swap behind the existing `AudioTrack` API.
- Dependencies: new `rodio`/`cpal`; `cnc-aud` samples already decoded.
- Risks: platform audio quirks; keep the temp-WAV path as fallback
  during transition.
- Priority: P3. Quality-of-life, not capability.
- Status: DONE — in-process rodio playback in both GUIs
  (`crates/gui/Cargo.toml:25`, `crates/depgui/Cargo.toml:24`); backend code is
  duplicated per GUI (see Wave 5 N16).

### I3. Shell completions and man pages

- What: generate bash/zsh/fish completions and man pages from the
  existing usage strings.
- Evidence: parsing is hand-rolled by contract (`AGENTS.md:115,185`);
  usage text is centralized per binary
  (`crates/cli/src/main.rs:140-181`, `crates/depcli/src/main.rs:109-113`),
  so generation needs no parser change.
- User value: discoverability for CLI-first users; zero behaviour
  change.
- Effort: S. Static generation from usage constants plus a
  `--completions` hidden flag per binary.
- Dependencies: none new.
- Risks: generated files drift from usage strings; add a test that
  regenerates and diffs.
- Priority: P3.
- Status: DONE — `--completions`/`--man` shipped for `cncassets`/`cncdeps`/`cncconvert`
  (`crates/cli/src/main.rs:86-98,337`); convert parity via D3.

### I4. Optional ffmpeg mux for VQA decode

- What: `vqa decode --mux out.mp4` shells out to ffmpeg (named
  external dependency, not a crate) to combine decoded frames and
  WAV into one playable file.
- Evidence: decode already emits frames plus WAV separately
  (`crates/cli/src/main.rs:128` usage); README verification was done
  against ffmpeg externally (`README.md:39`), so ffmpeg is already
  the de-facto reference player in this project's workflow.
- User value: one playable artifact instead of a frame directory.
- Effort: S. Subprocess plus temp frame handling.
- Dependencies: external `ffmpeg` binary at runtime; no crate deps.
- Risks: ffmpeg absent on user machines; must degrade to current
  behaviour with a clear message.
- Priority: P3.
- Status: DONE — shipped as `vqa decode --mux` via external ffmpeg
  (`crates/cli/src/main.rs:166,2201-2261`).

### I5. CI: nightly fuzz + optional real-asset smoke

- What: extend the existing CI (`.github/workflows/ci.yml`) with a
  nightly fuzz run (A7) and an env-gated smoke test that runs
  `--audit` against a real install when `CNC_STEAM_DATA` is present.
- Evidence: CI exists but only builds/tests synthetic fixtures;
  real-file claims are external and unreproducible in-repo
  (`README.md:31-32`, `docs/audit-project.md` F13). `AGENTS.md:139`
  already defines the `CNC_STEAM_DATA` convention to reuse.
- User value: catches decoder regressions on real files without
  committing game assets (which `AGENTS.md:9` forbids).
- Effort: S-M.
- Dependencies: A7 harness; CI runner with a local install (self-hosted
  or manual trigger only — hosted runners have no install).
- Risks: none to users; CI time only.
- Priority: P3.
- Status: DONE — nightly fuzz workflow, env-gated real-asset smoke job, and
  golden harness + smoke loop shipped (`.github/workflows/fuzz-nightly.yml`; see
  Wave 5 N17); golden real meg+map runs PASS with `CNC_STEAM_DATA`.

## Group 4 — Explicitly NOT recommended
Status note: implemented items N1-N9/A1-A8/I1-I5 done. Continuation wave also done:
encrypted MIX write with digest (SHA1(data section); game acceptance unverified),
AUD ADPCM encode (IMA + Westwood; game bit-exactness unverified), R2 minimal raw
VQA/WSA encoder (game playback unverified), standalone `cncconvert` binary
(`crates/convert`, parity with `batch`), map parser+preview (`cnc-map`, `map
info/dump`, viewer Map kind; no editor). Still BLOCKED: N10 (VQA v3), R1 editor, R5.

### R1. Full map/level editor

- Why not: tileset support is 24x24 icon decode plus RA map dims
  (`crates/tileset/src/lib.rs:1-6`); there is no map format parser,
  no placement model, no game-logic layer in-repo. A level editor is
  a second product, not a tool addition. Revisit only if a map
  format crate exists first.
- Priority: Reject.
- Status: BLOCKED (editor) — parser+preview DONE (`cnc-map` crate, `map info/dump`,
  viewer Map kind); BIN 64x64 crop helps (N13); TED CH byte decode DONE in
  `cnc-meg` `decode_ch` (real MOBIUS chunk sizes [57,1954686,8,376,8] + MODELS
  [629] exact probe match); TED structural parse DONE in `cnc-meg` (`parse_ted`,
  20 planes, 311x311 real smoke); ALO parser DONE (`cnc-meg` `parse_alo`, real
  MODELS smoke roots [512,1536], names exact); TED probe: chunk2 var-records +
  20 uniform 311x311 planes, descriptor 311x40=12440 link; TED semantics
  BLOCKED (n=1, planes unnamed), editing UX still blocked; no editing shipped.

### R2. VQA/WSA encoder

- Why not (original): no encoder precedent in-repo, no v3 spec/sample (N10),
  and video encoding quality is a research project. Decode plus
  ffmpeg mux (I4) covers the realistic need.
- Priority: Reject (original).
- Status: DONE (minimal) — R2 minimal raw VQA/WSA encoder shipped (`vqa encode`,
  `wsa encode`); game playback unverified. Full-quality encoding remains out of scope.

### R3. GUI pixel-painting SHP editor

- Why not: OS SHP Builder already serves TS/RA2 shape building
  [external]; a paint editor is L effort with the hardest UX in the
  document. The CLI builder (N3) serves the same modders at a
  fraction of the cost. Revisit only after N3 ships and demand is
  proven.
- Priority: Reject for now.
- Status: UNBLOCKED by N3+A3 — minimal paint mode implemented in cncviewer (see docs/UX_UI.md
  cncviewer keys; no test counts claimed here).

### R4. Unifying the four binaries or adopting clap

- Why not: `AGENTS.md:115,185` freezes hand-rolled parsing;
  `docs/audit-ui.md` non-goals agree. The four-binary split
  (assets/deps × CLI/GUI) is coherent. Spend effort on surfaces,
  not on re-plumbing.
- Priority: Reject.
- Status: REJECT STANDS — AGENTS frozen hand-rolled parsing; revisit only by explicit contract change.

### R5. TS/RA2-era formats (TS SHP variant, voxel/HVA, RA2 MIX write)

- Why not: project scope is Remastered TD/RA data (`README.md:3-4`);
  no TS/RA2 format code exists in any crate. Each such format is a
  new decoder project competing with N1-N3 for the same hours.
- Priority: Reject until TD/RA surface is complete.
- Status: BLOCKED — no spec/sample in repo, TD/RA scope.

### R6. Web service, telemetry, auto-update

- Why not: no evidence of demand; tools operate on local files by
  design (`AGENTS.md:4`). Adds hosting and privacy surface for zero
  stated user value.
- Priority: Reject.
- Status: REJECT STANDS — no demand evidence, local-files design.

### R7. Rewriting the vendored transpiled crates

- Why not: MIX crypto/CRC/palette vendored crates under
  `crates/vendor/` are byte-faithful migrations; `cnc-mix` depends on
  them by path (`crates/mix/Cargo.toml`). Rewriting risks silent
  crypto divergence for no user-visible gain.
- Priority: Reject.
- Status: REJECT STANDS — crypto divergence risk, no gain.

## Suggested build order
> Historical section, retained for provenance. The build order below was written
> before the continuation wave landed; its future-tense steps are completed, not
> pending. The patch note at the end of step 11 (encrypted MIX write, AUD ADPCM
> encode, R2 minimal VQA/WSA encoder, standalone `cncconvert`) records part of
> that completion and supersedes the future tense above it. Current open work is
> the Wave 5 audit additions section below, not this order.

### Top 5 priorities

- **A8. Reconcile `AGENTS.md` frozen specs** — Priority: P2 (do first); build #1.
  Foundation: stops future work building on wrong specs; S effort, zero risk.
- **A5. LCW compressor in `cnc-lcw-decode`** — Priority: P1 as foundation; build #2.
  Cheapest unblock: foundation every encoder (N3, A2 encrypted path) stands on.
- **A4. Loose-directory scan mode** — Priority: P1; build #3. Prerequisite for N1.
- **N2. `cncconvert` batch conversion** — Priority: P1; build #4. Immediate
  daily-driver value over formats that already decode; no new format risk.
- **N1. `cncmodpack` loose mod to validated MIX** — Priority: P1; build #8.
  Highest-leverage gap, sequenced last: payoff for A4 + A2 + audit; needs both first.

1. **A8 (AGENTS.md reconciliation)** — S effort, zero risk, stops
   future work building on wrong specs. Always first.
2. **A5 (LCW compressor, literal-only)** — S, unblocks every encoder
   below. Foundation before features.
3. **A4 (loose-directory scan)** — M, prerequisite for N1 and I1;
   reuses existing INI/detect code.
4. **N2 (batch converter)** — M, immediate daily-driver value over
   formats that already decode; no new format risk.
5. **N4 + A6 (palette tool and writers)** — S, small and complete;
   palette writing feeds N3 quantization.
6. **N5 + N6 + A1 (FNT crate, tileset CLI, subcommand parity)** —
   M total; extraction of already-working GUI decoders into shared
   crates and CLI surfaces.
7. **N3 (SHP builder)** — L, starts only after A5 + N4; round-trip
   proof required before release.
8. **A2 classic (in-place MIX edit), then N1/I1 (modpack pipeline)**
   — L combined; the pipeline is the payoff for A4 + A2 + audit.
  Encrypted MIX writing: DONE (`mix create --encrypted [--digest]`).
9. **N7 (cncdiff), A7/I5 (fuzzing + CI), N9 (triage harness)** — M/S;
   hardening and visibility once the write path exists.
10. **A3 (viewer parity), N8 PCM (AUD encode phase 1), I2-I4
    (audio backend, completions, ffmpeg mux)** — M/S polish items,
    order among them by user demand.
11. **N10 (VQA v3)** — Later/BLOCKED, gated on a sample/spec. Done since this
    order was written: N8 ADPCM encode (IMA + Westwood, game bit-exactness
   unverified), encrypted MIX write with digest (game acceptance unverified),
   R2 minimal raw VQA/WSA encoder (game playback unverified),
    standalone `cncconvert` binary (`crates/convert`, parity with `batch`).

Rationale in one line: foundations (specs, LCW) first, then read-side
breadth (batch, parity), then write-side depth (SHP, MIX, modpack),
then hardening (fuzz, diff), then polish.

## Wave 5 audit additions

Numbering scheme for this section: `F` = fix-now defects (F1-F15, P1 first);
`N11+` continues Group 1 numbering for new tools/additions; `D` = docs/CI
hardening. Every item cites evidence file:line from the code+docs audits,
with effort (S/M/L, per the Effort scale at the top) and priority.
- Statuses updated for Wave 5 implementation; see per-item Status lines and Counts.

### Fix-now defects

### F1. `mix create` registers file stem, not file name (P1)

- Evidence: `crates/cli/src/main.rs:1009-1013` uses `crc(file_stem)`;
  `mod build` uses the full file name (`crates/cli/src/main.rs:3035-3038`).
  Tests pin the stem behaviour (`crates/cli/src/main.rs:3345,3995`).
- Effort: S. Priority: P1.
- Status: DONE — FixWaveVerifier PASS (prior wave).

### F2. Wrapped-key RNG has no OS entropy (P1)

- Evidence: `crates/mix/src/lib.rs:498-526` seeds SplitMix64 from
  time^pid^counter only; no OS entropy source.
- Effort: M. Priority: P1.
- Status: DONE — FixWaveVerifier PASS (prior wave).

### F3. SHA1 digest written but never verified on open (P1)

- Evidence: digest written at `crates/mix/src/lib.rs:545,791`; open paths
  verify length only (`crates/mix/src/lib.rs:380-395,139-150`).
- Effort: S-M. Priority: P1.
- Status: DONE — FixWaveVerifier PASS (prior wave).

### F4. MIX create writes are non-atomic

- Evidence: plain `fs::write` at `crates/mix/src/lib.rs:473,794`; an atomic
  temp+rename pattern already exists in `rewrite_classic`
  (`crates/mix/src/lib.rs:837-895`).
- Effort: S. Priority: P2.
- Status: DONE — FixWaveVerifier PASS (prior wave).

### F5. `mod build` accepts outdir inside or equal to moddir

- Evidence: no rejection at `crates/cli/src/main.rs:2942-2952,3008-3055`;
  a batch guard exists at `crates/cli/src/main.rs:2799-2803`.
- Effort: S. Priority: P2.
- Status: DONE — FixWaveVerifier PASS (prior wave).

### F6. Map error Display can overflow (panic)

- Evidence: `crates/map/src/lib.rs:123` multiplies unchecked; reachable with
  `Width=u32::MAX` via `crates/cli/src/main.rs:1065`; the no-panic doc claim
  at `crates/map/src/lib.rs:54` is false for this path.
- Effort: S. Priority: P2.
- Status: DONE — FixWaveVerifier PASS (prior wave).

### F7. VQA encoder silently truncates frame count at u16::MAX

- Evidence: `crates/vqa/src/lib.rs:494` clamps with `min(u16::MAX)`;
  WSA rejects instead (`crates/vqa/src/lib.rs:856-860`).
- Effort: S. Priority: P2.
- Status: DONE — FixWaveVerifier PASS (prior wave).

### F8. AUD IMA odd frames decode an extra padded sample

- Evidence: `crates/aud/src/lib.rs:368-390,117-124`; a test pins the extra
  sample (`crates/aud/src/lib.rs:975-980`).
- Effort: S-M (decide spec first). Priority: P2.
- Status: DONE — resolved; decode truncates to `output_size / 2`.

### F9. Imaging TGA footer check is dead code

- Evidence: `crates/imaging/src/lib.rs:185` compares 17 bytes against a
  16-byte literal; correct form exists at `crates/cli/src/main.rs:523` and
  `crates/deps/src/lib.rs:475`.
- Effort: S. Priority: P2.
- Status: DONE — FixWaveVerifier PASS (prior wave).

### F10. GUI/depgui predictable temp WAV paths follow symlinks

- Evidence: `crates/gui/src/main.rs:1350-1358,674`;
  `crates/depgui/src/preview.rs:396-403`, and the write error is ignored at
  `crates/depgui/src/preview.rs:220`.
- Effort: M. Priority: P2.
- Status: DONE — FixWaveVerifier PASS (prior wave).

### F11. Depgui spring layout is O(n^2 * iter) with linear edge scans

- Evidence: `crates/depgui/src/main.rs:576-663` uses linear
  `visible.contains` per edge; the node cap warns only after layout runs.
- Effort: M. Priority: P2.
- Status: DONE — FixWaveVerifier PASS (prior wave).

### F12. CLI PNG decoder is stranded and skips CRC/Adler checks

- Evidence: hand-rolled decoder at `crates/cli/src/main.rs:1749-1889` with no
  CRC/Adler verification; `load_image` has no PNG branch
  (`crates/imaging/src/lib.rs:176-193`) despite PNG save via the `png` crate.
- Effort: M (see N11). Priority: P2.
- Status: DONE — resolved via N11 (PNG decode in `cnc-imaging`).

### F13. Batch output claiming is TOCTOU-prone (dangling symlink)

- Evidence: `crates/cli/src/main.rs:2697-2710` and
  `crates/convert/src/main.rs:253-266`.
- Effort: M. Priority: P2.
- Status: DONE — FixWaveVerifier PASS (prior wave).

### F14. `shp info` help text prints the map usage string (trivial)

- Evidence: `crates/cli/src/main.rs:158`.
- Effort: S. Priority: P3 (trivial fix-now).
- Status: DONE — FixWaveVerifier PASS (prior wave).

### F15. FNT `preview_image` indexes unchecked (public crate)

- Evidence: `crates/fnt/src/lib.rs:184` (`pub` surface from N5).
- Effort: S. Priority: P3.
- Status: DONE — resolved; preview bounds checked.

### New tools and additions (N11+)

### N11. PNG decode in `cnc-imaging` via the existing `png` crate

- Evidence: F12 above; kills the stranded CLI inflate decoder, enables GUI/
  depgui PNG preview and PNG input to image conversion. Add a fuzz target.
- Effort: M. Priority: P2.
- Status: DONE — PNG decode in `cnc-imaging`; CLI delegates to it, stranded decoder deleted.

### N12. Real LCW compressor with back-references

- Evidence: literal-only `compress` expands input (`crates/lcw/src/lib.rs:8-13,44`);
  SHP/VQA/WSA encoders inherit the bloat.
- Effort: M. Priority: P2.
- Status: DONE — LCW compressor with back-references shipped.

### N13. Map BIN 64x64-grid crop plus RA MapPack/OverlayPack decode

- Evidence: real BINs (8192B) are rejected at `crates/map/src/lib.rs:42-52`;
  crop by `[Map]` X/Y/W/H; RA MapPack/OverlayPack blobs are currently raw.
- Effort: L. Priority: P2.
- Status: DONE — BIN 64x64 crop DONE; MapPack/OverlayPack base64 decode plus
  segmented-LCW payload decode DONE (128x128 planes, crop helpers; real RA INI
  map info smoke exit 0); extra-plane semantics solved+documented (sub-cell
  footprint index, 255 sentinel); viewer tile-plane render DONE (renders inspected).

### N14. FNT encoder

- Evidence: `cnc-fnt` is decode-only today (`crates/fnt/src/lib.rs`); no
  encode/write surface exists in `crates/fnt` or the CLI (`fnt info/render` only).
- Effort: M. Priority: P3.
- Status: DONE — FNT encoder shipped.

### N15. Shared batch crate for cli/convert

- Evidence: batch/sniff logic is duplicated between `crates/cli/src/main.rs`
  and `crates/convert/src/main.rs` and has already diverged (palette, audio,
  mux handling).
- Effort: M. Priority: P3.
- Status: DONE — shared batch crate shipped; cli/convert delegate to it.

### N16. Shared rodio backend crate for gui/depgui

- Evidence: rodio playback is implemented twice (`crates/gui/src/main.rs:88-127`,
  `crates/depgui/src/preview.rs:14-58`); see also F10.
- Effort: M. Priority: P3.
- Status: DONE — shared audio-backend crate shipped; gui/depgui delegate to it.

### N17. Golden real-asset harness (decode, re-encode, decode-compare)

- Evidence: encrypted MIX, ADPCM, VQA/WSA and SHP-build paths are synthetic-only;
  the env-gated smoke job runs `mix list` only (`.github/workflows/fuzz-nightly.yml`).
  Run decode + re-encode + decode-compare on a self-hosted runner with a real install.
- Effort: L. Priority: P2.
- Status: DONE — golden harness + real-install golden run PASSED
  (`CNC_STEAM_DATA` default install, 26.89s, no mismatch); golden real meg+map
  runs PASS with `CNC_STEAM_DATA`; nightly CI execution still unverified.

### N18. MEG container probe

- Evidence: `MOVIES.MEG`/`MAPS.MEG` are unprobed anywhere in `crates/`;
  prerequisite for N10/R1-style work on those containers.
- Effort: S-M. Priority: P3.
- Status: DONE — MEG reader crate + `meg list`/`meg extract` shipped; TED CH
  decode + `parse_ted` structural parse DONE; ALO parser DONE (`parse_alo`,
  real MODELS smoke roots [512,1536], names exact); TED semantics BLOCKED (n=1).

### N19. `mix extract --force` (no silent overwrites)

- Evidence: extract overwrites silently at `crates/cli/src/main.rs:994` and
  `crates/convert/src/main.rs:349`.
- Effort: S. Priority: P3.
- Status: DONE — `extract --force` shipped in cli + convert.

### N20. Validate `wav_bytes` inputs (overflow-safe)

- Evidence: `crates/aud/src/lib.rs:394-418` accepts unvalidated lengths/rates.
- Effort: S. Priority: P2.
- Status: DONE — `wav_bytes` inputs validated (overflow-safe).

### N21. Structured source references in depgui preview

- Evidence: `load_bytes` splits the detail string on `:` at
  `crates/depgui/src/preview.rs:418`; carry a structured ref instead.
- Effort: S. Priority: P3.
- Status: DONE — structured source references shipped in depgui preview.

### N22. Unify the two palette quantization policies

- Evidence: CLI policy at `crates/cli/src/main.rs:1369-1399` vs imaging PCX
  policy at `crates/imaging/src/pcx.rs:61-85`.
- Effort: M. Priority: P3.
- Status: DONE — shared `quantize_nearest` policy shipped.

### N23. Guard VQA encode allocations and palette truncation

- Evidence: 1MB zero codebook/frame allocation and silent 6-bit palette
  truncation at `crates/vqa/src/lib.rs:530,560-562`.
- Effort: S. Priority: P3.
- Status: DONE — allocation reuse + CLI warn shipped.

### Docs/CI hardening (D)

### D1. Docs-drift automation test

- Evidence: README claims two CLIs and omits `cncconvert` (`README.md:4,22-23`);
  UX_UI inventories four binaries (`docs/UX_UI.md:47,929`). Regenerate usage
  strings in a test and assert README/UX_UI/AGENTS.md contain the tokens.
- Effort: S-M. Priority: P2.
- Status: DONE — docs-drift automation test shipped.

### D2. Fuzz targets for fnt/map/png plus PR fuzz compile check

- Evidence: `fuzz/fuzz_targets/` has no fnt/map/png target; the fuzz crate is
  excluded from the workspace and never compiled on PRs (`.github/workflows/ci.yml:13`).
- Effort: S. Priority: P2.
- Status: DONE — fuzz targets for fnt/map/png + PR fuzz compile check shipped.

### D3. `cncconvert` completions/man parity

- Evidence: `crates/convert/src/main.rs` has no `--completions`/`--man`
  (contrast `crates/cli/src/main.rs:86-98,337`); see I3 status.
- Effort: S. Priority: P3.
- Status: DONE — `cncconvert` completions/man parity shipped.

### D4. Reconcile AGENTS.md / UX_UI.md / README.md with shipped surfaces

- Evidence: AGENTS.md wave-2 `cncdeps` contract omits diff/--loose/--json/
  completions (`AGENTS.md:210-218`); UX_UI `cncassets` frame is stale
  (`docs/UX_UI.md:97,233`) and `cncdeps` omits diff/loose/json (`:270,362`);
  README MIX row claims classic-only writing (`README.md:54`), SHP/AUD rows
  omit encode (`README.md:36-38`), layout omits fnt/convert/map crates, GUI
  keys incomplete (`README.md:104`); viewer MAP kind undocumented in UX_UI
  and omitted from the gui usage string (`crates/gui/src/main.rs:1820`).
- Effort: M. Priority: P2.
- Status: DONE — AGENTS.md / UX_UI.md / README.md reconciled with shipped surfaces.

### D5. CI hardening: clippy, fmt, --locked, MSRV, release build

- Evidence: `.github/workflows/ci.yml:13` runs `cargo test --workspace` only
  (no `--locked`, clippy, fmt, or release job); MSRV is declared at
  `Cargo.toml:10` but never checked.
- Effort: S. Priority: P2.
- Status: DONE ungated — fmt/clippy CI jobs have no continue-on-error; fmt
  clean, clippy `-D warnings` clean (112 fixed / 6 allowed).

## Counts

- Group 1 New tools: 10 items (N1-N10) — 9 DONE, 1 BLOCKED (N10).
- Group 2 Additions: 8 items (A1-A8) — 8 DONE.
- Group 3 Integrations: 5 items (I1-I5) — 5 DONE.
- Group 4 Not recommended: 7 items (R1-R7) — 2 DONE-minimal (R2, R3), 1 BLOCKED
  editor (R1), 1 BLOCKED (R5), 3 REJECT STANDS (R4, R6, R7).
- Wave 5 fix-now defects: 15 items (F1-F15) — 15 DONE (F1-F14
  FixWaveVerifier PASS prior wave; F15 fnt bounds Wave A; F8/F12 resolved).
- Wave 5 new tools/additions: 13 items (N11-N23) — 13 DONE.
- Wave 5 docs/CI hardening: 5 items (D1-D5) — 5 DONE (D5 fmt/clippy ungated;
  fmt clean, clippy `-D warnings` clean).
- Total: 63 items (30 pre-Wave-5 + 33 Wave 5).
- Test count note: 441 passed, 0 failed, 1 ignored (`cargo test --workspace`;
  434 + 5 ALO + 2 golden wrappers; AuditFixVerifier).
- Audit-fix wave done: MapPack encoder, fuzz targets meg/ted/mappack (15 total),
  NewCodeAudit F-wave2 fixes (caps/truncation/TED memo/batch claims/gui leak/lcw naming).
- Long fuzz DONE: 15 targets x 30s clean (~11M runs, 0 crashes); golden real
  meg+map PASS with `CNC_STEAM_DATA`; ALO parser DONE (see R1/N18).
