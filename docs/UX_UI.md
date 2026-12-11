# cnc-asset-tools — UX/UI mockups (ASCII)

Single source of truth for user-facing surfaces. All mockups are ASCII art
inside `text` fences. No screenshots, no Mermaid, no SVG in this file.

Frame width: **120 characters** for every terminal/window frame (border to
border). Prose lines are kept at or under 120 characters. Long paths or
labels in real output may exceed a frame; mockups truncate with `...` where
the code truncates, and otherwise show representative short values.

Accuracy rule: every command, flag, keybinding, header, footer, legend
label, colour value, and status string below traces to code read for this
document (entry files in the inventory table, plus `crates/gui/src/render.rs`,
`crates/gui/src/content.rs`, `crates/depgui/src/preview.rs`,
`crates/depgui/src/logging.rs`, `crates/deps/src/lib.rs`, and `AGENTS.md`).
Anything not in code is marked `PROPOSED` inside the mockup or its section.
Do not treat a `PROPOSED` element as implemented.

Exit-code summary (from code; all binaries converged on 0/1/2):

- `cncassets`: 0 success, 1 runtime error, 2 usage error; errors print
  `cncassets: {msg}` to stderr (usage errors included).
- `cncdeps`: 0 success, 1 runtime error, 2 usage error; errors print
  `error: {e}` to stderr; no arguments prints usage to stderr and exits 2.
- `cncdepview`: 0 success (including `--help`/`-h` usage print and GUI quit
  via `q` / Esc / window close), 1 runtime error, 2 usage error; errors
  print `cncdepview: {msg}` to stderr. With no path (and no headless
  `--render`/`--audit` flag), usage prints to stderr and the process
  exits 2 before any window is created.
- `cncviewer`: 0 success (`--help`/`-h` prints usage and returns), 1
  runtime/event-loop failure, 2 usage error (a second positional argument
  prints `cncviewer: unexpected argument {other}`).
- `cncconvert`: 0 success (all files converted), 1 runtime error or any
  file failed, 2 usage error; errors print `cncconvert: {msg}` to stderr.
  Hidden `--completions <bash|zsh|fish>` and `--man` print completions or
  a man page (parity with `cncassets`/`cncdeps`).

## Inventory

| Surface | Binary | Entry file | Mockup section | Status |
|---|---|---|---|---|
| Asset CLI | `cncassets` | `crates/cli/src/main.rs` | `cncassets` (CLI) | implemented |
| Batch converter CLI | `cncconvert` | `crates/convert/src/main.rs` | `cncconvert` (CLI) | implemented |
| Dependency CLI | `cncdeps` | `crates/depcli/src/main.rs` | `cncdeps` (CLI) | implemented |
| Dependency graph GUI + headless | `cncdepview` | `crates/depgui/src/main.rs` | `cncdepview` (GUI) | implemented |
| Asset viewer GUI | `cncviewer` | `crates/gui/src/main.rs` | `cncviewer` (GUI) | implemented |
| Depview preview panel | `cncdepview` | `crates/depgui/src/preview.rs` | `cncdepview` preview panel | implemented |
| Depview log panel | `cncdepview` | `crates/depgui/src/logging.rs` | `cncdepview` log panel | implemented |
| Viewer preview kinds | `cncviewer` | `crates/gui/src/render.rs` | `cncviewer` preview kinds | implemented |
| <future surface> | <future binary> | <future entry file> | `## Future surfaces` | planned |

Binaries were inventoried by globbing `crates/**/main.rs` (5 hits:
`cli`, `convert`, `depcli`, `depgui`, `gui`) and cross-checked against
`[[bin]]` names in each crate manifest (`cncassets`, `cncconvert`,
`cncdeps`, `cncdepview`, `cncviewer`). Library crates (`cnc-mix`, `cnc-shp`,
`cnc-aud`, `cnc-vqa`, `cnc-imaging`, `cnc-deps`, `cnc-lcw-decode`,
`cnc-tileset`, `cnc-fnt`, `cnc-map`, `cnc-meg`, `cnc-batch`,
`cnc-audio-backend`) have no `main.rs` and no user-facing surface of their
own; they appear only through the binaries.

## How to extend

1. Add the new surface to the inventory table above first (Surface, Binary,
   Entry file, Mockup section, Status). A binary with no table row and no
   mockup section is a doc bug.
2. Copy the nearest 120-character frame (CLI terminal frame for a CLI,
   window frame for a GUI, dialog frame for a dialog). Keep every frame
   exactly 120 characters wide, border to border; pad inner lines, never
   stretch prose to fake width.
3. Quote labels, flags, keybindings, headers, and footers verbatim from
   code. If a string is not in code, mark it `PROPOSED` in the mockup.
4. Show the happy path and the error path (for CLIs: success output and
   exit-1 stderr; for GUIs: empty state and failure status line).
5. Leave labelled expansion room in every new frame: at least one
   `... future panels ...` row or `<future: ...>` slot, so the next surface
   can be added without reflowing the frame.
6. Add planned screens to the `## Future additions` backlog table instead
   of inventing them as implemented mockups.
7. Re-verify before committing: `wc -L docs/UX_UI.md` must report 120, and
   every binary from the `crates/**/main.rs` glob must have a section.

## cncassets (CLI)

Binary: `cncassets` (`crates/cli/src/main.rs`, crate `cnc-asset-tools`).
Hand-rolled parsing, no clap. `help`, `--help`, and `-h` print usage to
stdout and exit 0. No arguments prints usage as an error (exit 2). Unknown
command prints `unknown command '{other}'` plus usage on stderr, exit 2.
Every error is prefixed `cncassets: ` on stderr. Palette fallback (code
doc comment): `--palette <file>` reads a raw 768-byte palette; an embedded
palette wins; with neither, a grayscale ramp (index i -> RGB (i,i,i)) is
used. VQA audio is written at the file's real sample rate and channel
count, as exposed by the VQA decoder.

```text
+----------------------------------------------------------------------------------------------------------------------+
| cncassets --help (usage() verbatim; long notes wrapped)                                                              |
+----------------------------------------------------------------------------------------------------------------------+
| $ cncassets --help                                                                                                   |
| usage:                                                                                                               |
|   cncassets discover [--json]                                                                                        |
|   cncassets inspect [--json] <file>                                                                                  |
|   cncassets mix list [--json] <archive>                                                                              |
|   cncassets mix find [--json] <archive> <name>                                                                       |
|   cncassets mix extract [--force] <archive> <outdir> [--name <n>]...                                                 |
|   cncassets mix create [--encrypted] [--digest] <archive> <file>...                                                  |
|   cncassets mix add <archive> <name> <file>                                                                          |
|   cncassets mix remove <archive> <name>                                                                              |
|   cncassets mix replace <archive> <name> <file>                                                                      |
|   cncassets shp info [--json] <file>                                                                                 |
|   cncassets shp render <file> [--frame N=0|--all] [--palette <pal>] <out.png|outdir>                                 |
|   cncassets shp build <out.shp> --palette <pal> <frame1> [frame2...]                                                 |
|   cncassets aud info [--json] <file>                                                                                 |
|   cncassets aud decode <file> <out.wav>                                                                              |
|   cncassets aud encode [--codec pcm|ima|westwood] <in.wav> <out.aud>                                                 |
|   cncassets vqa info [--json] <file>                                                                                 |
|   cncassets vqa decode <file> <outdir> [--palette <pal>] [--audio <out.wav>] [--mux <out.mp4>]                       |
|   cncassets vqa encode <framesdir> <out.vqa> --palette <pal> [--fps N]                                               |
|   cncassets wsa decode <file> [--palette <pal>] <outdir>                                                             |
|   cncassets wsa encode <framesdir> <out.wsa> --palette <pal>                                                         |
|   cncassets img info [--json] <file>                                                                                 |
|   cncassets img convert <in> <out.{png,tga,bmp,ppm}>                                                                 |
|   cncassets pal info [--json] <file>                                                                                 |
|   cncassets pal convert <in.pal|in.txt> <out.txt|out.pal>                                                            |
|   cncassets pal merge <a.pal> <b.pal> <out.pal>                                                                      |
|   cncassets pal remap <pal> <map.txt> <out.pal>                                                                      |
|   cncassets tileset info [--json] <file>                                                                             |
|   cncassets tileset render <file> [--palette <pal>] <out.png>                                                        |
|   cncassets tileset dump <file> <outdir>                                                                             |
|   cncassets fnt info [--json] <file>                                                                                 |
|   cncassets fnt render <file> <out.png>                                                                              |
|   cncassets map info [--json] <file>                                                                                 |
|   cncassets map dump <file> <outdir>                                                                                 |
|   cncassets batch <indir> <outdir>                                                                                   |
|   cncassets mod build <moddir> <outdir>                                                                              |
|   cncassets meg list <archive>                                                                                       |
|   cncassets meg extract [--force] <archive> <outdir>                                                                 |
|                                                                                                                      |
| notes:                                                                                                               |
|   pal convert text form: 256 lines of 'R G B' decimal (0-255); blank and #-prefixed lines ignored.                   |
|   batch: mirrors relative paths under outdir (must not be inside indir); per-file ok/failure lines,                  |
|   continues on error, exit 1 if any failed; max 10000 files; existing/claimed output = collision failure.            |
|   mod build: packs all loose files (INI included) into single MOD.MIX; validation vs pack errors distinguished.      |
|   meg extract: backslash entry paths become nested dirs; existing outputs refused unless --force;                    |
|   symlink outputs/parents always refused; unsafe (..) entry names rejected before any write; payloads raw.           |
|   palette: shp render / vqa decode / wsa decode use --palette <pal> if given, else embedded, else grayscale ramp.    |
|   shp build: --palette required; frames PNG/TGA/BMP/PCX, identical dimensions; alpha 0 -> index 0, else nearest      |
|   Euclidean RGB palette colour (exact match wins, ties lowest index).                                                |
|   mix create --encrypted: encrypted-index MIX, no SHA-1 digest. --digest implies encrypted plus trailing             |
|   SHA-1 over data section (SHA1(data)); both flags together take digest path. Game acceptance unverified.            |
|   map info/dump: INI via cnc-map load plus sibling BIN when present; BIN status decoded/unsupported/absent.          |
|   map dump writes map.json + sections.txt to outdir; unsupported BIN still dumps INI, notes on stdout, exit 0.       |
|   aud encode --codec: pcm (default, codec 0), ima (IMA ADPCM 99, lossy), westwood (Westwood ADPCM 1, lossless).      |
|   vqa/wsa encode: --palette required; frames in <framesdir> sorted by filename, quantized like shp build;            |
|   vqa --fps default 15 (encoder clamps 1-30), dimensions must be multiple of 4 for vqa.                              |
|   discover with no install found exits 0 (text guidance; --json: "install": null).                                   |
|   mix extract --name reduced to final file-name component; writes stay in <outdir>. Existing outputs refused         |
|   unless --force (per-file error, exit 1, others extracted). pal merge: per index take b where a is [0,0,0], else a. |
|   pal remap: map.txt = 256 ints 0-255; out[i] = pal[map[i]].                                                         |
|   errors: `cncassets: {msg}` on stderr.                                                                              |
|   exit codes: 0 success, 1 runtime error, 2 usage error.                                                             |
|   hidden: --completions <bash|zsh|fish> prints a shell completion script; --man prints a man page.                   |
|   vqa decode --mux <out.mp4>: muxes via external ffmpeg (CNC_FFMPEG env overrides binary, default `ffmpeg`).         |
|   Mux failure exits 1 with frames kept.                                                                              |
|                                                                                                                      |
| examples:                                                                                                            |
|   cncassets discover                                                                                                 |
|   cncassets inspect game.mix                                                                                         |
|   cncassets mix list game.mix                                                                                        |
|   cncassets mix find game.mix audio.aud                                                                              |
|   cncassets mix extract game.mix out --name audio.aud                                                                |
|   cncassets mix create out.mix file.txt                                                                              |
|   cncassets mix add game.mix audio.aud audio.aud                                                                     |
|   cncassets mix remove game.mix audio.aud                                                                            |
|   cncassets mix replace game.mix audio.aud audio.aud                                                                 |
|   cncassets shp info unit.shp                                                                                        |
|   cncassets shp render unit.shp --frame 0 unit.png                                                                   |
|   cncassets shp build unit.shp --palette game.pal frame0.png frame1.png                                              |
|   cncassets aud info horn.aud                                                                                        |
|   cncassets aud decode horn.aud horn.wav                                                                             |
|   cncassets aud encode horn.wav horn.aud                                                                             |
|   cncassets vqa info intro.vqa                                                                                       |
|   cncassets vqa decode intro.vqa frames                                                                              |
|   cncassets vqa encode frames intro.vqa --palette game.pal                                                           |
|   cncassets wsa decode intro.wsa frames                                                                              |
|   cncassets wsa encode frames intro.wsa --palette game.pal                                                           |
|   cncassets img info icon.pcx                                                                                        |
|   cncassets img convert icon.pcx icon.png                                                                            |
|   cncassets pal info game.pal                                                                                        |
|   cncassets tileset info terrain.mix                                                                                 |
|   cncassets fnt render font.fnt font.png                                                                             |
|   cncassets map info scenario.ini                                                                                    |
|   cncassets batch assets out                                                                                         |
|   cncassets mod build mymod out                                                                                      |
|   cncassets meg list MAPS.MEG                                                                                        |
| $ echo $?                                                                                                            |
| 0                                                                                                                    |
| ... future commands ...                                                                                              |
| <future: new subcommand lines go here, one per line, same indent>                                                    |
+----------------------------------------------------------------------------------------------------------------------+
```

```text
+----------------------------------------------------------------------------------------------------------------------+
| cncassets success output (representative, formats from code)                                                         |
+----------------------------------------------------------------------------------------------------------------------+
| $ cncassets discover                                                                                                 |
| install: /home/user/.steam/steam/steamapps/common/CnCRemastered                                                      |
|   /home/user/.steam/steam/steamapps/common/CnCRemastered/data/SETUP.MIX                                              |
| $ cncassets discover --json                                                                                          |
| {"install": "/home/user/.steam/steam/steamapps/common/CnCRemastered", "mixes": [".../SETUP.MIX"]}                    |
| $ cncassets inspect SETUP.MIX                                                                                        |
| SETUP.MIX: MIX archive (42 entries, 123456 bytes, digest=false)                                                      |
| $ cncassets inspect tank.shp                                                                                         |
| tank.shp: SHP shape 48x32, 8 frame(s)                                                                                |
| $ cncassets inspect intro.vqa                                                                                        |
| intro.vqa: VQA 320x200, 15.00 fps, 120 frame(s), palette=true, audio=true                                            |
| $ cncassets inspect theme.aud                                                                                        |
| theme.aud: AUD 22050 Hz, 1 channel(s), 44100 samples                                                                 |
| $ cncassets inspect icon.pcx                                                                                         |
| icon.pcx: PCX image 64x64                                                                                            |
| $ cncassets mix list SETUP.MIX                                                                                       |
| SETUP.MIX: 42 entries                                                                                                |
|   1A2B3C4D  offset      510  size    20480                                                                           |
|   5E6F7788  offset    20990  size     1024                                                                           |
| $ cncassets mix find SETUP.MIX TANK.SHP                                                                              |
| 9F8E7D6C                                                                                                             |
| $ cncassets mix extract SETUP.MIX out --name TANK.SHP                                                                |
| TANK.SHP -> out/TANK.SHP                                                                                             |
| 1A2B3C4D.bin -> out/1A2B3C4D.bin                                                                                     |
| $ cncassets mix create new.mix a.txt b.shp                                                                           |
| new.mix: 2 files written                                                                                             |
| $ cncassets shp info tank.shp                                                                                        |
| tank.shp: SHP 48x32, 8 frame(s)                                                                                      |
| $ cncassets shp render tank.shp --frame 0 --palette units.pal tank.png                                               |
| frame 0 -> tank.png                                                                                                  |
| $ cncassets shp render tank.shp --all frames/                                                                        |
| frame 0 -> frames/0000.png                                                                                           |
| frame 1 -> frames/0001.png                                                                                           |
| $ cncassets aud info theme.aud                                                                                       |
| theme.aud: AUD 22050 Hz, 1 channel(s), 44100 samples                                                                 |
| $ cncassets aud decode theme.aud theme.wav                                                                           |
| theme.aud -> theme.wav                                                                                               |
| $ cncassets vqa info intro.vqa                                                                                       |
| intro.vqa: VQA 320x200, 15.00 fps, 120 frame(s), palette=true, audio=true                                            |
| $ cncassets vqa decode intro.vqa frames --audio intro.wav                                                            |
| intro.vqa: 120 frames written to frames                                                                              |
| audio -> intro.wav                                                                                                   |
| $ cncassets wsa decode logo.wsa frames                                                                               |
| logo.wsa: 24 frames written to frames                                                                                |
| $ cncassets img info icon.pcx                                                                                        |
| icon.pcx: 64x64 RGBA                                                                                                 |
| $ cncassets img convert icon.pcx icon.png                                                                            |
| icon.pcx -> icon.png                                                                                                 |
| $ cncassets shp build unit.shp --palette game.pal frame0.png frame1.png                                              |
| unit.shp: 2 frames written                                                                                           |
| $ cncassets aud encode horn.wav horn.aud                                                                             |
| horn.wav -> horn.aud                                                                                                 |
| $ cncassets vqa encode frames intro.vqa --palette game.pal                                                           |
| intro.vqa: 120 frames written                                                                                        |
| $ cncassets wsa encode frames intro.wsa --palette game.pal                                                           |
| intro.wsa: 24 frames written                                                                                         |
| $ cncassets pal merge a.pal b.pal out.pal                                                                            |
| out.pal: 256 colours written                                                                                         |
| $ cncassets tileset render terrain.tem --palette game.pal terrain.png                                                |
| terrain.tem -> terrain.png                                                                                           |
| $ cncassets fnt render font.fnt font.png                                                                             |
| font.fnt -> font.png                                                                                                 |
| $ cncassets map info scenario.ini                                                                                    |
| scenario.ini: MAP 96x96 temperate, 42 placements (BIN decoded)                                                       |
| $ cncassets batch assets out                                                                                         |
| assets/a.aud: ok                                                                                                     |
| $ cncassets mod build mymod out                                                                                      |
| out/MOD.MIX: 3 files written                                                                                         |
| $ cncassets meg list MAPS.MEG                                                                                        |
| MAPS.MEG: 12 entries                                                                                                 |
| ... future success lines ...                                                                                         |
| <future: one representative line per new command>                                                                    |
+----------------------------------------------------------------------------------------------------------------------+
```

Notes on exact formats above: `inspect` prints `{path}: {name}` where the
name is format-specific (`MIX archive ({n} entries, {bytes} bytes,
digest={bool})`, `SHP shape {w}x{h}, {n} frame(s)`, `VQA {w}x{h},
{fps:.2} fps, {n} frame(s), palette={bool}, audio={bool}`, `WSA ...`,
`AUD {hz} Hz, {ch} channel(s), {n} samples`, `{PCX|TGA|BMP} image {w}x{h}`,
`PAL raw palette ({bytes} bytes = {n} colours)`, `FNT font (...)`, tileset
text, or `unknown format ({bytes} bytes)`). `mix list` rows are
`  {id:08X}  offset {offset:8}  size {size:8}`. `mix extract` writes
`<id:08X>.bin` unless `--name` resolves the crc id, then `<NAME>.<ext>`
(`.bin` when the name has no extension). `shp render` writes one PNG for a
single frame to a path with an extension, otherwise `{:04}.png` files in a
directory. `discover` with no install prints `no C&C Remastered install
found` then `set CNC_STEAM_DATA or install via Steam` (stdout, exit 0);
with an install but no mixes it prints `  (no .MIX files found)`.
`vqa decode`/`wsa decode` print `frame {n}/{total}` to stderr every 50
frames when the clip has at least 50 frames (silent below that); stdout
final line unchanged.

```text
+----------------------------------------------------------------------------------------------------------------------+
| cncassets error output (stderr, exit 1)                                                                              |
+----------------------------------------------------------------------------------------------------------------------+
| $ cncassets frobnicate                                                                                               |
| cncassets: unknown command 'frobnicate'                                                                              |
|                                                                                                                      |
| usage:                                                                                                               |
|   cncassets discover [--json]                                                                                        |
|   ... (full usage block as in help frame) ...                                                                        |
| $ echo $?                                                                                                            |
| 1                                                                                                                    |
| $ cncassets inspect missing.shp                                                                                      |
| cncassets: cannot read missing.shp: No such file or directory (os error 2)                                           |
| $ cncassets mix find SETUP.MIX NOPE.SHP                                                                              |
| cncassets: 'NOPE.SHP' not in SETUP.MIX                                                                               |
| $ cncassets shp render tank.shp --frame 99 out.png                                                                   |
| cncassets: frame 99 out of range (8)                                                                                 |
| $ cncassets mix                                                                                                      |
| cncassets: mix needs a subcommand (list/find/extract/create/add/remove/replace)                                      |
| $ cncassets shp                                                                                                      |
| cncassets: shp needs a subcommand (info/render/build)                                                                |
| $ cncassets aud                                                                                                      |
| cncassets: aud needs a subcommand (info/decode/encode)                                                               |
| $ cncassets vqa                                                                                                      |
| cncassets: vqa needs a subcommand (info/decode/encode)                                                               |
| $ cncassets wsa                                                                                                      |
| cncassets: wsa needs a subcommand (decode/encode)                                                                    |
| $ cncassets img                                                                                                      |
| cncassets: img needs a subcommand (info/convert)                                                                     |
| $ cncassets vqa decode intro.vqa frames                                                                              |
| note: no palette embedded and none given; using grayscale ramp (stderr, exit 0)                                      |
| $ cncassets wsa decode logo.wsa frames                                                                               |
| note: WSA has no embedded palette; using grayscale ramp (stderr, exit 0)                                             |
| ... future error lines ...                                                                                           |
| <future: new subcommand error strings go here>                                                                       |
+----------------------------------------------------------------------------------------------------------------------+
```

## cncdeps (CLI)

Binary: `cncdeps` (`crates/depcli/src/main.rs`, crate `cnc-dep-tools`).
Commands: `scan`, `stats`, `query`, `tree`, `dot`, `mermaid`, `diff`.
`scan` accepts `--loose`; `stats`/`query`/`diff` accept `--json`. `-h`,
`--help`, and `help` print usage and exit 0. No arguments prints usage and
exits 2 (usage on stderr). Unknown command: `unknown command '{other}' (try --help)`, exit 2.
All errors are prefixed `error: ` on stderr. Edge kinds accepted by
`--edge`: `contains|references|palette|audio|video|remap` (AGENTS.md
contract; `parse_edge_kind` in code). `dot`/`mermaid` print to stdout, or
to `--out <file>` with no stdout text. `diff` exits 0 when identical, 1
when differences are found (report on stdout) or on load/runtime error
(`error: ...` on stderr), 2 on usage error. Hidden `--completions
<bash|zsh|fish>` and `--man` print completions or a man page.

```text
+----------------------------------------------------------------------------------------------------------------------+
| cncdeps --help (print_usage verbatim)                                                                                |
+----------------------------------------------------------------------------------------------------------------------+
| $ cncdeps --help                                                                                                     |
| usage:                                                                                                               |
|   cncdeps scan <root> [--loose] [--no-ini] [--max-entries N=100000] [--out graph.json]                               |
|   cncdeps stats [--json] <graph.json>                                                                                |
|   cncdeps query [--json] <graph.json> <node-label-or-id> [--refs] [--deps] [--path <target>]                         |
|   cncdeps tree <graph.json> <root> [--depth N=5]                                                                     |
|   cncdeps dot <graph.json> [--edge contains|references|palette|audio|video|remap] [--out file]                       |
|   cncdeps mermaid <graph.json> [--edge KIND] [--out file]                                                            |
|   cncdeps diff [--json] <a.json> <b.json>                                                                            |
|                                                                                                                      |
| notes:                                                                                                               |
|   errors: `error: {msg}` on stderr.                                                                                  |
|   exit codes: 0 success, 1 runtime error, 2 usage error.                                                             |
|   diff: 0 identical, 1 differences found (report on stdout) or load/runtime error, 2 usage error.                    |
|   hidden: --completions <bash|zsh|fish> prints a shell completion script; --man prints a man page.                   |
|                                                                                                                      |
| examples:                                                                                                            |
|   cncdeps scan /path/to/install --out graph.json                                                                     |
|   cncdeps stats graph.json                                                                                           |
|   cncdeps query graph.json conquer.mix --deps                                                                        |
|   cncdeps tree graph.json conquer.mix --depth 5                                                                      |
|   cncdeps dot graph.json --out graph.dot                                                                             |
|   cncdeps mermaid graph.json --out graph.mmd                                                                         |
|   cncdeps diff before.json after.json                                                                                |
| $ echo $?                                                                                                            |
| 0                                                                                                                    |
| ... future commands ...                                                                                              |
| <future: new subcommand lines go here, one per line, same indent>                                                    |
+----------------------------------------------------------------------------------------------------------------------+
```

```text
+----------------------------------------------------------------------------------------------------------------------+
| cncdeps success output (representative, formats from code)                                                           |
+----------------------------------------------------------------------------------------------------------------------+
| $ cncdeps scan ~/CnCRemastered --out graph.json                                                                      |
| scanned /home/user/CnCRemastered in 1.23s                                                                            |
| nodes: 1234 (7 kinds)                                                                                                |
|   Archive: 12                                                                                                        |
|   Shape: 400                                                                                                         |
|   Audio: 100                                                                                                         |
| edges: 2345                                                                                                          |
|   Contains: 1200                                                                                                     |
|   References: 800                                                                                                    |
| wrote graph.json                                                                                                     |
| $ cncdeps stats graph.json                                                                                           |
| nodes: 1234                                                                                                          |
|   Archive: 12                                                                                                        |
|   Shape: 400                                                                                                         |
| edges: 2345                                                                                                          |
|   Contains: 1200                                                                                                     |
| $ cncdeps query graph.json TANK.SHP --refs --deps                                                                    |
| node 42: TANK.SHP [kind: Shape]                                                                                      |
|   detail: /path/GENERAL.MIX:9F8E7D6C offset=510 size=20480                                                           |
|   <- [refs] RULES.INI (movie=...)                                                                                    |
|   -> [palette] TEMPERAT.PAL (palette)                                                                                |
| $ cncdeps query graph.json TANK.SHP --path TEMPERAT.PAL                                                              |
| node 42: TANK.SHP [kind: Shape]                                                                                      |
|   detail: ...                                                                                                        |
| path (2 hops):                                                                                                       |
|   42: TANK.SHP                                                                                                       |
|   43: TEMPERAT.PAL                                                                                                   |
| $ cncdeps tree graph.json GENERAL.MIX --depth 2                                                                      |
| GENERAL.MIX                                                                                                          |
|   +-- TANK.SHP                                                                                                       |
|   |   +-- TEMPERAT.PAL                                                                                               |
|   +-- THEME.AUD                                                                                                      |
| $ cncdeps dot graph.json --edge contains --out graph.dot                                                             |
| (no stdout; graph.dot written)                                                                                       |
| $ cncdeps mermaid graph.json --edge references                                                                       |
| flowchart TD                                                                                                         |
|   n42["TANK.SHP"] --> n43["TEMPERAT.PAL"]                                                                            |
| $ cncassets shp build unit.shp --palette game.pal frame0.png frame1.png                                              |
| unit.shp: 2 frames written                                                                                           |
| $ cncassets aud encode horn.wav horn.aud                                                                             |
| horn.wav -> horn.aud                                                                                                 |
| $ cncassets vqa encode frames intro.vqa --palette game.pal                                                           |
| intro.vqa: 120 frames written                                                                                        |
| $ cncassets wsa encode frames intro.wsa --palette game.pal                                                           |
| intro.wsa: 24 frames written                                                                                         |
| $ cncassets pal merge a.pal b.pal out.pal                                                                            |
| out.pal: 256 colours written                                                                                         |
| $ cncassets tileset render terrain.tem --palette game.pal terrain.png                                                |
| terrain.tem -> terrain.png                                                                                           |
| $ cncassets fnt render font.fnt font.png                                                                             |
| font.fnt -> font.png                                                                                                 |
| $ cncassets map info scenario.ini                                                                                    |
| scenario.ini: MAP 96x96 temperate, 42 placements (BIN decoded)                                                       |
| $ cncassets batch assets out                                                                                         |
| assets/a.aud: ok                                                                                                     |
| $ cncassets mod build mymod out                                                                                      |
| out/MOD.MIX: 3 files written                                                                                         |
| $ cncassets meg list MAPS.MEG                                                                                        |
| MAPS.MEG: 12 entries                                                                                                 |
| $ cncdeps stats --json graph.json                                                                                    |
| {"nodes": 1234, "edges": 2345, ...}                                                                                  |
| $ cncdeps diff before.json after.json                                                                                |
| nodes added: 1, nodes removed: 0, edges added: 2, edges removed: 0                                                   |
| $ echo $?                                                                                                            |
| 1                                                                                                                    |
| ... future success lines ...                                                                                         |
| <future: one representative line per new command>                                                                    |
+----------------------------------------------------------------------------------------------------------------------+
```

Notes: `scan` prints `scanned {root} in {elapsed:.2?}`, then
`nodes: {n} ({k} kinds)` with one `  {Kind:?}: {n}` line per kind, then
`edges: {n}` with one `  {EdgeKind:?}: {n}` line per edge kind, then
`wrote {path}` when `--out` is given. While walking, `scan` prints
`scanning... {n} archives` to stderr every 100 archives (stdout unchanged).
`stats` prints the same counts
without the `scanned`/`wrote` lines. `query` prints
`node {id}: {label} [kind: {Kind:?}]` and `  detail: {detail}`; `--refs`
adds `  <- [refs] {label} ({edge label})` lines, `--deps` adds
`  -> [{edge kind}] {label} ({edge label})` lines, `--path <target>` adds
`path ({n} hops):` plus `  {id}: {label}` lines, or `no path found`.
`tree` default depth is 5 (`--depth N` overrides). Node kinds: Archive,
Entry, IniSection, IniKey, Image, Shape, Audio, Video, Palette, Other.
Edge kinds: Contains, References, Palette, Audio, Video, Remap.

```text
+----------------------------------------------------------------------------------------------------------------------+
| cncdeps error output (stderr, exit 1; no-args exit 2)                                                                |
+----------------------------------------------------------------------------------------------------------------------+
| $ cncdeps                                                                                                            |
| usage:                                                                                                               |
|   cncdeps scan <root> [--no-ini] [--max-entries N] [--out graph.json]                                                |
|   ... (full usage block as in help frame) ...                                                                        |
| $ echo $?                                                                                                            |
| 2                                                                                                                    |
| $ cncdeps frobnicate                                                                                                 |
| error: unknown command `frobnicate` (try --help)                                                                     |
| $ echo $?                                                                                                            |
| 1                                                                                                                    |
| $ cncdeps scan                                                                                                       |
| error: scan needs <root>                                                                                             |
| $ cncdeps stats                                                                                                      |
| error: stats needs <graph.json>                                                                                      |
| $ cncdeps query graph.json NOPE                                                                                      |
| error: no node matching `NOPE`                                                                                       |
| $ cncdeps tree graph.json NOPE                                                                                       |
| error: no node matching `NOPE`                                                                                       |
| $ cncdeps dot graph.json --edge bogus                                                                                |
| error: unknown edge kind 'bogus' (contains|references|palette|audio|video|remap)                                     |
| $ cncdeps scan /nonexistent --max-entries abc                                                                        |
| error: --max-entries needs a number                                                                                  |
| ... future error lines ...                                                                                           |
| <future: new subcommand error strings go here>                                                                       |
+----------------------------------------------------------------------------------------------------------------------+
```

Note: the `--edge bogus` line above is verbatim from `parse_edge_kind`
(`crates/depcli/src/main.rs`); it is a usage error, exit 2.

## cncconvert (CLI)

Binary: `cncconvert` (`crates/convert/src/main.rs`, crate `cnc-convert`).
Standalone recursive batch converter over the shared `cnc-batch` core
(same core as `cncassets batch`): walk `<indir>` recursively (at most
10000 files), mirror relative paths under `<outdir>` (which must not be
inside `<indir>`), convert AUD to WAV, SHP/VQA/WSA to frame PNGs in a
stem directory, PCX/TGA/BMP to PNG, MIX to extracted entries in a stem
directory. Other kinds fail per file; processing continues after
failures. `--force` only affects MIX extraction (existing regular MIX
outputs may be overwritten; symlink outputs refused even with
`--force`). Exit codes: 0 all succeeded, 1 any file failed or runtime
error, 2 usage error. Errors print `cncconvert: {msg}` to stderr.
Hidden `--completions <bash|zsh|fish>` and `--man` print completions or
a man page (parity with `cncassets`/`cncdeps`). Divergence from
`cncassets batch`: per-file failures print `cncconvert: {rel}: {error}`,
top-level errors carry no `batch:` label, and `--force` is accepted
here but not by `cncassets batch`. Palette fallback matches
`cncassets`: embedded palette wins, else grayscale ramp; no audio
extraction, no mux.

```text
+----------------------------------------------------------------------------------------------------------------------+
| cncconvert --help (usage() verbatim)                                                                                 |
+----------------------------------------------------------------------------------------------------------------------+
| $ cncconvert --help                                                                                                  |
| usage: cncconvert [--force] <indir> <outdir>                                                                         |
|                                                                                                                      |
| recursively converts every file under <indir> into <outdir>, mirroring                                               |
| relative paths: AUD->WAV, SHP/VQA/WSA->frame PNGs in a stem directory,                                               |
| PCX/TGA/BMP->PNG, MIX->extracted entries in a stem directory. Other                                                  |
| kinds fail per file. Output must not be inside input; an output path                                                 |
| that already exists or is claimed by an earlier file is a collision                                                  |
| failure for that file. Processing continues after failures; exit 1 if                                                |
| any file failed, 0 if all succeeded. At most 10000 files.                                                            |
| --force only affects MIX extraction: existing regular MIX outputs may                                                |
| be overwritten. Symlink outputs are refused even with --force.                                                       |
| hidden: --completions <bash|zsh|fish> prints a shell completion script; --man prints a man page.                     |
|                                                                                                                      |
| exit codes: 0 success, 1 runtime error / any file failed, 2 usage error.                                             |
| errors: `cncconvert: {msg}` on stderr.                                                                               |
|                                                                                                                      |
| example: cncconvert assets out                                                                                       |
| $ cncconvert assets out                                                                                              |
| assets/theme.aud: ok                                                                                                 |
| assets/unit.shp: ok                                                                                                  |
| $ echo $?                                                                                                            |
| 0                                                                                                                    |
| ... future commands ...                                                                                              |
| <future: new flag lines go here, one per line, same indent>                                                          |
+----------------------------------------------------------------------------------------------------------------------+
```

```text
+----------------------------------------------------------------------------------------------------------------------+
| cncconvert error output (stderr, exit 1)                                                                             |
+----------------------------------------------------------------------------------------------------------------------+
| $ cncconvert assets out                                                                                              |
| cncconvert: assets/readme.txt: unsupported kind                                                                      |
| cncconvert: 1 file(s) failed                                                                                         |
| $ echo $?                                                                                                            |
| 1                                                                                                                    |
| $ cncconvert missing out                                                                                             |
| cncconvert: cannot read missing: No such file or directory (os error 2)                                              |
| ... future error lines ...                                                                                           |
| <future: new error strings go here>                                                                                  |
+----------------------------------------------------------------------------------------------------------------------+
```

## cncdepview (GUI)

Binary: `cncdepview` (`crates/depgui/src/main.rs`, crate `cnc-dep-viewer`).
winit + softbuffer. Window title: `cncdepview — {path}`. Initial inner
size 1200x800 logical pixels. With no path given, no window is created:
usage prints to stderr and the process exits 2 (see below). Argument is a graph
JSON (`.json`) or an asset root directory (scanned synchronously; prints
`scanning {path} ...` to stderr first; before the blocking scan the
in-window status is set to `scanning {path} ...` and a redraw requested
(best effort only; the window may not paint before the scan starts — the stderr
`scanning {path} ...` line is the reliable progress signal)). A dropped file at runtime reloads
the graph; a failed drop sets the in-window status to `drop failed: {e}`
(also printed to stderr). An empty graph (0 nodes) shows the in-window
status `empty graph — drop a graph.json`.
`--help`/`-h` prints usage to stdout and exits 0. With no path (and no
headless `--render`/`--audit` flag), usage prints to stderr and the process
exits 2 before any window is created. A second positional argument prints
`cncdepview: unexpected argument {arg}` to stderr and exits 2.

On-screen text (all from `draw_view` in code):

- Header line 1: `{nodes} nodes / {edges} edges   filter: {filter}   kind: {kind}   layout: {layered|spring}   {status}`
  where `{filter}` is `all` or an edge name (`contains`, `references`,
  `palette`, `audio`, `video`, `remap`), and `{kind}` is `all` or a node
  kind name (`Archive`, `Entry`, ...).
- Selected lines (only when a node is selected): `{Kind:?}  {label}` then
  the node detail wrapped over up to 2 lines (160 columns max).
- Search line (only while searching): `search: {query}`.
- Footer lines (always, wrapped to the width left of any preview panel; a
  shortened binding set is used when that width is under 80 columns):
  `q quit  arrows/WASD pan  +/- zoom  drag pan  wheel zoom  click select`
  `t layered  g spring  f focus  n next-arch  p play`
  and
  `x export  k/K edge-filter  j kind-filter  / search (Enter next, Bksp del,`
  `Esc cancel)  r reset  l log  h legend  v preview  Esc clear/quit`
Mockup footers below are abbreviated to fit one frame line; the full
footer text above (including `j` kind-filter, `K` reverse edge-filter,
`l` log, `v` preview, and wheel zoom) is authoritative.

Keybindings (from `handle_key` in code; letter bindings are
case-insensitive except `K`): `q` quit (exit 0); arrows and
`WASD` pan; `+`/`=` and `-` zoom (also mouse wheel, clamped 0.1 to 4.0);
left-drag pan, click select; `f` toggle focus one-hop neighbourhood;
`t` layered layout, `g` spring layout; `k` cycle edge filter forward
(all -> contains -> references -> palette -> audio -> video -> remap ->
all), Shift+`K` cycle edge filter in reverse; `j` cycle node-kind filter
(all -> Archive -> Entry -> IniSection -> IniKey -> Image -> Shape ->
Audio -> Video -> Palette -> Other -> all; non-matching nodes are dimmed
and their edges hidden); `/` search (type, Enter = next match and repeat while searching, Esc = cancel and clear);
`r` reset view (clears focus, selection, preview); `n` next archive;
`p` play/pause preview media; `x` export preview still to
`cncdepview_preview_{epoch_millis}_{counter}.png` (unique name per export); `l` toggle log panel; `h` toggle legend; `v`
toggle preview panel (default expanded; when collapsed the canvas uses
the full width and clicks in the former panel area hit-test nodes
normally); Esc
clears search, then preview, then log panel, and quits only when nothing
is left to clear (single handling site in `handle_key`).

Default state: layered layout, filter `all`, no selection — unless the
graph has more than 200 nodes, in which case focus starts on the first
Archive node. Categories with at least 10 children under an archive
collapse into one synthetic group node labelled `{Kind} x{N}` (expand cap
300 members; click the group to expand/collapse). Node labels are drawn
only for archives at zoom > 0.35, for the selected/hovered node, or for
all visible nodes at zoom > 0.5 when at most 600 nodes are visible;
labels ellipsis-truncate to the node box width (max 32 chars). Hovering a node also draws a tooltip near it
with the full `{Kind}  {label}` plus up to 2 wrapped detail lines, at any
zoom. Selected node gets a white outline.

Legend: code draws an on-screen legend panel in the top-right corner
(left of the preview panel when one is open), toggled with `h`; it is hidden
on windows narrower than 640px and on empty graphs. It lists
every node kind with a `node_color` swatch and text label, and every edge
kind with an `edge_color` line sample (drawn with the same dash pattern
as graph edges) and text label. Node colours:
Archive `#897BFF`, Entry `#7E889C`, IniSection `#9C8CFF`, IniKey `#B07CFF`,
Image `#2ECC71`, Shape `#5DADE2`, Audio `#FFB86C`, Video `#E06CCC`,
Palette `#FFE06C`, Other `#888888`. Node label text is black or white,
whichever gives higher WCAG contrast against the node colour (all kinds
>= 4.5:1). Edge colours: Contains `#9A9AB8`, References `#8A8AA0`,
Palette `#FFE06C`, Audio `#FFB86C`, Video `#E06CCC`, Remap `#66DD88`
(all >= 3:1 against the `#101018` background; Contains >= 4.5:1). Edge
dash patterns differ per kind (Contains solid, References dashed,
Palette short dashes, Audio dash-dot, Video short dashes, Remap long
dash patterns) so kinds stay separable without colour. The legend rows in the mockups below
show the legend as drawn on screen, summarising the same colours.

```text
+----------------------------------------------------------------------------------------------------------------------+
| cncdepview window - default graph view (layered, t)                                                                  |
+----------------------------------------------------------------------------------------------------------------------+
| cncdepview - graph.json                                                                                              |
| 1234 nodes / 2345 edges   filter: all   layout: layered   grouped overview: archives + categories (18 nodes)         |
| Archive  GENERAL.MIX                                                                                                 |
| /home/user/CnCRemastered/data/GENERAL.MIX                                                                            |
|                                                                                                                      |
|   [Archive: GENERAL.MIX]========contains========[Shape x400]----palette----[Palette x3]                              |
|         |                              |                                                                             |
|         | contains                     | contains                                                                    |
|         |                              v                                                                             |
|   [Audio x100]                    [Shape: TANK.SHP]                                                                  |
|         |                              |                                                                             |
|         +---- references ----> [IniKey: movie=INTRO.VQA]                                                             |
|                                        |                                                                             |
|                                        +---- video ----> [Video: INTRO.VQA]                                          |
|                                                                                                                      |
| LEGEND (drawn on screen, top-right; h toggles): Archive #897BFF  Shape #5DADE2  Audio #FFB86C  Video #E06CCC         |
| Palette #FFE06C  IniKey #B07CFF  Other #888888                                                                       |
| EDGES (drawn on screen): contains #9A9AB8  references #8A8AA0  palette #FFE06C                                       |
| audio #FFB86C  video #E06CCC  remap #66DD88                                                                          |
| ... future panels ...                                                                                                |
| <future: minimap / overview slot>                                                                                    |
| q quit  arrows pan  +/- zoom  t/g layout  f focus  n next archive  p play  x export  k filter  / search  (footer abbr|
+----------------------------------------------------------------------------------------------------------------------+
```

```text
+----------------------------------------------------------------------------------------------------------------------+
| cncdepview window - focus-neighbourhood view (f, selected node)                                                      |
+----------------------------------------------------------------------------------------------------------------------+
| cncdepview - graph.json                                                                                              |
| 1234 nodes / 2345 edges   filter: all   layout: layered   focus: TANK.SHP (3 groups) - f unfocus, n next archive     |
| Shape  TANK.SHP                                                                                                      |
| /home/user/CnCRemastered/data/GENERAL.MIX:9F8E7D6C offset=510 size=20480                                             |
|                                                                                                                      |
|                     [Palette: TEMPERAT.PAL]                                                                          |
|                            ^ palette                                                                                 |
|                            |                                                                                         |
|   [Archive: GENERAL.MIX] -contains-> [[Shape: TANK.SHP]]   <- white outline = selected                               |
|                            |                                                                                         |
|                            +---- references ----> [IniKey: image=TANK.SHP]                                           |
|                                                                                                                      |
| LEGEND (drawn on screen, top-right; h toggles): Archive #897BFF  Shape #5DADE2  Palette #FFE06C  IniKey #B07CFF      |
| ... future panels ...                                                                                                |
| <future: neighbour list slot>                                                                                        |
| q quit  arrows pan  +/- zoom  t/g layout  f focus  n next archive  p play  x export  k filter  / search  (footer abbr|
+----------------------------------------------------------------------------------------------------------------------+
```

```text
+----------------------------------------------------------------------------------------------------------------------+
| cncdepview window - spring layout (g) and edge filter (k)                                                            |
+----------------------------------------------------------------------------------------------------------------------+
| cncdepview - graph.json                                                                                              |
| 1234 nodes / 2345 edges   filter: contains   layout: spring   edge filter: contains                                  |
|                                                                                                                      |
|         [Archive: GENERAL.MIX]~~~~contains~~~~[Shape: TANK.SHP]                                                      |
|               ~~~~contains~~~~        |                                                                              |
|                     |                 | contains                                                                     |
|               [Audio: THEME.AUD]   [Palette: TEMPERAT.PAL]                                                           |
|                                                                                                                      |
|   (spring = seeded relaxation, max 1200 nodes; only `contains` edges drawn while filter=contains)                    |
|   (press k repeatedly: all -> contains -> references -> palette -> audio -> video -> remap -> all)                   |
|   (press t for layered/BFS layout, g for spring layout)                                                              |
|                                                                                                                      |
| LEGEND (drawn on screen, top-right; h toggles): Archive #897BFF  Shape #5DADE2  Audio #FFB86C  Video #E06CCC         |
| Palette #FFE06C  IniKey #B07CFF  Other #888888                                                                       |
| ... future panels ...                                                                                                |
| <future: layout controls slot>                                                                                       |
| q quit  arrows pan  +/- zoom  t/g layout  f focus  n next archive  p play  x export  k filter  / search  (footer abbr|
+----------------------------------------------------------------------------------------------------------------------+
```

```text
+----------------------------------------------------------------------------------------------------------------------+
| cncdepview window - search mode (/)                                                                                  |
+----------------------------------------------------------------------------------------------------------------------+
| cncdepview - graph.json                                                                                              |
| 1234 nodes / 2345 edges   filter: all   layout: layered   focus: TANK.SHP (3 groups) - f unfocus, n next archive     |
| Shape  TANK.SHP                                                                                                      |
| /home/user/CnCRemastered/data/GENERAL.MIX:9F8E7D6C offset=510 size=20480                                             |
|                                                                                                                      |
|   [Archive: GENERAL.MIX] -contains-> [[Shape: TANK.SHP]]                                                             |
|                            |                                                                                         |
|                            +---- palette ----> [Palette: TEMPERAT.PAL]                                               |
|                                                                                                                      |
| search: tank                                                                                                         |
|   (type to edit query; Enter = jump to next match; Esc = cancel search and clear query)                              |
|   (selection + focus follow the match; exact match semantics: see note below)                                        |
| ... future panels ...                                                                                                |
| <future: search results list slot>                                                                                   |
| q quit  arrows pan  +/- zoom  t/g layout  f focus  n next archive  p play  x export  k filter  / search  (footer abbr|
+----------------------------------------------------------------------------------------------------------------------+
```

Search behaviour note: `search_next` matches case-insensitively on the
node label substring, wraps from the node after the current selection,
and does not force focus mode. Enter repeats the next match while search
is active (Esc exits search). The header status shows
`{k}/{total} matches` on a hit or `no match for '{q}'` when nothing matches.

```text
+----------------------------------------------------------------------------------------------------------------------+
| cncdepview window - preview panel (right, selected node) + log panel (l)                                             |
+----------------------------------------------------------------------------------------------------------------------+
| cncdepview - graph.json                                                                                              |
| 1234 nodes / 2345 edges   filter: all   layout: layered   focus: INTRO.VQA (1 groups) - f unfocus, n next archive    |
| Video  INTRO.VQA                                                                                                     |
| /home/user/CnCRemastered/data/GENERAL.MIX:... offset=... size=...                                                    |
|                                                                                                                      |
|   [Archive: GENERAL.MIX] -contains-> [[Video: INTRO.VQA]]   | Video INTRO.VQA                                        |
|                                                              | kind: Video                                           |
|                                                              | label: INTRO.VQA                                      |
|                                                              | source: /home/user/.../GENERAL.MIX:...                |
|                                                              | size: 320x200                                         |
|                                                              | frames: 120                                           |
|                                                              | fps: 15.00                                            |
|                                                              | audio: 22050 Hz, 1 ch, 5.44s                          |
|                                                              | +------------------------+                            |
|                                                              | |  (animation frame)     |                            |
|                                                              | |  frame 1/120  15.0 fps  |                           |
|                                                              | |  playing (p pause)     |                            |
|                                                              | +------------------------+                            |
| LOG  l: close  --debug for verbose  file: cncdepview.log                                                             |
| [INFO] loaded graph: 1234 nodes, 2345 edges from graph.json                                                          |
| [INFO] select: Video INTRO.VQA                                                                                       |
| q quit  arrows pan  +/- zoom  t/g layout  f focus  n next archive  p play  x export  k filter  / search  (footer abbr|
+----------------------------------------------------------------------------------------------------------------------+
```

Preview panel facts (from `draw_preview` / `preview.rs` in code): panel
width is half the viewport clamped to 320..560 px, drawn on the right
unless collapsed with `v` (default expanded).
Title is `{Kind:?} {label}`; meta lines include `kind: {Kind:?}`,
`label: {label}`, `source: {detail}`, then media-specific lines such as
`size: {w}x{h}`, `frames: {n}`, `fps: {fps:.2}`, `audio: {hz} Hz, {ch} ch,
{secs:.2}s`, `palette: found in graph` or `palette: grayscale (no palette
found)`, `archive entries: {n}`, `font: {n} glyphs`, `decoded as: ...`.
Media area variants: still image (fit blit), animation with
`frame {cur}/{total}  {fps:.1} fps  playing (p pause)` /
`paused (p play)` plus an audio progress bar `audio {pos} / {dur}` when
audio exists, audio waveform with `{pos} / {dur}  playing (p pause)
{hz} Hz {ch} ch`, palette 16-column swatch grid, archive text
`MIX archive: {entries} entries` + `click an entry node to preview it`,
text lines or `no visual media (metadata above)`, and errors in red.
Group nodes show `category group: {count} entries`, `kind: {Kind:?}`,
`sample: {first members}`, `click the group node again to collapse`.
Export (`x`) writes `cncdepview_preview_{epoch_millis}_{counter}.png` in the cwd
(unique name per export); status becomes `wrote cncdepview_preview_{epoch_millis}_{counter}.png`
or `export failed: {e}` (also `nothing selected` / `selected node has no still image to export`).
Log panel: header `LOG  l: close  --debug for verbose  file:
cncdepview.log`, lines prefixed `[DEBUG]`/`[INFO]`/`[WARN]`/`[ERROR]`,
mirrored to stderr and to `cncdepview.log` (or `--log <file>`).

```text
+----------------------------------------------------------------------------------------------------------------------+
| cncdepview terminal - scan, headless --render / --audit / errors                                                     |
+----------------------------------------------------------------------------------------------------------------------+
| $ cncdepview ~/CnCRemastered                                                                                         |
| scanning /home/user/CnCRemastered ...        (stderr, before window opens)                                           |
| $ cncdepview graph.json --render out.png                                                                             |
| wrote out.png                                                                                                        |
| $ cncdepview graph.json --render out.png --select TANK.SHP --preview INTRO.VQA --preview-frame 3                     |
| wrote out.png                                                                                                        |
| $ cncdepview graph.json --audit                                                                                      |
| audit: 900 unique assets, decoded 850, failed 50 (duplicates=10, IniKey/IniSection=200, archives=12)                 |
|   decoded SHP: 300                                                                                                   |
|   failure reasons:                                                                                                   |
|      50  no decoder matched the bytes                                                                                |
|   fail Shape BROKEN.SHP head: 00 00 ...: no decoder matched the bytes                                                |
| audit log: cncdepview.log        (stderr)                                                                            |
| $ cncdepview                                                                                                         |
| cncdepview: usage: cncdepview PATH [flags]  (stderr, exit 2; no window created)                                      |
| $ cncdepview graph.json --render out.png --select NOPE                                                               |
| no node labeled "NOPE"        (stderr; render still writes out.png)                                                  |
| $ cncdepview --audit                                                                                                 |
| usage: cncdepview PATH [flags]  (stderr, exit 1; --audit needs a path)                                               |
| $ cncdepview --render out.png                                                                                        |
| usage: cncdepview PATH [flags]  (stderr, exit 1; --render needs a path)                                              |
| ... future headless flags ...                                                                                        |
| <future: new --flag lines go here>                                                                                   |
+----------------------------------------------------------------------------------------------------------------------+
```

Headless flags in code: `--render <out.png>` (1600x1000 canvas, prints
`wrote {out}`), `--preview <label>`, `--preview-frame <n>`, `--select
<label>`, `--overview`, `--expand`, `--debug`, `--logs`, `--audit`,
`--log <file>`, `--audio-position <secs>`. `--overview` clears focus, selection
and preview, collapses groups, refits all visible nodes, and sets the status
`overview: fit-all, no focus/selection ({n} nodes)`. `--audit` prints
`audit: {n} unique assets, decoded {d}, failed {f} (duplicates={dup},
IniKey/IniSection={ini}, archives={arch})`, then `  decoded {kind}: {n}`
lines, `  failure reasons:` with `   {n:5}  {reason}` lines, and up to 25
`  fail {who}: {e}` sample lines. Load failure in GUI mode prints
`cncdepview: {e}` to stderr and exits the event loop.

## cncviewer (GUI)

Binary: `cncviewer` (`crates/gui/src/main.rs`, crate `cnc-asset-viewer`).
winit + softbuffer. Window title: `cncviewer — C&C asset viewer`. Initial
inner size 1024x640 physical pixels (clamped to at least 320x200). Usage:
`cncviewer [path] [--palette <file.pal>] [--scale <1|2>]`; path may be a MIX archive, SHP,
VQA, WSA, PCX/TGA/BMP image, AUD, PAL, FNT, tileset, MAP (scenario INI), or a directory (scanned
for known assets). Files can be dropped onto the window at runtime. `--help`/`-h`
prints `usage: cncviewer [path] [--palette <file.pal>] [--scale <1|2>]` plus
`  path: MIX | SHP | VQA | WSA | PCX | TGA | BMP | AUD | PAL | FNT | TILESET | MAP | directory`
and `  --scale <1|2>: font scale (default 1; F2 toggles 1x/2x)`, and returns.
An invalid `--scale` value exits 2. A second positional argument exits 2.

Layout (from `crates/gui/src/render.rs`): two-line top status bar, left
list panel (one third of width, clamped 160..400 px; below 480 px window
width the floor drops so the preview keeps the remainder), right preview
panel with border. Both status lines ellipsis-truncate to the window
width; non-ASCII punctuation renders as its ASCII equivalent.
Status line 1 is the viewer status, plus `  |  warning: {warning}` when a palette warning exists (e.g.
`warning: no palette found; using grayscale ramp`). Status line 2 is always:
`q quit  Esc close  s save PNG/SHP(paint)  p paint  a export-all  r reopen`
`/ search  F2 font scale  Up/Dn/click/wheel navigate  Enter/dbl-click preview`
`,/. frame  Left/Right frame (no list)  Space/click-preview play`
plus `  |  {n} items` when the list is non-empty.

Keybindings (from `handle_key` in code): `q` quit; Esc close (clears
content and list, status `closed — drop a file or restart with a path`);
`s` save PNG (`cncviewer_{epoch_millis}_{slot}_{counter}.png` in cwd —
milliseconds plus a monotonic counter, so same-millisecond saves never
collide; slots `image`, `shp`, `anim`, `aud`, `pal`, `fnt`, `tile`;
audio/palette give `save not supported for this type`, nothing loaded
gives `nothing to save`); `a` export-all: every SHP/animation frame as
`cncviewer_{epoch_millis}_{slot}_{counter}_f{frame:04}.png` (status
`saved {n} frames`); single-image kinds save their one image; `r`
reopens the last successfully opened path (in-memory only, no config
file; with none, `no recent file to reopen`); `,`/`.` (shown as `</>`
in the footer) step frame back/forward and stop playback; Space toggle
play (shapes step at 10 fps, animations at their own fps, AUD plays or
pauses via the shared audio backend (in-process rodio primary,
temp-WAV child player fallback when no output device is available) —
stopped on track change,
close, and quit, with the position shown in the status and as a yellow
playhead line over the waveform); Up/Down move
selection (wraps), PgUp/PgDn move by one page of rows, Home/End jump to
first/last, Enter preview selected row; Left/Right also step frames when
no list is showing. `/` starts type-to-search over list labels
(case-insensitive substring): typing jumps to the first match at or
after the selection, Enter jumps to the next match (wrapping),
Backspace deletes a character, Esc cancels search (clearing the query)
instead of closing; while searching the status line shows
`/{query}: {pos}/{count} matches` or `no match for '{query}'`, and
other keys are ignored. `F2` toggles the integer font scale 1x/2x
(also `--scale <1|2>` at startup); at 2x glyphs render as 16x16
blocks and layout metrics (row height, top bar, list columns/rows)
scale accordingly; 1x is unchanged. Mouse: click a list row to select it, click the selected
row again (or double-click within 500 ms) to preview, wheel scrolls the list
selection (or steps frames when no list is showing), click the preview panel
to toggle play/pause. List rows are `{idx:>3} {kind_tag:5} {label}` with
kind tags `MIX`, `SHP`, `VQA`, `WSA`, `IMAGE`, `AUD`, `PAL`, `FNT`, `TILE`, `MAP`, or `?` for an
unknown MIX entry; when fewer than 20 columns fit, rows drop the kind tag
(`{idx:>3} {label}`) so labels stay readable. Long rows and the empty
preview text ellipsis-truncate to their panel. Empty list shows `(empty)`;
empty preview shows `no file loaded - drop a file on the window`. Colours:
background `rgb(22,22,27)`, list panel `rgb(30,30,38)`, top bar
`rgb(38,38,48)`, text `rgb(228,228,232)`, dim `rgb(150,150,162)`,
selection `rgb(54,94,168)`, waveform `rgb(90,220,120)`, border
`rgb(82,82,96)`. Images blit nearest-neighbour, fit to panel, over an 8px
checkerboard (`rgb(70,70,70)` / `rgb(40,40,40)`); the palette grid scales
its cells to fit the preview panel. Multi-frame SHP/animation previews
reserve a frame strip at the preview bottom (thumbnails, current frame
bordered in selection blue) when the panel is tall enough. The AUD
playhead line is `rgb(255,224,108)`. After Esc close with a recent path,
status line 1 shows `closed — last: {path} (r reopen)`.
Paint mode (`p`, Shape content only; other content shows `paint: SHP only (p)`):
status line 1 shows `PAINT idx {n} rgb({r},{g},{b}) frame {cur}/{total} cur({x},{y})`
plus `transparent` at index 0 and `grayscale palette` on the grayscale fallback
(the `warning:` suffix is preserved); `[`/`]` cycle the palette index 0..255 with
wraparound (0 = transparent/erase); click or drag on the preview paints through
the same fit/center/frame-strip transform as the draw, arrow keys move the paint
cursor (clamped to the frame) and paint the pixel landed on, `,`/`.` step frames
(edits are per-frame), Space/click-preview play is suspended, and `s` saves the
whole shape as SHP via `cnc_shp::encode` to
`cncviewer_{epoch_millis}_shp_{counter}.shp` in the cwd (status `saved {name}`;
encode/write errors show `save SHP failed: {e}` / `save failed: {e}` and write no
file). The preview shows a yellow cursor cell, a `PAINT {n}` label with color
swatch, and a mini 16x16 palette grid with the current index outlined. `p` again
exits paint mode; opening/closing/previewing another file also exits it. No undo.

Status strings (from code): initial
`Open a file: cncviewer <path>, or drop one on the window`; directory
`{path}: {n} assets — Up/Down select, Enter preview, q quit`; MIX
`MIX {path}: {n} entries — Up/Down select, Enter preview, q quit`;
zero assets (directory or MIX) instead show `no known assets in {path}`;
failures `scan failed: {e}`, `not found: {path}`, `MIX open failed: {e}`,
`load failed: {e}`, `{label}: {e}`. Content summaries: `{title}: {w}x{h}`
(image), `SHP: {w}x{h}, frame {cur}/{total}`, `ANIM: {w}x{h}, {fps:.0}
fps, frame {cur}/{total}`, `AUD: {hz} Hz, {ch} ch, {pos:.2}/{dur:.2} s
({playing|paused|no player})`, `{title}: 256 colors` (palette),
`FNT {title}: {glyphs} glyphs, atlas {w}x{h}` (font), `TILESET {title}:
{cells} cells, {icons} icons, {w}x{h}` plus `, RA` for Red Alert
tilesets.

Mockup footers below are abbreviated; the full status line 2 quoted
above (`p paint  a export-all  r reopen  / search  F2 font scale ...`)
is authoritative.

```text
+----------------------------------------------------------------------------------------------------------------------+
| cncviewer window - empty state and MIX list                                                                          |
+----------------------------------------------------------------------------------------------------------------------+
| cncviewer — C&C asset viewer                                                                                         |
| Open a file: cncviewer <path>, or drop one on the window                                                             |
| q quit  Esc close  s save PNG  Up/Dn/click/wheel navigate  Enter/dbl-click preview  </> frame  Space play            |
|                                                                                                                      |
| (empty)                                        | no file loaded                                                      |
|                                                |                                                                     |
|                                                |   (drop a MIX, SHP, VQA, WSA, PCX, TGA, BMP, AUD, PAL,              |
|                                                |    or a directory anywhere on this window)                          |
| ... future panels ...                                                                                                |
| closed - last: /path/TANK.SHP (r reopen)                                                                             |
|                                                                                                                      |
| $ cncviewer GENERAL.MIX                                                                                              |
| MIX /path/GENERAL.MIX: 42 entries — Up/Down select, Enter preview, q quit   (status line 1)                          |
|   1 SHP  TANK.SHP                                     | no file loaded                                               |
|   2 IMAGE ICON.PCX                                   |                                                               |
|   3 AUD  THEME.AUD                                   |                                                               |
|   4 ?    1A2B3C4D.bin                                |                                                               |
|   ...                                                |                                                               |
| q quit  Esc close  s save PNG  Up/Dn/PgUp/PgDn/Home/End navigate  Enter preview  </> frame  Space play  |  42 items  |
+----------------------------------------------------------------------------------------------------------------------+
```

```text
+----------------------------------------------------------------------------------------------------------------------+
| cncviewer window - SHP shape preview (Space plays at 10 fps)                                                         |
+----------------------------------------------------------------------------------------------------------------------+
| cncviewer — C&C asset viewer                                                                                         |
| SHP: 48x32, frame 1/8  |  no palette found; using grayscale ramp                                                     |
| q quit  Esc close  s save PNG  Up/Dn/PgUp/PgDn/Home/End navigate  Enter preview  </> frame  Space play               |
|                                                                                                                      |
|   1 SHP  TANK.SHP  <- selected (rgb(60,90,160))       | +------------------------------+                             |
|   2 SHP  INFANTRY.SHP                                | |                              |                              |
|   3 IMAGE ICON.PCX                                   | |        (shape frame,         |                              |
|                                                      | |         checkerboard)        |                              |
|                                                      | |                              |                              |
|                                                      | +------------------------------+                              |
|                                                      | ,/. step frame   Space play/pause   s save PNG                |
| ... future panels ...                                                                                                |
| frame strip: thumbnails, current bordered                                                                            |
| q quit  Esc close  s save PNG  Up/Dn/PgUp/PgDn/Home/End navigate  Enter preview  </> frame  Space play  |  3 items   |
+----------------------------------------------------------------------------------------------------------------------+
```

```text
+----------------------------------------------------------------------------------------------------------------------+
| cncviewer window - animation, audio waveform, palette, image previews                                                |
+----------------------------------------------------------------------------------------------------------------------+
| cncviewer — C&C asset viewer                                                                                         |
| ANIM: 320x200, 15 fps, frame 1/120                                                                                   |
| q quit  Esc close  s save PNG  Up/Dn/PgUp/PgDn/Home/End navigate  Enter preview  </> frame  Space play               |
|                                                                                                                      |
| (no list: single file)                             | +------------------------------+                                |
|                                                    | |   (VQA/WSA frame, playing)   |                                |
|                                                    | +------------------------------+                                |
|                                                    | Space pause   ,/. step   s save PNG                             |
|                                                                                                                      |
| AUD: 22050 Hz, 1 ch, 2.00 s                        | waveform:                                                       |
|                                                    |   _.-~-._.-~-._.-~-._.-~-._                                     |
|                                                    |  (green rgb(90,220,120) waveform)                               |
|                                                                                                                      |
| theme.pal: 256 colors                              | [16x16 swatch grid, 256 cells]                                  |
|                                                    | [#000000][#000080]...[#FFFFFF]                                  |
|                                                                                                                      |
| icon.pcx: 64x64                                    | +------------------------------+                                |
|                                                    | |   (image, fit, checkerboard) |                                |
|                                                    | +------------------------------+                                |
| ... future panels ...                                                                                                |
| AUD playhead: yellow line at position                                                                                |
| q quit  Esc close  s save PNG  Up/Dn/PgUp/PgDn/Home/End navigate  Enter preview  </> frame  Space play               |
+----------------------------------------------------------------------------------------------------------------------+
```

```text
+----------------------------------------------------------------------------------------------------------------------+
| cncviewer window - MAP preview (scenario INI)                                                                        |
+----------------------------------------------------------------------------------------------------------------------+
| cncviewer - C&C asset viewer                                                                                         |
| MAP sc.ini: 8x6 desert, 2 placements | Terrain 2 Overlay 0 Smudge 0 Units 0 Structures 0 Infantry 0                  |
| q quit  Esc close  s save PNG  p paint  a export-all  r reopen  / search  F2 font scale  (footer abbreviated)        |
|                                                                                                                      |
| (no list: single file)                             | +------------------------------+                                |
|                                                     | | . . . . . . . . (theater   |                                 |
|                                                     | | . . . . . . . .  base tint,|                                 |
|                                                     | | . . . . . . . .  checker)  |                                 |
|                                                     | +------------------------------+                               |
|                                                     | Terrain/Overlay/Smudge markers, then Units/                    |
|                                                     | Structures/Infantry on top (legend order)                      |
| ... future panels ...                                                                                                |
| <future: BIN status line goes here when sibling BIN is unsupported>                                                  |
| MAP sc.ini: 8x6 desert, 2 placements ... (BIN unsupported)  (status line 1 variant)                                  |
+----------------------------------------------------------------------------------------------------------------------+
```

MAP preview facts (from `draw_map_preview` in `crates/gui/src/render.rs`):
Width x Height cell grid fitted into the preview rect with the
theater base tint (alternating shade per cell); placement markers
drawn in legend order Terrain, Overlay, Smudge, Units, Structures,
Infantry so bright unit markers land on top. On-disk files load via
`cnc_map::load` (sibling BIN considered); an unsupported BIN layout
still yields the INI placements with ` (BIN unsupported)` in the
status summary. Byte-only sources (MIX entries) parse the INI text.

Preview-kind notes: a single asset path opens directly with no list rows
(animations start playing; shapes start paused). Directory scans list
only known asset extensions. MIX entries are labelled by common hint
names when known, otherwise `{id:08X}.bin`. Palette search for MIX
entries uses the archive directory plus the entry label, so sibling `.PAL`
files are found; `--palette <file.pal>` overrides. Load errors surface in
status line 1 (`load failed: {e}`, `{label}: {e}`) with format-specific
prefixes from `LoadError` (`IO error:`, `image error:`, `SHP error:`,
`animation error:`, `MIX error:`, `AUD error:`, `unrecognized format`).

## Future surfaces

Empty wide frames reserved for planned surfaces. Fill one in (do not add a
second frame elsewhere) when the surface is implemented, and move its row
in the inventory table from `planned` to `implemented`. Anything drawn in
these frames before implementation must be marked `PROPOSED`.

```text
+----------------------------------------------------------------------------------------------------------------------+
| PROPOSED - future CLI surface (empty frame)                                                                          |
+----------------------------------------------------------------------------------------------------------------------+
| $ <future-binary> --help                                                                                             |
| usage:                                                                                                               |
|   <future-binary> <command> [options]                                                                                |
|                                                                                                                      |
| <future: paste verbatim usage() output here>                                                                         |
| ... future commands ...                                                                                              |
| <future: success output lines>                                                                                       |
| <future: error output lines, exit 1>                                                                                 |
| ... future panels ...                                                                                                |
+----------------------------------------------------------------------------------------------------------------------+
```

```text
+----------------------------------------------------------------------------------------------------------------------+
| PROPOSED - future GUI panel (empty frame)                                                                            |
+----------------------------------------------------------------------------------------------------------------------+
| <future-window-title>                                                                                                |
| <future: header line - counts / status>                                                                              |
|                                                                                                                      |
|   +------------------------------+  +------------------------------+                                                 |
|   | <future: left panel>         |  | <future: right panel>        |                                                 |
|   |                              |  |                              |                                                 |
|   +------------------------------+  +------------------------------+                                                 |
|                                                                                                                      |
| ... future panels ...                                                                                                |
| <future: footer / key hints line>                                                                                    |
+----------------------------------------------------------------------------------------------------------------------+
```

```text
+----------------------------------------------------------------------------------------------------------------------+
| PROPOSED - future dialog (empty frame)                                                                               |
+----------------------------------------------------------------------------------------------------------------------+
| <future-dialog-title>                                                                                                |
| +--------------------------------------------------------------+                                                     |
| | <future: dialog body text>                                   |                                                     |
| |                                                              |                                                     |
| | <future: confirm>  <future: cancel>                          |                                                     |
| +--------------------------------------------------------------+                                                     |
| ... future panels ...                                                                                                |
| <future: footer / key hints line>                                                                                    |
+----------------------------------------------------------------------------------------------------------------------+
```

## Future additions

Backlog of planned screens. Add a row when a screen is planned; do not
draw it as implemented until code exists. Leave rows empty rather than
deleting the table.

| Surface | Binary | Entry file | Mockup section | Status |
|---|---|---|---|---|
|  |  |  |  | planned |
|  |  |  |  | planned |
|  |  |  |  | planned |
| <future surface> | <future binary> | <future entry file> | `## Future surfaces` | planned |

## Verification notes

- Inventory source: glob `crates/**/main.rs` (5 binaries), `[[bin]]` names
  in `crates/*/Cargo.toml`, usage/help strings and keybinding handlers in
  each `main.rs`, draw functions in `crates/gui/src/render.rs` and
  `crates/depgui/src/main.rs`, preview/log modules, and the CLI/GUI
  contracts in `AGENTS.md`.
- Not verified by running: no binary was executed for this document, and
  no GUI was opened. Mockup values (paths, counts, sizes, fps) are
  representative; formats and strings are quoted from code.
- The `cncdeps --edge bogus` error wording and the `cncdepview`
  search-match semantics (Enter cycles matches with wrap-around, stays
  in search; Esc cancels) are quoted from code, not representative.
- The `cncdepview` legend rows in mockups are documentation annotations
  summarising `node_color`/`edge_color`; the code also draws the legend
  on screen (top-right panel, `h` toggles).
