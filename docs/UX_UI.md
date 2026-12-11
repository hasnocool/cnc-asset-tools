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

Exit-code summary (from code, differs per binary — do not unify in mockups):

- `cncassets`: 0 success, 1 error with `cncassets: {msg}` on stderr.
- `cncdeps`: 0 success, 1 error with `error: {e}` on stderr; no arguments
  prints usage and exits 2.
- `cncdepview`: GUI exits via `q` / Esc / window close; headless modes print
  to stdout/stderr (see its terminal mockup). No `--help` handling in code.
- `cncviewer`: `--help`/`-h` prints usage and returns; a second positional
  argument prints `unexpected argument: {other}` and exits 2; event-loop
  failure exits 1.

## Inventory

| Surface | Binary | Entry file | Mockup section | Status |
|---|---|---|---|---|
| Asset CLI | `cncassets` | `crates/cli/src/main.rs` | `cncassets` (CLI) | implemented |
| Dependency CLI | `cncdeps` | `crates/depcli/src/main.rs` | `cncdeps` (CLI) | implemented |
| Dependency graph GUI + headless | `cncdepview` | `crates/depgui/src/main.rs` | `cncdepview` (GUI) | implemented |
| Asset viewer GUI | `cncviewer` | `crates/gui/src/main.rs` | `cncviewer` (GUI) | implemented |
| Depview preview panel | `cncdepview` | `crates/depgui/src/preview.rs` | `cncdepview` preview panel | implemented |
| Depview log panel | `cncdepview` | `crates/depgui/src/logging.rs` | `cncdepview` log panel | implemented |
| Viewer preview kinds | `cncviewer` | `crates/gui/src/render.rs` | `cncviewer` preview kinds | implemented |
| <future surface> | <future binary> | <future entry file> | `## Future surfaces` | planned |

Binaries were inventoried by globbing `crates/**/main.rs` (4 hits:
`cli`, `depcli`, `depgui`, `gui`) and cross-checked against `[[bin]]` names
in each crate manifest (`cncassets`, `cncdeps`, `cncdepview`, `cncviewer`).
Library crates (`cnc-mix`, `cnc-shp`, `cnc-aud`, `cnc-vqa`, `cnc-imaging`,
`cnc-deps`, `cnc-lcw-decode`, `cnc-tileset`) have no `main.rs` and no
user-facing surface of their own; they appear only through the binaries.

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
stdout and exit 0. No arguments prints usage as an error (exit 1). Unknown
command prints `unknown command '{other}'` plus usage on stderr, exit 1.
Every error is prefixed `cncassets: ` on stderr. Palette fallback (code
doc comment): `--palette <file>` reads a raw 768-byte palette; an embedded
palette wins; with neither, a grayscale ramp (index i -> RGB (i,i,i)) is
used. VQA audio is written at 22050 Hz mono.

```text
+----------------------------------------------------------------------------------------------------------------------+
| cncassets --help (usage() verbatim)                                                                                  |
+----------------------------------------------------------------------------------------------------------------------+
| $ cncassets --help                                                                                                   |
| usage:                                                                                                               |
|   cncassets discover [--json]                                                                                        |
|   cncassets inspect <file>                                                                                           |
|   cncassets mix list <archive>                                                                                       |
|   cncassets mix find <archive> <name>                                                                                |
|   cncassets mix extract <archive> <outdir> [--name <n>]...                                                           |
|   cncassets mix create <archive> <file>...                                                                           |
|   cncassets shp info <file>                                                                                          |
|   cncassets shp render <file> [--frame N|--all] [--palette <pal>] <out.png|outdir>                                   |
|   cncassets aud info <file>                                                                                          |
|   cncassets aud decode <file> <out.wav>                                                                              |
|   cncassets vqa info <file>                                                                                          |
|   cncassets vqa decode <file> <outdir> [--palette <pal>] [--audio <out.wav>]                                         |
|   cncassets wsa decode <file> [--palette <pal>] <outdir>                                                             |
|   cncassets img info <file>                                                                                          |
|   cncassets img convert <in> <out.{png,tga,bmp,ppm}>                                                                 |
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
| cncassets: mix needs a subcommand (list/find/extract/create)                                                         |
| $ cncassets shp                                                                                                      |
| cncassets: shp needs a subcommand (info/render)                                                                      |
| $ cncassets aud                                                                                                      |
| cncassets: aud needs a subcommand (info/decode)                                                                      |
| $ cncassets vqa                                                                                                      |
| cncassets: vqa needs a subcommand (info/decode)                                                                      |
| $ cncassets wsa                                                                                                      |
| cncassets: wsa needs a subcommand: decode <file> [--palette <pal>] <outdir>                                          |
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
Commands: `scan`, `stats`, `query`, `tree`, `dot`, `mermaid`. `-h`,
`--help`, and `help` print usage and exit 0. No arguments prints usage and
exits 2. Unknown command: `unknown command \`{other}\` (try --help)`, exit 1.
All errors are prefixed `error: ` on stderr. Edge kinds accepted by
`--edge`: `contains|references|palette|audio|video|remap` (AGENTS.md
contract; `parse_edge_kind` in code). `dot`/`mermaid` print to stdout, or
to `--out <file>` with no stdout text.

```text
+----------------------------------------------------------------------------------------------------------------------+
| cncdeps --help (print_usage verbatim)                                                                                |
+----------------------------------------------------------------------------------------------------------------------+
| $ cncdeps --help                                                                                                     |
| usage:                                                                                                               |
|   cncdeps scan <root> [--no-ini] [--max-entries N] [--out graph.json]                                                |
|   cncdeps stats <graph.json>                                                                                         |
|   cncdeps query <graph.json> <node-label-or-id> [--refs] [--deps] [--path <target>]                                  |
|   cncdeps tree <graph.json> <root> [--depth N]                                                                       |
|   cncdeps dot <graph.json> [--edge KIND] [--out file]                                                                |
|   cncdeps mermaid <graph.json> [--edge KIND] [--out file]                                                            |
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
| ... future success lines ...                                                                                         |
| <future: one representative line per new command>                                                                    |
+----------------------------------------------------------------------------------------------------------------------+
```

Notes: `scan` prints `scanned {root} in {elapsed:.2?}`, then
`nodes: {n} ({k} kinds)` with one `  {Kind:?}: {n}` line per kind, then
`edges: {n}` with one `  {EdgeKind:?}: {n}` line per edge kind, then
`wrote {path}` when `--out` is given. `stats` prints the same counts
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
| error: unknown edge kind `bogus` (representative; verify parse_edge_kind)                                            |
| $ cncdeps scan /nonexistent --max-entries abc                                                                        |
| error: --max-entries needs a number                                                                                  |
| ... future error lines ...                                                                                           |
| <future: new subcommand error strings go here>                                                                       |
+----------------------------------------------------------------------------------------------------------------------+
```

Note: the `--edge bogus` wording above is representative; the exact
`parse_edge_kind` error string was not quoted verbatim in this pass.
Verify against `crates/depcli/src/main.rs` before relying on it.

## cncdepview (GUI)

Binary: `cncdepview` (`crates/depgui/src/main.rs`, crate `cnc-dep-viewer`).
winit + softbuffer. Window title: `cncdepview — {path}`, or
`cncdepview — usage: cncdepview <graph.json | asset-root>` when no path is
given. Initial inner size 1200x800 logical pixels. Argument is a graph
JSON (`.json`) or an asset root directory (scanned synchronously; prints
`scanning {path} ...` to stderr first). A dropped file at runtime reloads
the graph. There is no `--help` handling in code.

On-screen text (all from `draw_view` in code):

- Header line 1: `{nodes} nodes / {edges} edges   filter: {filter}   layout: {layered|spring}   {status}`
  where `{filter}` is `all` or an edge name (`contains`, `references`,
  `palette`, `audio`, `video`, `remap`).
- Selected lines (only when a node is selected): `{Kind:?}  {label}` then
  the node detail truncated to 140 chars.
- Search line (only while searching): `search: {query}`.
- Footer line (always): `q quit  arrows pan  +/- zoom  t/g layout  f focus  n next archive
  p play  x export  k filter  / search  h legend`

Keybindings (from `handle_key` in code): `q` quit (exit 0); arrows and
`WASD` pan; `+`/`=` and `-` zoom (also mouse wheel, clamped 0.1 to 4.0);
left-drag pan, click select; `f` toggle focus one-hop neighbourhood;
`t` layered layout, `g` spring layout; `k` cycle edge filter
(all -> contains -> references -> palette -> audio -> video -> remap ->
all); `/` search (type, Enter = next match and repeat while searching, Esc = cancel and clear);
`r` reset view (clears focus, selection, preview); `n`/`N` next archive;
`p`/`P` play/pause preview media; `x`/`X` export preview still to
`cncdepview_preview.png`; `l`/`L` toggle log panel; `h`/`H` toggle legend; Esc quits when not
searching (window-event handler), cancels search when searching.

Default state: layered layout, filter `all`, no selection — unless the
graph has more than 200 nodes, in which case focus starts on the first
Archive node. Categories with at least 10 children under an archive
collapse into one synthetic group node labelled `{Kind} x{N}` (expand cap
300 members; click the group to expand/collapse). Node labels are drawn
only for archives at zoom > 0.35, for the selected/hovered node, or for
all visible nodes at zoom > 0.5 when at most 600 nodes are visible;
labels truncate to 16 chars. Selected node gets a white outline.

Legend: code draws an on-screen legend panel in the top-right corner
(left of the preview panel when one is open), toggled with `h`. It lists
every node kind with a `node_color` swatch and text label, and every edge
kind with an `edge_color` line sample and text label. Node colours:
Archive `#897BFF`, Entry `#6E7688`, IniSection `#9C8CFF`, IniKey `#B07CFF`,
Image `#2ECC71`, Shape `#5DADE2`, Audio `#FFB86C`, Video `#E06CCC`,
Palette `#FFE06C`, Other `#888888`. Edge colours: Contains `#555566`,
References `#8A8AA0`, Palette `#FFE06C`, Audio `#FFB86C`, Video `#E06CCC`,
Remap `#66DD88`. The legend rows in the mockups below remain doc
annotations summarising the same colours.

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
| LEGEND (doc annotation, not drawn): Archive #897BFF  Shape #5DADE2  Audio #FFB86C  Video #E06CCC                     |
| Palette #FFE06C  IniKey #B07CFF  Other #888888                                                                       |
| EDGES (doc annotation, not drawn): contains #555566  references #8A8AA0  palette #FFE06C                             |
| audio #FFB86C  video #E06CCC  remap #66DD88                                                                          |
| ... future panels ...                                                                                                |
| <future: minimap / overview slot>                                                                                    |
| q quit  arrows pan  +/- zoom  t/g layout  f focus  n next archive  p play  x export  k filter  / search              |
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
| LEGEND (doc annotation, not drawn): Archive #897BFF  Shape #5DADE2  Palette #FFE06C  IniKey #B07CFF                  |
| ... future panels ...                                                                                                |
| <future: neighbour list slot>                                                                                        |
| q quit  arrows pan  +/- zoom  t/g layout  f focus  n next archive  p play  x export  k filter  / search              |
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
| LEGEND (doc annotation, not drawn): Archive #897BFF  Shape #5DADE2  Audio #FFB86C  Video #E06CCC                     |
| Palette #FFE06C  IniKey #B07CFF  Other #888888                                                                       |
| ... future panels ...                                                                                                |
| <future: layout controls slot>                                                                                       |
| q quit  arrows pan  +/- zoom  t/g layout  f focus  n next archive  p play  x export  k filter  / search              |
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
| q quit  arrows pan  +/- zoom  t/g layout  f focus  n next archive  p play  x export  k filter  / search              |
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
| q quit  arrows pan  +/- zoom  t/g layout  f focus  n next archive  p play  x export  k filter  / search              |
+----------------------------------------------------------------------------------------------------------------------+
```

Preview panel facts (from `draw_preview` / `preview.rs` in code): panel
width is half the viewport clamped to 320..560 px, drawn on the right.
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
Export (`x`) writes `cncdepview_preview.png` in the cwd; status becomes
`wrote cncdepview_preview.png` or `export failed: {e}` (also
`nothing selected` / `selected node has no still image to export`).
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
| cncdepview: give a graph JSON or asset root        (stderr, then exits)                                              |
| $ cncdepview graph.json --render out.png --select NOPE                                                               |
| no node labeled "NOPE"        (stderr; render still writes out.png)                                                  |
| $ cncdepview --audit                                                                                                 |
| usage: cncdepview <graph.json | asset-root> --audit        (stderr)                                                  |
| $ cncdepview --render out.png                                                                                        |
| usage: cncdepview <graph.json | asset-root> --render <out.png>        (stderr)                                       |
| ... future headless flags ...                                                                                        |
| <future: new --flag lines go here>                                                                                   |
+----------------------------------------------------------------------------------------------------------------------+
```

Headless flags in code: `--render <out.png>` (1600x1000 canvas, prints
`wrote {out}`), `--preview <label>`, `--preview-frame <n>`, `--select
<label>`, `--overview`, `--expand`, `--debug`, `--logs`, `--audit`,
`--log <file>`, `--audio-position <secs>`. `--audit` prints
`audit: {n} unique assets, decoded {d}, failed {f} (duplicates={dup},
IniKey/IniSection={ini}, archives={arch})`, then `  decoded {kind}: {n}`
lines, `  failure reasons:` with `   {n:5}  {reason}` lines, and up to 25
`  fail {who}: {e}` sample lines. Load failure in GUI mode prints
`cncdepview: {e}` to stderr and exits the event loop.

## cncviewer (GUI)

Binary: `cncviewer` (`crates/gui/src/main.rs`, crate `cnc-asset-viewer`).
winit + softbuffer. Window title: `cncviewer — C&C asset viewer`. Initial
inner size 1024x640 physical pixels (clamped to at least 320x200). Usage:
`cncviewer [path] [--palette <file.pal>]`; path may be a MIX archive, SHP,
VQA, WSA, PCX/TGA/BMP image, AUD, PAL, or a directory (scanned for known
assets). Files can be dropped onto the window at runtime. `--help`/`-h`
prints `usage: cncviewer [path] [--palette <file.pal>]` plus
`  path: MIX | SHP | VQA | WSA | PCX | TGA | BMP | AUD | PAL | directory`
and returns. A second positional argument exits 2.

Layout (from `crates/gui/src/render.rs`): two-line top status bar, left
list panel (one third of width, clamped 160..400 px), right preview panel
with border. Status line 1 is the viewer status, plus
`  |  {warning}` when a palette warning exists (e.g.
`no palette found; using grayscale ramp`). Status line 2 is always:
`q quit  Esc close  s save PNG  Up/Dn/click/wheel navigate  Enter/dbl-click preview  </> frame  Space/click-preview play`
plus `  |  {n} items` when the list is non-empty.

Keybindings (from `handle_key` in code): `q` quit; Esc close (clears
content and list, status `closed — drop a file or restart with a path`);
`s` save PNG (`cncviewer_{epoch}_{slot}.png` in cwd, slots `image`, `shp`,
`anim`, `aud`, `pal`; audio/palette give `save not supported for this
type`, nothing loaded gives `nothing to save`); `,`/`.` (shown as `</>`
in the footer) step frame back/forward and stop playback; Space toggle
play (shapes step at 10 fps, animations at their own fps); Up/Down move
selection (wraps), PgUp/PgDn move by one page of rows, Home/End jump to
first/last, Enter preview selected row; Left/Right also step frames when
no list is showing. Mouse: click a list row to select it, click the selected
row again (or double-click within 500 ms) to preview, wheel scrolls the list
selection (or steps frames when no list is showing), click the preview panel
to toggle play/pause. List rows are `{idx:>3} {kind_tag:4} {label}` with
kind tags `MIX`, `SHP`, `VQA`, `WSA`, `IMAGE`, `AUD`, `PAL`, or `?` for an
unknown MIX entry; empty list shows `(empty)`; empty preview shows
`no file loaded`. Colours: background `rgb(24,24,28)`, top bar
`rgb(36,36,44)`, text `rgb(220,220,220)`, dim `rgb(140,140,150)`,
selection `rgb(60,90,160)`, warning `rgb(230,180,60)`, waveform
`rgb(90,220,120)`, border `rgb(70,70,80)`. Images blit nearest-neighbour,
fit to panel, over an 8px checkerboard (`rgb(70,70,70)` / `rgb(40,40,40)`).

Status strings (from code): initial
`Open a file: cncviewer <path>, or drop one on the window`; directory
`{path}: {n} assets — Up/Down select, Enter preview, q quit`; MIX
`MIX {path}: {n} entries — Up/Down select, Enter preview, q quit`;
failures `scan failed: {e}`, `not found: {path}`, `MIX open failed: {e}`,
`load failed: {e}`, `{label}: {e}`. Content summaries: `{title}: {w}x{h}`
(image), `SHP: {w}x{h}, frame {cur}/{total}`, `ANIM: {w}x{h}, {fps:.0}
fps, frame {cur}/{total}`, `AUD: {hz} Hz, {ch} ch, {secs:.2} s`,
`{title}: 256 colors` (palette).

```text
+----------------------------------------------------------------------------------------------------------------------+
| cncviewer window - empty state and MIX list                                                                          |
+----------------------------------------------------------------------------------------------------------------------+
| cncviewer - C&C asset viewer                                                                                         |
| Open a file: cncviewer <path>, or drop one on the window                                                             |
| q quit  Esc close  s save PNG  Up/Dn/click/wheel navigate  Enter/dbl-click preview  </> frame  Space/click-preview play               |
|                                                                                                                      |
| (empty)                                        | no file loaded                                                      |
|                                                |                                                                     |
|                                                |   (drop a MIX, SHP, VQA, WSA, PCX, TGA, BMP, AUD, PAL,              |
|                                                |    or a directory anywhere on this window)                          |
| ... future panels ...                                                                                                |
| <future: recent-files slot>                                                                                          |
|                                                                                                                      |
| $ cncviewer GENERAL.MIX                                                                                              |
| MIX /path/GENERAL.MIX: 42 entries - Up/Down select, Enter preview, q quit   (status line 1)                          |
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
| cncviewer - C&C asset viewer                                                                                         |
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
| <future: frame strip slot>                                                                                           |
| q quit  Esc close  s save PNG  Up/Dn/PgUp/PgDn/Home/End navigate  Enter preview  </> frame  Space play  |  3 items   |
+----------------------------------------------------------------------------------------------------------------------+
```

```text
+----------------------------------------------------------------------------------------------------------------------+
| cncviewer window - animation, audio waveform, palette, image previews                                                |
+----------------------------------------------------------------------------------------------------------------------+
| cncviewer - C&C asset viewer                                                                                         |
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
| <future: playback scrubber slot>                                                                                     |
| q quit  Esc close  s save PNG  Up/Dn/PgUp/PgDn/Home/End navigate  Enter preview  </> frame  Space play               |
+----------------------------------------------------------------------------------------------------------------------+
```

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

- Inventory source: glob `crates/**/main.rs` (4 binaries), `[[bin]]` names
  in `crates/*/Cargo.toml`, usage/help strings and keybinding handlers in
  each `main.rs`, draw functions in `crates/gui/src/render.rs` and
  `crates/depgui/src/main.rs`, preview/log modules, and the CLI/GUI
  contracts in `AGENTS.md`.
- Not verified by running: no binary was executed for this document, and
  no GUI was opened. Mockup values (paths, counts, sizes, fps) are
  representative; formats and strings are quoted from code.
- Known representative (not verbatim) items, flagged inline: the
  `cncdeps --edge bogus` error wording, and the `cncdepview` search-match
  semantics beyond the `search: {query}` line and Enter/Esc handling.
- The `cncdepview` legend rows in mockups are documentation annotations
  summarising `node_color`/`edge_color`; the code also draws the legend
  on screen (top-right panel, `h` toggles).
