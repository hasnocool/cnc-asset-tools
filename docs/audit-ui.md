# cnc-asset-tools — UI/UX audit (Lane A)

Scope: `cncassets` (`crates/cli`), `cncdeps` (`crates/depcli`),
`cncdepview` (`crates/depgui`), `cncviewer` (`crates/gui`), plus accuracy of
`docs/UX_UI.md` against code. No code changed. Every finding cites
`file:line` read in this session or a command run listed under
Verification. `[INFERENCE]` marks judgement not directly observed.
`PROPOSED` marks new-feature recommendations not implemented.

Severity: P0 = blocks correct use / data-loss risk. P1 = major usability or
automation breakage. P2 = significant friction or inconsistency. P3 = polish.

## Inventory (verified)

| Surface | Binary | Entry | Help surface |
|---|---|---|---|
| Asset CLI | `cncassets` | `crates/cli/src/main.rs:23-71` | `help`/`--help`/`-h` only at top level (`:46-49`) |
| Dependency CLI | `cncdeps` | `crates/depcli/src/main.rs:20-55` | `-h`/`--help`/`help` top level (`:43-46`) |
| Dependency graph GUI + headless | `cncdepview` | `crates/depgui/src/main.rs:1693-1867` | none (see CLI-02) |
| Asset viewer GUI | `cncviewer` | `crates/gui/src/main.rs:673-710` | `--help`/`-h` two lines (`:682-687`) |

Manifests confirm the four `[[bin]]` names (`cncassets`, `cncdeps`,
`cncdepview`, `cncviewer`) — `grep` over `crates/{cli,depcli,depgui,gui}/Cargo.toml`.
`docs/UX_UI.md:43-48` inventory of 4 binaries matches.

Positive baseline (verified, keep): `cncviewer` empty states are explicit —
`(empty)` list (`crates/gui/src/render.rs:254-256`), `no file loaded`
preview (`:303-306`), initial status hint (`crates/gui/src/main.rs:65`).
`cncassets mix extract` prints one line per file (`crates/cli/src/main.rs:561`);
`shp render --all` prints per frame (`:661-666`). `cncdepview` header always
shows counts/filter/layout/status (`crates/depgui/src/main.rs:1137-1144`).

## Findings — CLIs

### CLI-01 P1 — `cncdepview` headless errors exit 0
Evidence: `--audit` without path prints usage and `return`s
(`crates/depgui/src/main.rs:1770-1773`); `--render` without path same
(`:1778-1781`); load failure in render mode `eprintln!` then return
(`:1850-1852`); `--select`/`--preview` miss prints `no node labeled` but
render still writes PNG and exits normally (`:1815`, `:1840`, `:1845-1848`).
`main` returns `()` (`:1693`), so process exit is 0 on all these paths.
Verified by running: `--audit` (no path) → `audit-nopath exit:0`;
`--render out.png` (no path) → `exit:0`; `/nonexistent.json --render out.png`
→ `/nonexistent.json: No such file or directory (os error 2)`, `exit:0`.
Impact: scripts/CI cannot detect failed renders/audits; stale PNG from a
previous run looks like success.
Recommendation: return `ExitCode` from `main`; exit 1 on load/render/audit
failure and on `--select`/`--preview` miss (or add `--strict`). Effort S.
Impact high.

### CLI-02 P1 — `cncdepview` has no `--help`; unknown flags silently ignored, GUI opens instead
Evidence: arg loop (`crates/depgui/src/main.rs:1708-1768`) handles only known
flags; anything else starting with `-` falls through (`:1764-1767` only
records first non-flag as path). No `--help`/`-h` branch exists. `--render`
with missing value sets `render = args.get(i+1).cloned()` = `None`
(`:1710`), so execution falls through to GUI launch (`:1854-1866`).
`--preview-frame`/`--audio-position` parse failures silently become `None`
(`:1720`, `:1760`). With no path, GUI mode creates the window first
(`:1383-1396`), then prints `cncdepview: give a graph JSON or asset root`
and exits (`:1427-1431`) — a window flash, exit 0.
Recommendation: add `--help` printing usage + all headless flags to stdout,
exit 0; validate flag values present; unknown `-` flags error exit 2.
Effort S. Impact high (discoverability; headless misuse opens windows).

### CLI-03 P1 — Unknown flags/extra args silently ignored or misread as files (both CLIs)
Evidence:
- `cncassets discover` filters out every `--*` arg before checking
  positionals (`crates/cli/src/main.rs:304-308`). Verified:
  `cncassets discover --bogus` → normal discover output, `exit:0`.
- `take_flag`/`take_name_flags` only consume `--flag value` when a value
  follows; a trailing `--palette` with no value stays in the positional list
  (`crates/cli/src/main.rs:99-113`, `:82-96`), producing a confusing
  arg-count error instead of "`--palette` needs a value".
- Subcommand `--help` is not handled: verified `cncassets mix --help` →
  `cncassets: unknown mix subcommand '--help'`, exit 1
  (`crates/cli/src/main.rs:506`).
- `cncdeps stats` uses only `args.first()` (`crates/depcli/src/main.rs:169`);
  `dot`/`mermaid` use only `pos.first()` (`:343-345`); `query` ignores
  positionals beyond the first two (`:205-209`). Extra args pass silently.
- `cncdeps scan` treats an unknown `--flag` as the root path if root unset,
  else `unexpected argument` (`:137-138`) — same input, two meanings by position.
Recommendation: shared strict parsing per binary: unknown flag → error
naming the flag; missing flag value → error naming the flag; extra
positionals → error. Effort M (both CLIs). Impact high for script safety.

### CLI-04 P2 — Exit-code scheme differs per binary, undocumented in help
Evidence: `cncassets` 0/1 (`crates/cli/src/main.rs:23-31`); `cncdeps` 0/1,
but no-args prints usage to **stdout** and exits 2
(`crates/depcli/src/main.rs:31-35`, `:51-55`); `cncviewer` second positional
exits 2 (`crates/gui/src/main.rs:692-693`, verified `a b` → exit 2),
event-loop failure exits 1 (`:706-709`); `cncdepview` always 0 (CLI-01).
`docs/UX_UI.md:19-28` documents this accurately but frames it as "do not
unify" — users must learn four schemes.
Recommendation: converge on 0 success / 1 runtime error / 2 usage error for
all four binaries; print usage errors to stderr. Breaking change — announce
in help text. Effort M. Impact medium-high.

### CLI-05 P2 — Error prefix and phrasing inconsistent
Evidence: `cncassets: {msg}` (`crates/cli/src/main.rs:28`); `error: {e}`
(`crates/depcli/src/main.rs:25`); `cncdepview: {e}` (`crates/depgui/src/main.rs:1422`);
bare `usage: ...` (`:1771`, `:1779`); `unexpected argument: {other}`
(`crates/gui/src/main.rs:692`); `event loop error: {e}` (`:707`).
Missing-arg phrasing varies: `mix needs a subcommand (...)`
(`crates/cli/src/main.rs:468`), `scan needs <root>`
(`crates/depcli/src/main.rs:142`), `query needs <graph.json> <node-label-or-id>`
(`:206`), `wsa needs a subcommand: decode ...` (`crates/cli/src/main.rs:790`).
Recommendation: one prefix per binary is fine, but document it; standardise
"`<cmd> needs <args>`" / "`unknown <cmd> '{x}'`" templates. Effort S.
Impact medium (log grepping, docs).

### CLI-06 P2 — Help text omits defaults, examples, exit codes; no subcommand help
Evidence: `cncassets` usage (`crates/cli/src/main.rs:54-71`) lists commands
only — no `--frame` default (0, `:611`), no palette fallback (documented
only in module doc `:10-15`, not in usage output), no examples, no exit
codes. `cncdeps` usage (`crates/depcli/src/main.rs:51-55`) omits `--depth`
default 5 (`:291`) and `--max-entries` default. `cncviewer --help`
(`crates/gui/src/main.rs:683-685`) lists path types but no keybindings —
keys are discoverable only from the in-window footer. `cncdepview`: CLI-02.
Recommendation: add one example per command, defaults inline
(`[--depth N=5]`), palette-fallback note, exit-code line; support
`<cmd> --help` for `mix/shp/aud/vqa/wsa/img` and `cncdeps` subcommands.
Effort S-M. Impact medium-high.

### CLI-07 P2 — `--json` exists only on `discover`; other commands are human-text only
Evidence: `cmd_discover` hand-rolls JSON with `json_escape`
(`crates/cli/src/main.rs:303-327`, `:137-151`). `inspect` (`:352-373`),
`mix list` (`:471-479`), `cncdeps stats` (`crates/depcli/src/main.rs:168-181`)
and `query` (`:187-244`) print text only. Wording also drifts between
overlapping commands: `inspect` SHP = `SHP shape {w}x{h}, {n} frame(s)`
(`crates/cli/src/main.rs:389-394`) vs `shp info` = `SHP {w}x{h}, {n} frame(s)`
(`:594-599`); `inspect` PCX = `PCX image {w}x{h}` (`:460`) vs `img info` =
`{w}x{h} RGBA` (`:838`).
Recommendation (PROPOSED): add `--json` to `inspect`, `mix list/find`,
`shp/aud/vqa/img info`, `cncdeps stats/query`; keep text as default.
User value: scriptable without parsing prose; one schema per command.
Cost M-L (schema design + tests). Impact high for automation users.

### CLI-08 P2 — "Not found / unknown" states exit 0 in `cncassets`
Evidence: `inspect` on unrecognised bytes prints `unknown format ({n} bytes)`
and returns Ok (`crates/cli/src/main.rs:369-372`); `discover` with no install
prints guidance to stdout and returns Ok (`:340-345`). Both are
indistinguishable from success by exit code (contrast `mix find` miss →
error exit 1, `:490`).
Recommendation: `inspect` unknown format → exit 1 (keep message); `discover`
no-install → keep exit 0 for text mode but document, since `--json` already
emits `"install": null` (`:314-317`). Effort S. Impact medium.

### CLI-09 P2 — `shp render` grayscale palette fallback is silent; VQA/WSA warn
Evidence: `cmd_shp_render` falls back to `grayscale_palette()` with no
message (`crates/cli/src/main.rs:635-638`). `decode_vqa_to_dir` prints
`note: no palette embedded and none given; using grayscale ramp` to stderr
(`:753-757`); WSA same (`:802-805`). Module doc admits grayscale is "not a
faithful colour match" (`:13-14`).
Recommendation: print the same stderr note in `shp render` when no
`--palette` given. Effort S (one `eprintln!`). Impact medium — silent wrong
colours are worse than noisy correct ones.

### CLI-10 P3 — Progress feedback inconsistent; long scans are silent
Evidence: `vqa decode`/`wsa decode` write all frames with no per-frame or
progress output (`crates/cli/src/main.rs:762-767`, `:810-815`), unlike
`shp render --all` (`:665`) and `mix extract` (`:561`). `cncdeps scan`
prints elapsed only after completion (`crates/depcli/src/main.rs:143-148`);
a multi-minute scan shows nothing. `cncdepview` scans synchronously inside
`resumed` after window creation (`crates/depgui/src/main.rs:1383-1399`) —
window appears frozen; only a stderr `scanning {path} ...` line
(`:127`) precedes it, invisible if launched from a desktop.
Recommendation: stderr progress (frames every N, scan every N archives) or
at minimum a `scanning...` status in-window before blocking. Effort M.
Impact medium [INFERENCE: scan durations on full installs not measured].

## Findings — `cncviewer`

### GUI-01 P1 — Keyboard-only; no mouse support at all
Evidence: `window_event` handles resize, drop, keyboard, redraw only
(`crates/gui/src/main.rs:560-593`); no `MouseInput`/`CursorMoved`/
`MouseWheel` arms (grep for `Mouse` in `crates/gui/src/main.rs` hits only a
filename string at `:422`). Browsing a MIX with thousands of entries means
Up/Down/PgUp/PgDn only (`:643-655`).
Recommendation (PROPOSED): click row to select, double-click/Enter to
preview, wheel to scroll list, click preview to play/pause. User value:
basic window affordance users expect. Cost M. Impact high.

### GUI-02 P2 — No search/filter in the asset list
Evidence: navigation is index-only (`move_selection`,
`crates/gui/src/main.rs:287-293`; keys `:643-655`). No `/` search, no kind
filter, unlike `cncdepview` search (`crates/depgui/src/main.rs:641-665`).
Recommendation (PROPOSED): `/` type-to-search over labels (reuse depview
semantics), maybe kind-tag filter. Cost M. Impact medium-high on large MIXes.

### GUI-03 P2 — Footer misdescribes frame-step keys; Left/Right undocumented
Evidence: footer string `</> frame` (`crates/gui/src/main.rs:381`) but actual
bindings are physical Comma/Period (`:629-636`). Left/Right also step frames
when no list is showing (`:658-665`) — absent from footer. Drop-a-file hint
exists only in the initial status (`:65`) and after Esc-close (`:371`).
Recommendation: footer `,/. frame  Left/Right frame (no list)`; keep drop
hint in empty preview text. Effort S. Impact medium (discoverability).

### GUI-04 P2 — Save PNG overwrites silently; fixed cwd, second-resolution names
Evidence: filename `cncviewer_{epoch_secs}_{slot}.png` in cwd
(`crates/gui/src/main.rs:348-355`); two saves of same slot within one second
collide and overwrite. Status does report `saved {name}` (`:357`) — good.
`cncdepview` export writes fixed `cncdepview_preview.png`
(`crates/depgui/src/main.rs:895-896`), overwriting every `x` press.
Recommendation: include milliseconds or counter; or prompt-free unique
suffix. Effort S. Impact medium (user's exported stills lost).

### GUI-05 P2 — Accessibility: 8×8 bitmap font, no scaling; colour-only warnings
Evidence: `GLYPH_W/GLYPH_H = 8` (`crates/gui/src/font.rs:5-6`); layout derives
all geometry from it (`crates/gui/src/render.rs:199-209`). No DPI/font-size
setting anywhere in `crates/gui/src/main.rs`. Palette warning is amber text
only (`COLOR_WARN rgb(230,180,60)`, `render.rs:232`; status composition in
`main.rs` via `draw_status`, `render.rs:237-242`). Selection is background
colour + brighter text (`render.rs:268-278`) — not colour-only, good.
Contrast ratios not measured in this audit — unverified.
Recommendation: font scale option (2×) at minimum; prefix warnings with
`!`/`warning:` text. Effort M. Impact medium.

### GUI-06 P3 — Small-window layout squeezes preview; long status text clips
Evidence: minimum size 320×200 (`crates/gui/src/main.rs:518`, `:565`); list
width clamped 160..400 (`crates/gui/src/render.rs:204`) leaves ~152px preview
at minimum width. `draw_status` draws both lines with no wrap/ellipsis
(`render.rs:240-241`); long paths in status line 1 clip off-edge.
Recommendation: ellipsis-truncate status line 1 (list rows already truncate,
`render.rs:282-289`); allow list collapse at narrow widths. Effort S-M.
Impact low-medium.

### GUI-07 P3 — Zero-asset directory/MIX shows misleading status
Evidence: directory scan status is `{path}: {n} assets — Up/Down select...`
even when `n=0` (`crates/gui/src/main.rs:88-92`); MIX open same (`:121-125`).
List then shows `(empty)` (`render.rs:255`) with no explanation.
Recommendation: `n=0` → status `no known assets in {path}`. Effort S.
Impact low.

## Findings — `cncdepview`

### DEP-01 P1 — No on-screen legend; node/edge kind encoded by colour only
Evidence: `draw_view` draws edges, nodes, header, footer, preview, log —
no legend (`crates/depgui/src/main.rs:1090-1164`). Kinds are distinguished
solely by `node_color` (`:668-681`, 10 colours) and edges by `edge_color`
(`:683-692`, 6 colours). `docs/UX_UI.md:386-393` admits the legend exists
only as a doc annotation.
Recommendation: draw a compact legend (toggle with footer space, or a
collapsible corner panel) listing kind swatches + edge colours with text
labels. Effort S-M. Impact high — graph is unreadable without the doc open.

### DEP-02 P1 — Search: single-shot Enter, silent no-match, forced focus, label-only
Evidence: Enter sets `searching=false` then calls `search_next` once
(`crates/depgui/src/main.rs:1223-1226`) — pressing Enter again does nothing;
user must re-press `/`. `search_next` (`:641-665`) does case-insensitive
substring match on `label` only, wraps from `selected+1`, forces
`focus=true` (`:654`), pans to hardcoded `(400,300)` offset (`:661-662`),
and has no no-match branch — silent failure. `docs/UX_UI.md:493-496`
flagged semantics unverified; now verified against `:641-665`.
Recommendation: Enter repeats next-match while search active; status line
`no match for '{q}'` / `{k}/{total} matches`; don't force focus. Effort S-M.
Impact high (search is the primary navigation on big graphs).

### DEP-03 P2 — Footer omits half the keybindings
Evidence: footer (`crates/depgui/src/main.rs:1159`) lists
`q/arrows/+/-/t/g/f/n/p/x/k//`. Implemented but unlisted: `r` reset
(`:1274-1280`), `l` log toggle (`:1305-1307`), Esc behaviour (`:1320-1327`,
window handler `:1545-1555`), WASD pan (`:1308-1311`), mouse drag/wheel
(`:1457-1536`), search editing keys (`:1211-1233`).
Recommendation: two-line footer or PROPOSED `?` help overlay listing all
bindings. Effort S (footer) / M (overlay). Impact medium.

### DEP-04 P2 — Edge filter is a blind 7-state cycle; no node-kind filter
Evidence: `k` cycles all→contains→references→palette→audio→video→remap→all
(`crates/depgui/src/main.rs:1255-1269`); header shows current filter
(`:1136-1144`) which mitigates. No way to filter nodes by kind, and no
reverse cycle.
Recommendation (PROPOSED): Shift+K reverse cycle; kind filter keys or a
small picker. Cost S-M. Impact medium.

### DEP-05 P2 — Node labels hidden at default zoom on large graphs; 16-char truncation
Evidence: labels drawn only for archives at zoom>0.35, selected/hovered, or
all-visible at zoom>0.5 when ≤600 visible (`crates/depgui/src/main.rs:1126-1128`);
default zoom 0.8 (`:157`) but large graphs exceed 600 visible, so most nodes
are anonymous colour boxes until hovered. Labels truncate to 16 chars
(`:1130`); detail line truncates to 140 (`:1149`).
Recommendation: hover tooltip with full label+kind (hover already tracked,
`:1470`); raise truncation or wrap detail. Effort M. Impact medium-high.

### DEP-06 P2 — Colour contrast/ambiguity risks (unmeasured)
Evidence: node labels drawn in near-black `0x101010` on every node colour
(`crates/depgui/src/main.rs:1131`) — on Entry `#6E7688` (`:671`) and Other
`#888888` (`:679`) contrast is plausibly poor [INFERENCE, not measured].
Edge Contains `#555566` (`:685`) on background `#101018` (`:716`) is plausibly
near-invisible [INFERENCE]. Palette/Audio/Video edge colours reuse node
colours (`:687-689` vs `:676-678`), so colour alone can't separate
"palette node" from "palette edge".
Recommendation: measure contrast (WCAG) for text-on-node and edge-on-bg;
add shape/pattern or dash differences per edge kind. Effort M. Impact medium.

### DEP-07 P2 — Esc quits (window handler) but clear-preview branch is dead code
Evidence: window-event Esc exits loop when not searching
(`crates/depgui/src/main.rs:1545-1555`); `handle_key` Esc branch clearing
preview (`:1320-1327`) is unreachable via GUI path because the window
handler intercepts first. `docs/UX_UI.md:374-375` correctly states Esc quits.
Recommendation: Esc = clear preview/close log first, second Esc quits;
delete or wire the dead branch. Effort S. Impact medium (accidental quits
lose graph state; no confirm).

### DEP-08 P2 — Key case handling inconsistent
Evidence: `q f t g k r` lowercase only (`crates/depgui/src/main.rs:1239-1280`);
`n N p P x X l L` both cases (`:1283-1307`); WASD both (`:1308-1311`).
Shift+F/T/G/K/R/Q do nothing. `cncviewer` uses physical codes, case-free
(`crates/gui/src/main.rs:624-655`).
Recommendation: normalise to lowercase match for all letter bindings.
Effort S. Impact low-medium.

### DEP-09 P3 — Empty graph and failed drop have no in-window feedback
Evidence: `View::new` on empty graph (`crates/depgui/src/main.rs:134-179`)
renders header `0 nodes / 0 edges` with no guidance. Dropped-file load
failure only `eprintln!` (`:1574`) — window unchanged, no status. (Contrast
initial load failure: stderr + exit, `:1421-1425`.)
Recommendation: status text `empty graph — drop a graph.json` /
`drop failed: {e}` in-window. Effort S. Impact low-medium.

### DEP-10 P3 — Preview panel is a dead zone covering up to half the window
Evidence: panel width = viewport/2 clamped 320..560
(`crates/depgui/src/main.rs:343-344`); clicks inside panel area select the
already-selected node instead of hit-testing (`:1495-1500`). On a 640px-wide
window the panel takes 320px (half) with no collapse control found in
`handle_key` (`:1206-1330`).
Recommendation (PROPOSED): toggle panel with Tab or `v`; document panel
click behaviour. Cost S-M. Impact low-medium.

### DEP-11 P3 — `q` calls `process::exit(0)`, bypassing cleanup
Evidence: `'q' => std::process::exit(0)` (`crates/depgui/src/main.rs:1239`).
Log file flushing on exit unverified — `Log` writes per line in
`crates/depgui/src/logging.rs` (not fully read this pass).
Recommendation: exit via event loop (`event_loop.exit()`) like Esc/close.
Effort S. Impact low [INFERENCE: possible log loss].

## `docs/UX_UI.md` accuracy vs code (drift)

Verified accurate: exit-code summary (`docs/UX_UI.md:19-28`, with CLI-01
caveat that `cncdepview` headless failures exit 0 — UX does not state exit
codes for headless modes); `cncassets`/`cncdeps` usage blocks
(`crates/cli/src/main.rs:54-71`, `crates/depcli/src/main.rs:51-55`);
`cncviewer` colours (`crates/gui/src/render.rs:227-234`), footer string
(`crates/gui/src/main.rs:381`), save slots (`:348-355`), status strings
(`:65`, `:88-92`, `:121-125`, `:371`); `cncdepview` node/edge colours
(`crates/depgui/src/main.rs:668-692`), label thresholds (`:1126-1128`),
grouping constants (`:27-32`), headless flag list (`:1693-1768`),
preview-panel width clamp (`:343-344`), log header
(`crates/depgui/src/logging.rs` via `main.rs:1074`). Frame width verified:
`wc -L docs/UX_UI.md` → `120`, 0 lines >120.

Drift / gaps:

| # | UX_UI claim | Code truth | Severity |
|---|---|---|---|
| D1 | `cncdeps --edge bogus` error shown as representative (`docs/UX_UI.md:333`, self-flagged `:341-343`) | Actual: ``unknown edge kind `bogus` (contains\|references\|palette\|audio\|video\|remap)`` (`crates/depcli/src/main.rs:69`). Self-flagged; now resolvable. | P3 |
| D2 | Search-match semantics unverified (`docs/UX_UI.md:493-496`); mockup implies Enter = next match repeatedly (`:485`) | Enter exits search after one jump (`crates/depgui/src/main.rs:1223-1226`); substring, label-only, wrap, forced focus (`:641-665`). See DEP-02. | P2 |
| D3 | No-path `cncdepview` mockup: stderr then exits (`docs/UX_UI.md:567-568`) | Window is created first (`crates/depgui/src/main.rs:1383-1396`), then stderr + exit 0 (`:1427-1431`). Window flash + exit code undocumented. | P3 |
| D4 | Palette fallback prose reads uniform (`docs/UX_UI.md:77-80`) | `shp render` fallback silent; only VQA/WSA print notes (`crates/cli/src/main.rs:635-638` vs `:754-756`, `:803`). See CLI-09. | P2 |
| D5 | Status mockups use ASCII `-` (`docs/UX_UI.md:630-631`, `:654`) | Code uses em dash `—` (`crates/gui/src/main.rs:89`, `:122`, `:371`). Typographic only. | P3 |
| D6 | `cncviewer` footer `</> frame` presented as keybinding (`docs/UX_UI.md:607`, `:614-615` notes `,`/`.`) | Faithful to footer string (`crates/gui/src/main.rs:381`) but both misdescribe physical keys (`:629-636`). Doc inherits code flaw; see GUI-03. | P3 |
| D7 | Depview mockup header examples (`grouped overview: ...`, `focus: TANK.SHP (3 groups) - f unfocus...`, `docs/UX_UI.md:400`, `:429`) | Status-string construction sites not located this pass — unverified, not asserted wrong. | unverified |
| D8 | AGENTS.md contract (`AGENTS.md:195`) says `s` screenshot "skip if no imaging dep" | Code uses `x` export (`crates/depgui/src/main.rs:1301-1304`, `:895-896`). UX_UI matches code; AGENTS.md diverged. Contract drift, not UX drift. | P3 |

## Recommendations summary (sorted by priority)

| ID | Sev | Recommendation | Effort | Impact |
|---|---|---|---|---|
| CLI-01 | P1 | `cncdepview` headless: exit 1 on failure/miss | S | High |
| CLI-02 | P1 | `cncdepview --help`; validate flag values; unknown-flag errors | S | High |
| CLI-03 | P1 | Strict flag/extra-arg validation in both CLIs | M | High |
| GUI-01 | P1 | PROPOSED `cncviewer` mouse support | M | High |
| DEP-01 | P1 | On-screen legend in `cncdepview` | S-M | High |
| DEP-02 | P1 | Search: repeat Enter, match feedback, no forced focus | S-M | High |
| CLI-04 | P2 | Unify exit codes 0/1/2; usage errors to stderr | M | Med-High |
| CLI-06 | P2 | Help: defaults, examples, subcommand `--help` | S-M | Med-High |
| CLI-07 | P2 | PROPOSED `--json` for inspect/list/info/stats/query | M-L | High |
| CLI-09 | P2 | `shp render` grayscale note to stderr | S | Medium |
| GUI-02 | P2 | PROPOSED `cncviewer` list search/filter | M | Med-High |
| GUI-03 | P2 | Fix footer key descriptions (both GUIs, DEP-03) | S | Medium |
| GUI-04 | P2 | Unique save/export filenames | S | Medium |
| GUI-05 | P2 | Font scaling option; text warning prefix | M | Medium |
| DEP-04 | P2 | PROPOSED reverse filter cycle + node-kind filter | S-M | Medium |
| DEP-05 | P2 | Hover tooltip full label; longer truncation | M | Med-High |
| DEP-06 | P2 | Measure/fix colour contrast; non-colour edge encoding | M | Medium |
| DEP-07 | P2 | Esc: clear first, quit second; remove dead branch | S | Medium |
| DEP-08 | P2 | Case-insensitive letter bindings | S | Low-Med |
| CLI-05 | P2 | Standardise error prefix/phrasing templates | S | Medium |
| CLI-08 | P2 | `inspect` unknown format exits 1 | S | Medium |
| CLI-10 | P3 | Progress output for decode/scan | M | Medium |
| GUI-06 | P3 | Truncate status line; narrow-window layout | S-M | Low-Med |
| GUI-07 | P3 | Zero-asset status message | S | Low |
| DEP-09 | P3 | Empty-graph / failed-drop in-window status | S | Low-Med |
| DEP-10 | P3 | PROPOSED collapsible preview panel | S-M | Low-Med |
| DEP-11 | P3 | `q` exits via event loop, not `process::exit` | S | Low |
| D1-D8 | P2-P3 | Fix UX_UI drift items above | S | Medium |

Counts: P0 0, P1 6, P2 16, P3 6 (28 findings CLI-01…DEP-11; drift D1–D8
counted separately).

## Top 5 quick wins

1. CLI-09 — one `eprintln!` so `shp render` warns on grayscale fallback. (S)
2. CLI-01+CLI-02 — `cncdepview` `--help` + non-zero headless exits. (S)
3. DEP-01 — draw the legend that already exists as colours in code. (S-M)
4. GUI-03+DEP-03 — correct/complete both footers from actual handlers. (S)
5. CLI-08+GUI-07 — honest empty/unknown states (`inspect` exit 1,
   zero-asset status). (S)

## Top 5 strategic bets

1. CLI-07 PROPOSED — `--json` everywhere: one machine-readable schema per
   command ends prose-parsing by scripts. (M-L)
2. CLI-03+CLI-04 — unified strict parsing + exit-code convention across all
   four binaries; biggest long-term consistency win. (M)
3. DEP-02+DEP-05 PROPOSED — depview navigation overhaul: repeatable search
   with counts, hover tooltips, kind filter. (M)
4. GUI-01+GUI-02 PROPOSED — viewer mouse + list search: makes `cncviewer`
   usable on real MIX archives, not just demos. (M-L)
5. GUI-05+DEP-06 — accessibility pass: font scaling, measured contrast,
   non-colour encodings for kind/edge/warning. (M)

## Non-goals / risks

- Non-goal: unifying the four binaries into one CLI or adopting clap —
  AGENTS.md freezes hand-rolled parsing (`AGENTS.md:112`, `:182`); all
  recommendations above work within that constraint.
- Non-goal: pixel-perfect GUI redesign. Findings target correctness of
  feedback (exits, legends, footers, search), not visual restyle.
- Risk: CLI-04/CLI-07 change exit codes and add output modes — downstream
  scripts may depend on current (buggy) exit-0 behaviour; needs changelog
  note if adopted.
- Risk: DEP-06 contrast claims are inference from hex values, not measured;
  fix effort should start with measurement.
- Unverified: GUI rendering at runtime (no GUI opened this pass — key
  handlers and draw code read statically); `cncdepview` status-string
  formats in mockups (D7); log-flush behaviour on `q` (DEP-11); scan/decode
  durations on real installs (CLI-10).

## Verification

Commands run (bounded, help/error paths only):

- `wc -L docs/UX_UI.md` → `120`; awk length check → 0 lines >120.
- `grep` over `crates/{cli,depcli,depgui,gui}/Cargo.toml` → four `[[bin]]`
  names as inventoried.
- `cargo run -q -p cnc-asset-tools -- --help` → usage, exit 0.
- `cargo run -q -p cnc-dep-tools -- --help` → usage, exit 0.
- `cargo run -q -p cnc-asset-viewer -- --help` → 2-line usage, exit 0;
  `-- a b` → `unexpected argument: b`, exit 2.
- `cargo run -q -p cnc-dep-viewer -- --audit` → usage to stderr, exit 0.
- `cargo run -q -p cnc-dep-viewer -- --render out.png` → usage, exit 0.
- `cargo run -q -p cnc-dep-viewer -- /nonexistent.json --render out.png`
  → os error 2 on stderr, exit 0.
- `cargo run -q -p cnc-asset-tools -- discover --bogus` → normal output,
  exit 0.
- `cargo run -q -p cnc-asset-tools -- mix --help` →
  `unknown mix subcommand '--help'`, exit 1.

Not run: no GUI opened (no display interaction); no full test suite;
no real game assets (per AGENTS.md synthetic-only rule). Compiler warnings
emitted during `cargo run` builds are pre-existing and out of scope.
