# cnc-asset-tools

Asset tools for Command & Conquer Remastered Collection (Tiberian Dawn and
Red Alert data), in Rust. Three CLIs and two winit GUIs plus shared format
crates. Reuses the byte-faithful transpiled crates vendored under
`crates/vendor/` (MIX crypto, CRC, palette, support) where they exist,
and implements the formats that were still missing. LCW decompression uses a
new bounds-checked decoder (`crates/lcw`) so malformed assets cannot crash the
viewer (the transpiled decoder segfaulted on random input found by `--audit`).

## Build

```sh
cargo build --workspace --release
cargo test --workspace
```

Binaries (in `target/release/`):

| Binary | Purpose |
|---|---|
| `cncassets` | CLI: discover/inspect/help; MIX list/find/extract/create/add/remove/replace; MEG list/extract; MAP info/dump; SHP info/render/build; AUD info/decode/encode; VQA/WSA info/decode/encode (+mux); img/pal/tileset/fnt info+convert/render; batch; mod build |
| `cncviewer` | GUI: MIX browser, SHP/WSA/VQA playback, PCX/TGA/BMP view, AUD waveform, PAL grid |
| `cncdeps` | CLI: build/query/export the asset dependency graph |
| `cncdepview` | GUI: interactive dependency graph plus asset preview/playback (SHP/WSA/VQA/images, AUD waveforms with audio playhead/time, palettes, MIX metadata) |
| `cncconvert` | CLI: standalone recursive batch converter (`cncconvert [--force] <indir> <outdir>`); AUD->WAV, SHP/VQA/WSA->PNG frames, images->PNG, MIX->extracted entries |

![cncdepview archive focus](docs/depview.png)

## Format support

Verified against the shipped Remastered install (25 GB, `Data/CNCDATA`) and
OpenRA sample assets `[external, not reproducible here]`:

| Format | Status | Evidence |
|---|---|---|
| MIX (classic + Remastered encrypted/digest) | read, extract, create/add/remove/replace (classic, encrypted, digest writers; game acceptance unverified) | Header size is the data-section length (verified on all 131 classic archives); encrypted indexes decrypt with the game RSA key, start after the 8-byte-padded cipher region, and honour the trailing SHA-1 digest flag; nested archives parse in memory |
| SHP (TD/RA) | decode + render + encode (`shp build`; bit-exactness unverified) | 265 real TD shapes decode; LCW, XOR-base and XOR-chain frames; OpenRA `afld.shp` renders |
| AUD (chunked, IMA + Westwood ADPCM) | decode + WAV + encode (`aud encode` pcm/ima/westwood; bit-exactness unverified) | Real TD `AUD.MIX` entry sample-identical to ffmpeg (1,059,486 samples) `[external, not reproducible here]` |
| VQA v1/v2 (FORM/WVQA, pal8) | decode video + SND2 audio | `SIZZLE.VQA` (451 frames) and a TD movie (251 frames) pixel-identical to ffmpeg on sampled frames; decoded audio bit-identical (379,994 samples) `[external, not reproducible here]` |
| WSA | decode + render | 9 real TD animations decode; frame-to-frame deltas coherent |
| Remastered LORES1/HIRES1 payloads | decode as SHP | 22/22 entries decode: low/high-res pairs (32x24 / 64x48) and two 50x39 animations; trailing zero sentinels are accepted |
| Terrain tilesets (TD C&C + Red Alert) | decode + map/atlas render | 24x24 indexed icons; TD `TEMPERAT.MIX` and RA nested template archives decode; RA map dims/icon map/land-type colour map parsed |
| PCX / TGA / BMP | read (PCX/TGA/BMP) and write (PNG/TGA/BMP/PPM) | synthetic fixtures + real PCX in viewer tests |
| PAL | raw 768-byte palette read | loose TD `TEMPERAT.PAL` |
| FNT v3 (TD/RA fonts) | decode + glyph-atlas preview | 23 real 4bpp fonts decode and render (CCLOCAL/LOCAL.MIX) |
| Text / INI / readme | detect + display | 583 real entries decode as text; non-text binaries show head/prefix |
| Dependency graph | scan MIXes, entry typing, INI references, palette edges, JSON/DOT/Mermaid/tree export | Real TD CD1 scan: 16,219 nodes, 1,880 contains and 14,316 reference edges |

Notes and limits (documented, not silent):

- VQA version 3 (15-bit high-colour) is rejected with `Unsupported`.
- VQA palettes can change mid-stream; `Animation::frame_palettes` carries the
  per-frame palette, and both frontends use it.
- MIX writing covers classic, encrypted-index (`--encrypted`), and
  digest (`--digest`, implies encrypted plus trailing SHA-1 over the
  data section) forms and writes the real Westwood data-section size
  field. Game acceptance of encrypted/digest writes is unverified.
  Reading handles classic, plain newer, encrypted and digest-bearing
  headers.
- Remastered `LORES1/HIRES1` payloads are standard TD/RA SHPs (32x24/64x48
  low/high pairs plus two 50x39 animations); all 22 decode, including the
  zero-offset sentinel table entries.
- Remaining full-install untyped blobs are non-media/proprietary families, all
  logged by `--audit`: 0xFA-header payloads, FF00 8 KiB masks, 320x200
  screen-media records (`40 01 c8 00`), `00000F01` tables, increasing-u16
  offset tables, and XCC text headers with binary tails.
- WSA has no frame-rate field; the decoder reports 15 fps.
- Audio stereo layout follows the interleaved Westwood convention; mono is
  the verified path.

## CLI examples

```sh
# Discover the Steam install and list its MIXes
cncassets discover

# MIX inspection and extraction (names resolve by CRC)
cncassets mix list MAIN.MIX
cncassets mix extract MAIN.MIX out/
cncassets mix find CONQUER.MIX TANK1.SHP
cncassets mix create new.mix FILE1 FILE2

# Shapes
cncassets shp info afld.shp
cncassets shp render afld.shp --palette TEMPERAT.PAL afld.png

# Audio and video
cncassets aud decode SOUND.AUD out.wav
cncassets vqa info INTRO.VQA
cncassets vqa decode INTRO.VQA frames/ --audio intro.wav
cncassets wsa decode ANIM.WSA --palette TEMPERAT.PAL frames/

# Anything
cncassets inspect mystery.bin

# Dependency graph
cncdeps scan ~/.local/share/Steam/steamapps/common/CnCRemastered/Data/CNCDATA/TIBERIAN_DAWN/CD1 --out td.json
cncdeps stats td.json
cncdeps tree td.json AUD.MIX --depth 2
cncdeps dot td.json --edge contains --out td.dot
cncdeps mermaid td.json --out td.mmd
cncdeps diff before.json td.json
cncdepview td.json

# Batch conversion and remaining formats
cncconvert assets out/
cncassets meg list MAPS.MEG
cncassets map info scenario.ini
cncassets fnt render font.fnt font.png
cncassets shp build unit.shp --palette game.pal frame0.png
cncassets aud encode horn.wav horn.aud
cncassets vqa encode frames intro.vqa --palette game.pal
```

## GUI keys

`cncviewer`: arrows/PgUp/PgDn select, Enter preview, Space play/pause, `s`
save current frame, `p` paint mode (Shape only; `[`/`]` cycle palette
index), `a` export-all frames, `r` reopen last path, `/` search list
labels, `F2` toggle font scale 1x/2x, Esc close, `q` quit; drag a file
onto the window or pass it as the argument. AUD playback uses rodio
in-process with a temp-WAV child-player fallback.

`cncdepview`: arrows/WASD pan, `+`/`-`/mouse-wheel zoom, click a node to
select and preview it (metadata plus image, animation/video playback,
audio waveform with playback, or palette swatches), `p` play/pause, `x`
export the current still to a unique
`cncdepview_preview_{epoch_millis}_{counter}.png`, `Esc` close preview,
`f` focus the selected node's neighbourhood, `n` cycle archives,
`t`/`g` layered/spring layout, `k`/`K` cycle edge filter forward/reverse,
`j` cycle node-kind filter, `l` toggle log panel, `v` toggle preview
panel, `/` search (Enter jumps), `r` reset view, `q` quit. Big
graphs open focused on the first archive at a readable zoom. Large categories
under an archive collapse into `Kind xN` group nodes (e.g. `Shape x262`); click
one to expand its members (up to 300) and click again to collapse. Each layer
wraps into a bounded grid (max 12 rows per column), the view auto-fits the
space left of the preview panel, and archives focus on click.

### Logging and audits

`cncdepview` logs to stderr, `cncdepview.log`, and an in-app panel (`l`):
INFO for selections/preview results, WARN when the typed decoder fails and a
fallback is tried, DEBUG for each decoder attempt and byte head (`--debug`),
ERROR for final decode failures. `--log <path>` picks the file; `--logs` opens
the panel at startup.

`cncdepview graph.json --audit` decodes every unique media asset, videos
included, with per-asset DEBUG diagnostics, and prints coverage plus failure
reasons. Full Remastered install (TD+RA, nested encrypted archives, deduped):
**4031/4384 unique assets decode (91.9%)** `[external, not reproducible here]`; 352 untyped binaries and 1 empty
entry remain, all logged with head bytes and per-decoder reasons. LORES1/HIRES1
payloads all decode as SHP; terrain tilesets decode via the tileset decoder.

Headless: `cncdepview graph.json --render out.png [--preview LABEL]
[--preview-frame N] [--overview] [--select LABEL] [--expand] [--audio-position SECS]
[--debug] [--logs]` writes the same canvas (including the preview panel and log panel)
as a PNG; audio is muted in that mode. `--preview` matches a node label
case-insensitively.

## Layout

```
crates/imaging   RGBA buffers, palette application, PCX/TGA/BMP read, PNG/TGA/BMP/PPM write
crates/shp       TD/RA SHP decoder + renderer
crates/mix       MIX read/extract/create, RSA/Blowfish index decryption, install discovery
crates/aud       AUD header/chunk parser, IMA + Westwood ADPCM, WAV writer
crates/vqa       VQA v1/v2 decoder, WSA decoder, SND2 audio
crates/cli       `cncassets`
crates/gui       `cncviewer`
crates/deps      dependency graph model, scanner, INI resolution, exporters
crates/depcli    `cncdeps`
crates/depgui    `cncdepview`
crates/fnt       FNT v3 font decode + glyph atlas render
crates/convert   `cncconvert` standalone batch converter binary
crates/map       scenario MAP (INI+BIN) load/parse
crates/meg       MEG archive read/extract
crates/batch     shared recursive batch-conversion core
crates/audio-backend  shared AUD playback (rodio primary, temp-WAV child fallback)
crates/tileset   TD/RA terrain tileset decode + render
```

## Prerequisites

None beyond a Rust toolchain. The transpiled sibling crates
(`cnc_palette`, `cnc_crc`, `cnc_pkstraw`, `cnc_blwstraw`, plus their shared
`cnc_support`) are vendored under `crates/vendor/` and referenced by
relative path dependencies, so a fresh clone of this repo alone builds.
