# Project audit — cnc-asset-tools (Lane B)

<verdict>
COMMENT — no P0. Four P1 defects confirmed (two parser panics, broken install
discovery, one JSON-input DoS loop). Workspace builds and all 116 unit tests
pass, but several AGENTS.md frozen specs diverge from implementations and the
real-file verification claims in README.md cannot be reproduced from this repo.
</verdict>

<summary>
Scope: whole workspace (12 crates, ~12,400 lines under `crates/*/src`), manifests,
`AGENTS.md` wave-1/wave-2 contracts, tests, error handling, security of untrusted
file parsing, performance hotspots, dead code/duplication, docs, dependency and
git hygiene. Method: source inspection of every library crate and both CLIs,
targeted probes with crafted files against the built `cncassets` binary, and
bounded `cargo test` / `cargo check` runs (exact commands in Verification).
No code was changed. GUI crates were audited by source inspection plus their
unit tests only; no display was available to drive winit.
</summary>

## Contract matrix (AGENTS.md frozen API vs code)

| Crate | Contract item | Status | Evidence |
|---|---|---|---|
| cnc-imaging | `Image::{new,from_rgba,from_indices,pixel,set_pixel,save}`, `load_image`, `parse_pal`, `read_pal`, `pcx::decode`, `tga::read`, `ImageError` | Implemented, with safety gaps (F5) | `crates/imaging/src/lib.rs:16-105`; PCX/TGA/BMP in `pcx.rs`, `tga.rs`, `bmp.rs`. `parse_pal` tolerates short input by zero-padding (`lib.rs:118-128`) instead of erroring — contract says "raw 768-byte; tolerate trailing", short-input behaviour unspecified. |
| cnc-shp | TD/RA decode, LCW frames, remap bit `0x0100`, `render` remap-aware | **Diverged** | Implementation uses a different 14-byte TD header + 8-byte entry table (`crates/shp/src/lib.rs:1-20,64-95`); `ShapeFrame.remap` is always `None` (`lib.rs:44-49,185-190`). AGENTS.md itself hedged ("validate against file sizes"), and README.md claims 265 real TD shapes decode — but no real fixture exists in-repo to confirm either spec. |
| cnc-mix | `open/entries/read/find_name/read_by_name/create/crc_name/discover_install/mixes_in`, encrypted → `MixError::Encrypted` | Implemented and extended; one stale doc comment | Native classic + newer parser and RSA/Blowfish decryption (`crates/mix/src/lib.rs:100-330`). `open()` doc (`lib.rs:94-99`) still says encrypted indexes return `Encrypted`, contradicting `decrypt_newer` (`lib.rs:260-330`). `discover_install` VDF path broken (F3). |
| cnc-aud | Header `u16 format-tag/...`, codecs 0/1/2/3/99, `ima::decode_blocks` with 4-byte block headers | **Diverged** | Implemented header is `u16 sample_rate, i32 data_size, i32 output_size, u8 flags, u8 codec` with chunk magic `0xDEAF` (`crates/aud/src/lib.rs:1-20,52-70`); codecs 0/1/99 only, 2/3-bit variants folded into codec 1 (`lib.rs:118-160`). `ima::decode_blocks` ignores `block_align` and block headers entirely (`lib.rs:285-295`). README.md claims sample-identical decode vs ffmpeg on a real `AUD.MIX` entry — unverifiable in-repo (F13). |
| cnc-vqa | VQA v1/v2 `FINF/PALT/VPTZ/VQFL/CBPZ`, WSA XOR chain, fps default 15 | Implemented, extended | Handles `CPL0/CPLZ/CBF0/CBFZ/CBP0/CBPZ/VPTR/VPRZ/VQFR/VQFL/SND0-2` (`crates/vqa/src/lib.rs:1-25,340-410`); WSA fps hardcoded 15.0 (`lib.rs:660-670`). Extra field `Animation::frame_palettes` beyond frozen struct (`lib.rs:59-75`) — additive, callers in-tree updated. |
| cncassets CLI | All commands in AGENTS.md CLI contract, exit 1 on error | Implemented, plus undocumented extras | `crates/cli/src/main.rs:44-75` usage matches contract; adds `tileset`/`fnt` sniff kinds (`main.rs:165-180,380-395`) not in contract. `mix create` uses file stems per contract (`main.rs:575-590`). Sniff MIX size check wrong (F8). |
| cnc-deps | `Graph/Node/Edge/GraphStats/ScanOptions` (defaults true/100000/true), `scan_root`, JSON/DOT/Mermaid/tree, `detect_kind`, nested MIX depth 3, dedupe by name+size | Implemented | `crates/deps/src/lib.rs:45-200`, `options.rs:15-18` (defaults match), `scan.rs:14-80` (depth cap `MAX_MIX_DEPTH=3` at `scan.rs:12`), `export.rs`. `detect_kind` name-extension branch is dead in the scan path because scan passes `""` (`scan.rs:128,180`). |
| cncdeps CLI | `scan/stats/query/tree/dot/mermaid`, exit 1 on error | Implemented; exit-code divergence | `crates/depcli/src/main.rs:28-55`; no-args returns exit 2 (`main.rs:35-38`) vs contract "Exit 1 on error". `--deps` flag is a no-op in the parse loop and re-derived by rescanning args (`main.rs:205-215`). |
| cncdepview GUI | winit 0.30 + softbuffer 0.4, pan/zoom/select, `f/t/g/k//q`, header + legend | Implemented and extended | `crates/depgui/src/main.rs` (2,108 lines) plus `preview.rs` playback not in contract. Unverified interactively (no display in audit env). |
| cnc-lcw-decode | Not in AGENTS.md | Undocumented addition | `crates/lcw/src/lib.rs` — bounds-checked LCW, referenced by shp/vqa. Sound code; absence from contracts is a docs gap (F16). |
| cnc-tileset | Not in AGENTS.md | Undocumented addition | `crates/tileset/src/lib.rs` — TD/RA tileset decode/render, used by cli/deps/gui/depgui. Only 2 tests (F12). |
| cncviewer GUI | Not in AGENTS.md wave 2 (only cncdepview specified) | Undocumented addition | `crates/gui/` (main/content/render/font). No frozen contract to audit against. |

## Findings

### P1 — fix before trusting tools on untrusted files

- F1. `crates/imaging/src/bmp.rs:11-29` — BMP reader panics on short files [P1]
  - Evidence: length checks stop at 18 bytes (`bmp.rs:11,15`), then DIB fields are read at `dib+4..dib+15` = bytes 18..29 (`bmp.rs:23-37`) with no `len >= 30` check. Probe: 18-byte `BM` file → `thread 'main' panicked at crates/imaging/src/bmp.rs:23:9: index out of bounds: the len is 18 but the index is 18`, exit 101.
  - Expected: `Err(ImageError::Truncated)` for any file shorter than the fields read.
  - Recommendation: require `bytes.len() >= 14 + 16` (or use `get()`-based reads) before indexing; add malformed-input tests. Effort S. Impact: removes a crash on any truncated `.bmp` fed to `cncassets img info/convert`, `cncviewer`, or `cncdepview` preview.

- F2. `crates/imaging/src/pcx.rs:101-102` — PCX reader panics when `bytes_per_line < width` [P1]
  - Evidence: 8-bit paths index `planes[0][x]` / `planes[1][x]` / `planes[2][x]` directly (`pcx.rs:101-102`) while 1-bit paths use `.get()` (`pcx.rs:104,111`). Probe: PCX header with width=100, `bytes_per_line=1` → panic at `pcx.rs:101:54`, exit 101.
  - Expected: `Err(ImageError::Truncated)` or zero-fill, matching the 1-bit paths.
  - Recommendation: validate `bytes_per_line` against width/planes up front, or use `.get().copied().unwrap_or(0)` uniformly. Effort S. Impact: same crash class as F1, reachable via `inspect`/`img convert`/GUI preview of a crafted PCX.

- F3. `crates/mix/src/lib.rs:390-421` — `discover_install()` VDF fallback never finds an install [P1]
  - Evidence: the loop does `let (key, val) = split_vdf_pair(trimmed)?;` (`lib.rs:406`). `?` on `Option` inside a function returning `Option` returns `None` from the whole function on the first non-pair line. A real `libraryfolders.vdf` begins with `"libraryfolders"` / `{` lines, for which `split_vdf_pair` (`lib.rs:424-432`) returns `None`. Probe: fake `$HOME` with a well-formed VDF pointing at a library containing `CnCRemastered/` → `cncassets discover` prints "no C&C Remastered install found". Only the `CNC_STEAM_DATA` env path works; the sole test covers just that (`lib.rs:631-638`).
  - Expected: skip non-pair lines (`continue`), return the first library whose `CnCRemastered` subtree exists.
  - Recommendation: replace `?` with `let Some(...) = ... else { continue }`; add a synthetic-VDF unit test (temp `$HOME` is awkward — factor the VDF scan into a `&str` helper). Effort S. Impact: `discover`, and every workflow that relies on auto-discovery without the env var, is currently broken.

- F4. `crates/deps/src/export.rs:59-77` — `from_json` pads nodes up to attacker-controlled id [P1]
  - Evidence: `while g.nodes.len() <= n.id as usize { g.nodes.push(...) }` (`export.rs:59`). A graph JSON with one node `id: 4000000000` loops ~4e9 times allocating nodes before any edge validation — hang/OOM in `cncdeps stats/query/tree/dot/mermaid` and in `cncdepview` when opening a graph file.
  - Expected: reject ids that are not a dense `0..n` range (or cap padding), returning `DepError::BadGraph`.
  - Recommendation: validate `n.id < some bound derived from node count` (e.g. ids must be `< nodes.len()` after sorting, or simply require sequential ids as `to_json` emits). Effort S. Impact: closes a trivial DoS on a file format the tools explicitly invite users to share (`--out graph.json`).

### P2 — correctness, safety, or maintainability risks

- F5. `crates/imaging/src/lib.rs:18-80` — `Image` constructors overflow/panic on hostile dimensions [P2]
  - Evidence: `(width * height * 4) as usize` in u32 arithmetic (`lib.rs:21,28,47`) panics on overflow in debug and wraps in release; `from_indices` writes `rgba[idx]` per input index with no length check (`lib.rs:47-66`) — more indices than `w*h` panics, fewer silently zero-pads; `pixel`/`set_pixel` index unchecked (`lib.rs:68-80`). PCX/TGA/BMP readers allocate `w*h*4` from header fields with no pixel cap (`pcx.rs:56`, `tga.rs:110`, `bmp.rs:40`), unlike SHP/VQA's 16M-pixel cap (`crates/shp/src/lib.rs:105`, `crates/vqa/src/lib.rs:133,602`). A 65535×65535 TGA header attempts a ~17 GB allocation.
  - Expected: checked multiplication + a documented max-pixel bound returning `ImageError::Unsupported`, consistent with shp/vqa.
  - Recommendation: one `checked_mul` helper + cap in imaging; make `from_indices` truncate/error on length mismatch. Effort M. Impact: prevents aborts/OOM from 30-byte crafted headers in every frontend.

- F6. `crates/shp/src/lib.rs:110-190`, `crates/vqa/src/lib.rs:340-410,640-670` — total decoded size unbounded across frames [P2]
  - Evidence: per-frame pixels capped at 16M, but frame count is only bounded by file size and every frame is fully materialized (`out_frames` in shp; `frames.push` in vqa; WSA clones the whole buffer per frame, `vqa/src/lib.rs:654`). LCW expansion means a small file can expand to many 16M frames.
  - Expected: a total-pixel or total-bytes budget across the animation, named `Unsupported` error beyond it.
  - Recommendation: accumulate `frames * pixels` and reject above a documented ceiling (e.g. 256M pixels). Effort S. Impact: bounds memory on crafted SHP/WSA/VQA in CLI and both GUIs.

- F7. `crates/cli/src/main.rs:558` — `mix extract --name` path traversal and silent overwrite [P2]
  - Evidence: output path is `Path::new(outdir).join(&out_name)` where `out_name` is the raw `--name` value (`main.rs:544-558`). A name like `../../x` or an absolute path escapes `outdir` (`Path::join` with an absolute component replaces the base). The name must CRC-match an entry, so exploitation needs a crafted archive plus a scripted/user-supplied `--name`, but nothing sanitizes it; existing files are also overwritten without warning.
  - Expected: only the final file-name component is used; writes stay inside `outdir`.
  - Recommendation: reduce `--name` to `Path::file_name`, reject empty/`..` components, consider refusing to overwrite. Effort S. Impact: defense-in-depth for the one write path driven by archive-adjacent strings.

- F8. `crates/cli/src/main.rs:240-250` — CLI MIX sniff uses wrong size convention [P2]
  - Evidence: classic check requires `size == bytes.len()` (`main.rs:240`) and newer check requires `le_u32(6) == bytes.len()` (`main.rs:247`), but `cnc_mix::create` writes the data-section size (`crates/mix/src/lib.rs:354`) and `MixArchive::from_bytes` validates `len == index_end + declared` (`lib.rs:130,145`). The deps detector gets it right (`crates/deps/src/lib.rs:340-360`). Probe: archive created by `cncassets mix create`, renamed to `.bin` → `inspect` reports "unknown format"; with a `.mix` extension the extension hint masks the bug. The unit test encodes the wrong convention (`main.rs:900-905` sets total = file length).
  - Expected: sniff agrees with `MixArchive::open` for classic and newer headers.
  - Recommendation: mirror the deps/mix formulas in `sniff`; fix the test fixture. Effort S. Impact: `inspect` misclassifies extensionless/renamed MIX files — the exact case `inspect` exists for.

- F9. `crates/deps/src/scan.rs:86-110` — `collect_mixes` follows symlinked directories with no cycle guard [P2]
  - Evidence: recursion pushes every `p.is_dir()` (`scan.rs:95`) — `is_dir` follows symlinks — and recurses without a visited set. A symlink loop under the scan root recurses until stack overflow. Nested-MIX recursion is depth-capped (`scan.rs:12`), directory recursion is not.
  - Expected: canonicalize visited directories or skip symlinked dirs.
  - Recommendation: track `HashSet<PathBuf>` of canonicalized dirs. Effort S. Impact: `cncdeps scan` on a real install tree (which may contain symlinks) cannot hang/crash this way.

- F10. `crates/mix/Cargo.toml:11-13`, `crates/shp/Cargo.toml:11`, `crates/cli/Cargo.toml:16` — non-vendored sibling path dependencies [P2]
  - Evidence: `cnc_crc`, `cnc_pkstraw`, `cnc_blwstraw`, `cnc_palette` resolve to `../../../CnCRemasteredRustMigration/rust/...`. A fresh clone of this repo alone does not build. README.md "Prerequisites" documents this, which mitigates but does not remove the fragility (no version pinning; sibling API drift breaks this repo silently). `cnc_palette` is additionally unused by cnc-shp (compiler warning, see F15).
  - Expected: either vendored path deps inside the repo or a pinned git dependency.
  - Recommendation: vendor the four small crates (crc/pkstraw/blwstraw/palette) or document a `cargo` patch workflow; at minimum drop the unused `cnc_palette` dep from shp. Effort M. Impact: standalone buildability and reproducible CI.

- F11. Format detection and palette/font helpers duplicated across four frontends [P2]
  - Evidence: sniff logic exists in `crates/cli/src/main.rs:190-300` (`sniff`), `crates/deps/src/lib.rs:330-470` (`detect_kind` + `shp_layout_plausible`), `crates/gui/src/content.rs:149-210` (`detect_kind`/`looks_like_wsa`), and implicitly in `crates/depgui/src/preview.rs:837-920` (try-each-decoder chain). F8 is a direct consequence: the copies already disagree. Grayscale ramp is reimplemented in `cli/main.rs:127`, `gui/content.rs:264`, `depgui/main.rs:785`. Two different 8×8 font tables with different bit orders live in `gui/src/font.rs` and `depgui/src/font.rs`.
  - Expected: one shared `detect_kind(bytes, hint)` in a library crate (deps already has the most complete version).
  - Recommendation: promote deps' detector (fixed per F8) into `cnc-deps` public API or a small `cnc-sniff` module; delete the copies; share `grayscale_palette` from imaging. Effort M. Impact: every future format fix lands once instead of four times (or zero times, as in F8).

- F12. Test coverage gaps on exactly the risky surfaces [P2]
  - Evidence: 116 tests total, all passing (Verification). But: `cnc-dep-tools` (depcli) has 0 tests; `cnc-tileset` has 2; imaging's bmp/pcx/tga modules have no malformed-input tests (the F1/F2 panics shipped); `discover_install` VDF path untested (F3); no test feeds truncated headers to any decoder except shp/vqa smoke (`crates/vqa/tests/mod.rs:110-117`, `crates/shp/src/lib.rs:430-440`). No fuzzing or property tests anywhere; no CI config in repo.
  - Expected: per AGENTS.md "every crate ships unit tests with synthetic fixtures" — true for library crates, but fixtures cover happy paths almost exclusively.
  - Recommendation: add a malformed-input corpus test per decoder (truncated at every header boundary), a synthetic-VDF test for F3, and depcli smoke tests over a synthetic graph JSON. Effort M. Impact: converts the F1/F2/F3 class from "found by audit" to "found by CI".

- F13. AGENTS.md frozen specs for SHP/AUD/VQA-IMA diverge from implementations; README real-file claims unverifiable in-repo [P2]
  - Evidence: contract matrix above. README.md asserts verification against a 25 GB install, ffmpeg sample-identity for AUD/VQA, and 4031/4384 decode coverage (`docs/audit.txt` is a captured log, not a reproducible test). AGENTS.md forbids game assets in-repo, so these claims rest on evidence outside the repo. Where AGENTS.md and code disagree (SHP header layout, AUD header/codecs, IMA block headers), a future contributor cannot tell which is authoritative.
  - Expected: AGENTS.md updated to the implemented specs (with the external verification noted as such), or code corrected to contract.
  - Recommendation: reconcile AGENTS.md with `lib.rs` doc comments crate by crate; mark external-verification claims `[external, not reproducible here]`. Effort S. Impact: stops contract drift from silently re-breaking callers written against AGENTS.md.

### P3 — hygiene, performance, polish

- F14. `crates/deps/src/lib.rs:141-200`, `crates/deps/src/scan.rs:239` — quadratic graph walks and double archive reads [P3]
  - Evidence: `neighbors()` scans all edges per call (`lib.rs:141-155`); `subgraph` calls it per frontier node (`lib.rs:177`) and depcli's BFS does the same (`crates/depcli/src/main.rs:274`) → O(N·E). `derive_ini_references` re-opens every archive from disk (`scan.rs:239`) after `scan_archive_entries` already read it whole via `MixArchive::open` (`crates/mix/src/lib.rs:102`, `std::fs::read`).
  - Recommendation: build an adjacency index once per query/scan; pass entry bytes through instead of re-opening. Effort M. Impact: scan/query latency on full-install graphs (README cites 16k nodes / 14k edges; neighbors scans are already ~10^8 ops there).

- F15. Dead code and unused dependencies [P3]
  - Evidence (compiler warnings on `cargo check --workspace`): `write_raw_audio_wav` + `VQA_AUDIO_HZ` never used (`crates/cli/src/main.rs:712,710` — the stale comment at `main.rs:14-16` claiming a hardcoded 22050 Hz is also wrong; `decode_vqa_to_dir` uses the real rate at `main.rs:770`); `cnc_palette` unused dependency in cnc-shp (`crates/shp/Cargo.toml:11`); `MAX_VECTORS` kept alive by `const _: usize = MAX_VECTORS;` (`crates/vqa/src/lib.rs:29,752`); `palette_or_ramp` is a trivial getter (`vqa/src/lib.rs:180`); unused `AudioTrack::new`/`is_playing` (`crates/depgui/src/preview.rs:70,251`); tracked leftover example `crates/deps/examples/probe.rs`.
  - Recommendation: delete the dead items and the unused dep; remove or justify `probe.rs`. Effort S. Impact: warning-free build is a usable regression signal; currently 20+ warnings mask real ones.

- F16. Manifest and lockfile hygiene [P3]
  - Evidence: `Cargo.lock` is gitignored (commit `dd99c6f`) so builds are not reproducible; `[workspace.package] rust-version` is unused because imaging/mix/shp pin their own `version`/`edition` instead of `workspace = true` (`crates/imaging/Cargo.toml:3-5` etc.), producing the "unused field rust-version" warning; `cncdepview.log` sits in the repo root (gitignored, untracked — verified not in `git ls-files`); `docs/` mixes screenshots, `audit.txt`, and `UX_UI.md` (untracked) at one level.
  - Recommendation: commit `Cargo.lock` for a binary-producing workspace; normalize manifests to workspace inheritance. Effort S.

- F17. `crates/mix/src/lib.rs:339-365,205-220` — silent truncation and duplicate-id inconsistency in MIX write/read [P3]
  - Evidence: `create` casts sizes/offsets to u32 without checking totals (`lib.rs:354,360-362`) — >4 GB of entries wraps offsets silently; duplicate names produce duplicate ids. `parse_index` inserts into a `BTreeMap` (last wins, `lib.rs:214`) while `entry_cache` keeps every row, so `entries()` and `read()` disagree on duplicates. `create`'s doc says "u32 total file size" (`lib.rs:335`) but writes data-section size (`lib.rs:354`) — the same confusion behind F8.
  - Recommendation: checked sums with `InvalidInput` errors; reject or dedupe duplicate ids in `create`; fix the doc comment. Effort S.

- F18. Exit-code and argument-parsing inconsistencies [P3]
  - Evidence: depcli returns 2 for no args (`crates/depcli/src/main.rs:35-38`) vs AGENTS.md "Exit 1 on error"; `cncassets` with no args prints usage to stderr as an error (`crates/cli/src/main.rs:44`); depcli `stats` ignores extra args (`main.rs:165-180`); cli `--frame` without a value falls through as a positional (`main.rs:620-640`).
  - Recommendation: unify on exit 1 + usage-to-stderr for CLI misuse in both tools; validate trailing args. Effort S. (User-facing wording belongs to Lane A; this finding is only the contract/exit-code surface.)

- F19. Positive security posture (no finding) [P3]
  - Evidence: zero `unsafe` blocks in the workspace (`grep -rn unsafe crates` empty); LCW decoder is fully bounds-checked (`crates/lcw/src/lib.rs:37-116`); SHP/VQA/WSA decoders check offsets against file length before slicing (e.g. `crates/shp/src/lib.rs:85-95`, `crates/vqa/src/lib.rs:460-480`); MIX decryption path rejects short cipher tails before calling the transpiled BlowStraw (`crates/mix/src/lib.rs:275-285`). The remaining panic surface is concentrated in imaging (F1/F2/F5) and the JSON loader (F4).

## Recommendations table (sorted by priority)

| # | Finding | Priority | Effort | Impact |
|---|---|---|---|---|
| R1 | F1 BMP short-file panic | P1 | S | Crash fix on untrusted input |
| R2 | F2 PCX `bytes_per_line` panic | P1 | S | Crash fix on untrusted input |
| R3 | F3 VDF discovery `?` bug | P1 | S | Restores `discover` without env var |
| R4 | F4 `from_json` id padding DoS | P1 | S | Closes hang/OOM on shared graph files |
| R5 | F5 imaging allocation caps + checked arithmetic | P2 | M | Bounds memory/aborts for all image paths |
| R6 | F6 total-frame memory budget (shp/vqa/wsa) | P2 | S | Bounds animation decode memory |
| R7 | F8 CLI MIX sniff size convention | P2 | S | `inspect` correct on extensionless MIX |
| R8 | F7 extract `--name` sanitization | P2 | S | Write-path containment |
| R9 | F9 scan symlink-cycle guard | P2 | S | `cncdeps scan` robustness |
| R10 | F12 malformed-input test corpus + depcli/tileset tests | P2 | M | Prevents F1–F4 regressions |
| R11 | F11 single shared format detector | P2 | M | Kills the drift class behind F8 |
| R12 | F13 reconcile AGENTS.md with implemented specs | P2 | S | Contract trustworthiness |
| R13 | F10 vendor sibling crates / drop unused dep | P2 | M | Standalone reproducible build |
| R14 | F14 adjacency index + single-pass scan | P3 | M | Full-install scan/query latency |
| R15 | F15 delete dead code/unused dep | P3 | S | Warning-free build signal |
| R16 | F17 MIX create overflow/duplicate checks | P3 | S | Writer correctness |
| R17 | F16 commit Cargo.lock, normalize manifests | P3 | S | Reproducible builds |
| R18 | F18 unify exit codes/arg validation | P3 | S | Contract compliance |

## Top 5 quick wins

1. R3 — one-word fix (`?` → `continue`) restores install discovery; add the synthetic-VDF test.
2. R1+R2 — length/`bytes_per_line` guards in bmp/pcx; both are <5-line changes with probe files already identified.
3. R4 — reject non-dense node ids in `from_json` before padding.
4. R7 — copy the deps detector's MIX size formulas into CLI `sniff`; fix its test fixture.
5. R15 — delete `write_raw_audio_wav`, `VQA_AUDIO_HZ`, the `const _` hack, unused `cnc_palette` dep, and `examples/probe.rs`; build goes warning-quiet.

## Top 5 strategic bets

1. R11 — one shared detector/palette/font home (promote from deps) so four frontends stop drifting.
2. R10 — malformed-input corpus per decoder (truncate-at-every-boundary) run in CI; this repo's whole input surface is untrusted game files.
3. R13 — vendor `cnc_crc`/`cnc_pkstraw`/`cnc_blwstraw`/`cnc_palette` so the workspace builds standalone and sibling drift becomes a deliberate bump.
4. R5+R6 — a single allocation-budget policy (max pixels per image, max pixels per animation) enforced in imaging/shp/vqa, replacing ad-hoc caps.
5. R12 — treat AGENTS.md as a living contract: regenerate the frozen-API sections from the implemented `lib.rs` docs each release, with external real-file verification explicitly marked non-reproducible.

## Non-goals and risks

- Non-goal: re-verifying decoders against real game assets. AGENTS.md forbids game assets in-repo; README.md's real-install claims (ffmpeg sample-identity, 91.9% audit coverage) are therefore `[external — unverified by this audit]`.
- Non-goal: auditing the sibling `CnCRemasteredRustMigration` crates (`cnc_pkstraw`, `cnc_blwstraw`, `cnc_crc`, `cnc_palette`). MIX decryption correctness/safety depends on them; only the call-site guards in `crates/mix/src/lib.rs:260-330` were reviewed.
- Non-goal: GUI interaction quality (Lane A). `cncviewer`/`cncdepview` were checked for compile + unit tests + code-level panic surfaces only.
- Risk: F5/F6 memory bounds are guesses until measured against the largest real assets (full-install VQA/SHP); caps must be set above real maxima or legitimate files will start failing.
- Risk: fixing F8's sniff changes `inspect` output for files the old test enshrined; downstream scripts may parse the old (wrong) classification.

<verification>
- Performed: `cargo test -p cnc-lcw-decode -p cnc-aud -p cnc-imaging -p cnc-vqa -p cnc-mix -p cnc-shp -p cnc-tileset -p cnc-deps -p cnc-asset-tools -p cnc-dep-tools`
- Result: passed — 68 tests (aud 7, cli 7, depcli 0, deps 15, imaging 11, lcw 6, mix 11, shp 5, tileset 2, vqa 4), 0 failed.
- Performed: `cargo test -p cnc-asset-viewer -p cnc-dep-viewer`
- Result: passed — 48 tests (viewer 32, depview 16), 0 failed. Total workspace: 116 tests, all green.
- Performed: `cargo check --workspace`
- Result: passed (Finished dev profile) with warnings catalogued in F15/F16 (unused dep `cnc_palette`, dead `write_raw_audio_wav`/`VQA_AUDIO_HZ`, unused `rust-version`, ~20 dead-code/unused-import warnings across the two GUIs).
- Performed: crafted-file probes against `./target/debug/cncassets`
  - 18-byte BMP → panic at `crates/imaging/src/bmp.rs:23`, exit 101 (F1 confirmed).
  - PCX width=100/`bytes_per_line=1` → panic at `crates/imaging/src/pcx.rs:101`, exit 101 (F2 confirmed).
  - Synthetic `$HOME` VDF + existing `CnCRemastered/` → "no C&C Remastered install found" (F3 confirmed).
  - Own-created MIX renamed `.bin` → `inspect` = "unknown format" (F8 confirmed).
  - VQA height=5/vec_h=4 probe → clean `Truncated` error, exit 1 (geometry-panic suspicion NOT reproduced; see Uncertainty).
- Performed: `grep -rn unsafe crates` (empty), test/panic/TODO counts per file, `git log --oneline -15`, `git status` (only `docs/UX_UI.md` untracked, Lane A), `git ls-files` (log file untracked).
</verification>

<uncertainty>
- SHP/AUD/VQA/WSA/MIX-encrypted correctness against real Remastered assets: unverified. No real fixtures exist in-repo (by AGENTS.md design); README.md claims external verification that this audit cannot reproduce. F13 records the resulting contract ambiguity rather than asserting either spec wrong.
- VQA `render_frame` geometry: source inspection shows no explicit `width % 4` / `height % vec_h` validation (`crates/vqa/src/lib.rs:285-330`), but the crafted height=5 probe returned `Truncated` instead of panicking because `decode_buffer.get()` fails first. A panic path may exist for other geometries (e.g. solid-color branch writes `frame[off+col]` unchecked at `vqa/src/lib.rs:300-310`); not reproduced — treat as suspicion, missing evidence is a geometry that reaches the write with a short frame buffer.
- F4 DoS loop: confirmed by inspection (`export.rs:59`); not executed with a huge id to avoid OOM-ing the audit machine. A bounded reproduction (id ≈ 10^7 under `timeout`) would quantify it.
- F9 symlink cycle: confirmed by inspection (`scan.rs:95` follows `is_dir`); not executed.
- GUI runtime behaviour (winit event loops, playback, screenshot flows): unverified — no display in audit environment; only compilation and unit tests were exercised.
- Sibling-repo crates (`cnc_pkstraw`/`cnc_blwstraw`/`cnc_crc`/`cnc_palette`): present at `../CnCRemasteredRustMigration/rust/` on this machine (builds pass), but their internals were out of scope.
- Performance findings (F14) are asymptotic (code inspection), not measured; no benchmark was run.
</uncertainty>
