# cnc-asset-tools

Asset tools for Command & Conquer Remastered Collection (Tiberian Dawn and
Red Alert data), in Rust. Two CLIs and two winit GUIs plus shared format
crates. Reuses the byte-faithful transpiled crates from
`../CnCRemasteredRustMigration` where they exist (MIX crypto, CRC, palette),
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
| `cncassets` | CLI: MIX list/extract/create/find, SHP info/render, AUD info/decode, VQA info/decode, WSA decode, image convert, inspect, install discovery |
| `cncviewer` | GUI: MIX browser, SHP/WSA/VQA playback, PCX/TGA/BMP view, AUD waveform, PAL grid |
| `cncdeps` | CLI: build/query/export the asset dependency graph |
| `cncdepview` | GUI: interactive dependency graph plus asset preview/playback (SHP/WSA/VQA/images, AUD waveforms with audio, palettes, MIX metadata) |

![cncdepview archive focus](docs/depview.png)

## Format support

Verified against the shipped Remastered install (25 GB, `Data/CNCDATA`) and
OpenRA sample assets:

| Format | Status | Evidence |
|---|---|---|
| MIX (classic + Remastered encrypted/digest) | read, extract, create (classic writer) | Real encrypted `MAIN.MIX`/`CONQUER.MIX` indexes decrypt with the game RSA key from `const.cpp`; nested archives parse |
| SHP (TD/RA) | decode + render | 265 real TD shapes decode; LCW, XOR-base and XOR-chain frames; OpenRA `afld.shp` renders |
| AUD (chunked, IMA + Westwood ADPCM) | decode + WAV | Real TD `AUD.MIX` entry sample-identical to ffmpeg (1,059,486 samples) |
| VQA v1/v2 (FORM/WVQA, pal8) | decode video + SND2 audio | `SIZZLE.VQA` (451 frames) and a TD movie (251 frames) pixel-identical to ffmpeg on sampled frames; decoded audio bit-identical (379,994 samples) |
| WSA | decode + render | 9 real TD animations decode; frame-to-frame deltas coherent |
| PCX / TGA / BMP | read (PCX/TGA/BMP) and write (PNG/TGA/BMP/PPM) | synthetic fixtures + real PCX in viewer tests |
| PAL | raw 768-byte palette read | loose TD `TEMPERAT.PAL` |
| FNT v3 (TD/RA fonts) | decode + glyph-atlas preview | 23 real 4bpp fonts decode and render (CCLOCAL/LOCAL.MIX) |
| Text / INI / readme | detect + display | 583 real entries decode as text; non-text binaries show head/prefix |
| Dependency graph | scan MIXes, entry typing, INI references, palette edges, JSON/DOT/Mermaid/tree export | Real TD CD1 scan: 16,219 nodes, 1,880 contains and 14,316 reference edges |

Notes and limits (documented, not silent):

- VQA version 3 (15-bit high-colour) is rejected with `Unsupported`.
- VQA palettes can change mid-stream; `Animation::frame_palettes` carries the
  per-frame palette, and both frontends use it.
- MIX writing is classic (unencrypted) only. Reading handles both digest and
  encrypted indexes.
- The Remastered-specific `LORES1/HIRES1` archives from the RA data tree
  contain payloads that do not match TD/RA SHP/AUD/VQA/WSA signatures; they
  are surfaced as untyped entries.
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
cncdepview td.json
```

## GUI keys

`cncviewer`: arrows/PgUp/PgDn select, Enter preview, Space play/pause, `s`
save current frame, Esc close, `q` quit; drag a file onto the window or pass
it as the argument.

`cncdepview`: arrows/WASD pan, `+`/`-` zoom, click a node to select and
preview it (metadata plus image, animation/video playback, audio waveform with
playback, or palette swatches), `p` play/pause, `x` export the current still
to `cncdepview_preview.png`, `Esc` close preview, `f` focus the selected
node's neighbourhood, `n` cycle archives, `t`/`g` layered/spring layout, `k`
cycle edge filter, `/` search (Enter jumps), `r` reset view, `q` quit. Big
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

`cncdepview graph.json --audit` decodes every non-video/INI node and prints
coverage plus failure reasons. Current real TD graph: 1738/1796 decodable
(96.8%); the 58 failures are 2 empty entries and 56 unrecognized binaries
(custom LOCAL speech containers, 0xFA-header data, map/tile/other non-media),
all logged with head bytes and per-decoder reasons.

Headless: `cncdepview graph.json --render out.png [--preview LABEL]
[--preview-frame N] [--overview] [--select LABEL] [--expand] [--debug]
[--logs]` writes the same canvas (including the preview panel and log panel)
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
```
