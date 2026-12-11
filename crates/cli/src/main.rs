//! `cncassets` — CLI for C&C Remastered asset archives and formats.
//!
//! Hand-rolled argument parsing (no clap). Commands follow the AGENTS.md CLI
//! contract; see `usage()` for the full listing. Exit codes: 0 success,
//! 1 runtime error, 2 usage error (usage errors on stderr).
//! Error prefix: `cncassets: {msg}` on stderr (one prefix for this binary).
//!
//! Sibling crates called per their frozen APIs: `cnc-mix`, `cnc-shp`,
//! `cnc-aud`, `cnc-vqa`, `cnc-imaging`, `cnc-map`, `cnc-meg`.
//!
//! Note on palettes: `shp render` and `vqa/wsa decode` need a 256-colour
//! palette. `--palette <file>` reads one (raw 768 bytes via `cnc_imaging`);
//! if the file embeds its own palette that wins. With neither, a grayscale
//! ramp (index i -> RGB (i,i,i)) is used — documented fallback, not a
//! faithful colour match. VQA audio is written at the file's real sample
//! rate and channel count, as exposed by the VQA decoder.

use cnc_imaging as imaging;
use cnc_map as cmap;
use cnc_meg as meg;
use cnc_mix as mix;
use cnc_shp as shp;
use std::path::Path;
use std::process::ExitCode;

/// Error with exit code: 1 runtime, 2 usage. Empty msg = silent (message
/// already printed by the command, e.g. inspect unknown format).
#[derive(Debug)]
struct CliError {
    msg: String,
    code: u8,
}

impl CliError {
    fn usage(msg: impl Into<String>) -> Self {
        Self {
            msg: msg.into(),
            code: 2,
        }
    }
    fn runtime(msg: impl Into<String>) -> Self {
        Self {
            msg: msg.into(),
            code: 1,
        }
    }
    fn silent_runtime() -> Self {
        Self {
            msg: String::new(),
            code: 1,
        }
    }
}

impl From<String> for CliError {
    fn from(msg: String) -> Self {
        Self::runtime(msg)
    }
}

impl From<&str> for CliError {
    fn from(msg: &str) -> Self {
        Self::runtime(msg)
    }
}

type CliResult<T> = Result<T, CliError>;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            if !e.msg.is_empty() {
                eprintln!("cncassets: {}", e.msg);
            }
            ExitCode::from(e.code)
        }
    }
}

fn run(args: &[String]) -> CliResult<()> {
    let Some(cmd) = args.first() else {
        return Err(CliError::usage(usage()));
    };
    let rest = &args[1..];
    // Hidden top-level flags: shell completions and man page.
    if cmd == "--completions" {
        let Some(shell) = rest.first() else {
            return Err(CliError::usage(
                "--completions needs a shell (bash|zsh|fish)",
            ));
        };
        if rest.len() != 1 {
            return Err(CliError::usage(
                "--completions takes exactly one shell (bash|zsh|fish)",
            ));
        }
        print!("{}", completions(shell)?);
        return Ok(());
    }
    if cmd == "--man" {
        if !rest.is_empty() {
            return Err(CliError::usage("--man takes no arguments"));
        }
        print!("{}", man_text());
        return Ok(());
    }
    // `<cmd> --help` / `<cmd> <sub> --help` prints that (sub)command's usage
    // to stdout, exit 0; bare `--help` prints top-level usage.
    if let Some(pos) = rest.iter().position(|a| a == "--help" || a == "-h") {
        print!("{}", help_for(cmd, &rest[..pos]));
        return Ok(());
    }
    match cmd.as_str() {
        "discover" => cmd_discover(rest),
        "inspect" => cmd_inspect(rest),
        "mix" => cmd_mix(rest),
        "map" => cmd_map(rest),
        "shp" => cmd_shp(rest),
        "aud" => cmd_aud(rest),
        "vqa" => cmd_vqa(rest),
        "wsa" => cmd_wsa(rest),
        "img" => cmd_img(rest),
        "pal" => cmd_pal(rest),
        "tileset" => cmd_tileset(rest),
        "fnt" => cmd_fnt(rest),
        "batch" => cmd_batch(rest),
        "mod" => cmd_mod(rest),
        "meg" => cmd_meg(rest),
        "help" | "--help" | "-h" => {
            print!("{}", usage());
            Ok(())
        }
        other => Err(CliError::usage(format!(
            "unknown command '{other}'\n\n{}",
            usage()
        ))),
    }
}

fn help_for(cmd: &str, before: &[String]) -> String {
    let sub = before.first().map(String::as_str).unwrap_or("");
    let text = match (cmd, sub) {
        ("discover", _) => "usage: cncassets discover [--json]\n  discover with no install found exits 0 (text guidance; --json: \"install\": null).\n  example: cncassets discover\n",
        ("inspect", _) => "usage: cncassets inspect [--json] <file>\n  example: cncassets inspect game.mix\n",
        ("mix", "list") => "usage: cncassets mix list [--json] <archive>\n  example: cncassets mix list game.mix\n",
        ("mix", "find") => "usage: cncassets mix find [--json] <archive> <name>\n  example: cncassets mix find game.mix audio.aud\n",
        ("mix", "extract") => "usage: cncassets mix extract [--force] <archive> <outdir> [--name <n>]...\n  --name is reduced to its final file-name component; writes stay in <outdir>. Existing output files are refused (per-file error line, exit 1, other files still extracted) unless --force overwrites them.\n  example: cncassets mix extract game.mix out --name audio.aud\n",
        ("mix", "create") => "usage: cncassets mix create [--encrypted] [--digest] <archive> <file>...\n  --encrypted writes an encrypted-index MIX with no SHA-1 digest. --digest implies encrypted plus a trailing SHA-1 digest over the data section (SHA1(data)); both flags together also take the digest path. Game acceptance unverified (synthetic round-trip only).\n  example: cncassets mix create out.mix file.txt\n",
        ("mix", "add") => "usage: cncassets mix add <archive> <name> <file>\n  classic MIX only; appends <file> as <name>.\n  example: cncassets mix add game.mix audio.aud audio.aud\n",
        ("mix", "remove") => "usage: cncassets mix remove <archive> <name>\n  classic MIX only.\n  example: cncassets mix remove game.mix audio.aud\n",
        ("mix", "replace") => "usage: cncassets mix replace <archive> <name> <file>\n  classic MIX only; keeps entry position.\n  example: cncassets mix replace game.mix audio.aud audio.aud\n",
        ("mix", _) => "usage:\n  cncassets mix list [--json] <archive>\n  cncassets mix find [--json] <archive> <name>\n  cncassets mix extract [--force] <archive> <outdir> [--name <n>]...\n  cncassets mix create [--encrypted] [--digest] <archive> <file>...\n  cncassets mix add <archive> <name> <file>\n  cncassets mix remove <archive> <name>\n  cncassets mix replace <archive> <name> <file>\n",
        ("map", "info") => "usage: cncassets map info [--json] <file.ini>\n  example: cncassets map info scenario.ini\n",
        ("map", "dump") => "usage: cncassets map dump <file.ini> <outdir>\n  writes map.json and sections.txt into <outdir> (created if missing). Unsupported BIN still dumps INI, notes it on stdout, exits 0.\n  example: cncassets map dump scenario.ini out\n",
        ("map", _) => "usage:\n  cncassets map info [--json] <file.ini>\n  cncassets map dump <file.ini> <outdir>\n",
        ("shp", "info") => "usage: cncassets shp info [--json] \u{3c}file\u{3e}\n  example: cncassets shp info unit.shp\n",
        ("shp", "build") => "usage: cncassets shp build out.shp --palette pal frame1 [frame2...]\n  --palette is required. Frames are PNG/TGA/BMP/PCX images, all same dimensions. Quantization: alpha 0 maps to index 0; otherwise nearest palette colour by Euclidean RGB distance (exact match wins, ties go to lowest index).\n  example: cncassets shp build unit.shp --palette game.pal frame0.png frame1.png\n",
        ("shp", _) => "usage:\n  cncassets shp info [--json] <file>\n  cncassets shp render <file> [--frame N=0|--all] [--palette <pal>] <out.png|outdir>\n  cncassets shp build out.shp --palette pal frame1 [frame2...]\n",
        ("aud", "info") => "usage: cncassets aud info [--json] <file>\n  example: cncassets aud info horn.aud\n",
        ("aud", "decode") => "usage: cncassets aud decode <file> <out.wav>\n  example: cncassets aud decode horn.aud horn.wav\n",
        ("aud", "encode") => "usage: cncassets aud encode [--codec pcm|ima|westwood] <in.wav> <out.aud>\n  16-bit PCM WAV only (see cnc_aud::decode_wav); default codec pcm (0), ima = IMA ADPCM (99, lossy), westwood = Westwood ADPCM (1, lossless).\n  example: cncassets aud encode horn.wav horn.aud\n",
        ("aud", _) => "usage:\n  cncassets aud info [--json] <file>\n  cncassets aud decode <file> <out.wav>\n  cncassets aud encode [--codec pcm|ima|westwood] <in.wav> <out.aud>\n",
        ("vqa", "info") => "usage: cncassets vqa info [--json] <file>\n  example: cncassets vqa info intro.vqa\n",
        ("vqa", "decode") => "usage: cncassets vqa decode <file> <outdir> [--palette <pal>] [--audio <out.wav>] [--mux <out.mp4>]\n  --mux muxes frames (+audio if present) to mp4 via external ffmpeg (CNC_FFMPEG overrides binary); frames are kept if mux fails.\n  example: cncassets vqa decode intro.vqa frames --mux intro.mp4\n",
        ("vqa", "encode") => "usage: cncassets vqa encode <framesdir> <out.vqa> --palette <pal> [--fps N]\n  --palette is required. Frame images in <framesdir> are read sorted by filename (PNG/TGA/BMP/PCX, identical dimensions, multiple of 4) and quantized like shp build. --fps default 15, clamped by the encoder to 1-30.\n  example: cncassets vqa encode frames intro.vqa --palette game.pal\n",
        ("vqa", _) => "usage:\n  cncassets vqa info [--json] <file>\n  cncassets vqa decode <file> <outdir> [--palette <pal>] [--audio <out.wav>] [--mux <out.mp4>]\n  cncassets vqa encode <framesdir> <out.vqa> --palette <pal> [--fps N]\n",
        ("wsa", "encode") => "usage: cncassets wsa encode <framesdir> <out.wsa> --palette <pal>\n  --palette is required. Frame images in <framesdir> are read sorted by filename (PNG/TGA/BMP/PCX, identical dimensions) and quantized like shp build.\n  example: cncassets wsa encode frames intro.wsa --palette game.pal\n",
        ("wsa", _) => "usage: cncassets wsa decode <file> [--palette <pal>] <outdir>\n  cncassets wsa encode <framesdir> <out.wsa> --palette <pal>\n",
        ("img", "info") => "usage: cncassets img info [--json] <file>\n  example: cncassets img info icon.pcx\n",
        ("img", "convert") => "usage: cncassets img convert <in> <out.{png,tga,bmp,ppm}>\n  example: cncassets img convert icon.pcx icon.png\n",
        ("img", _) => "usage:\n  cncassets img info [--json] <file>\n  cncassets img convert <in> <out.{png,tga,bmp,ppm}>\n",
        ("pal", "info") => "usage: cncassets pal info [--json] <file>\n  raw palette must be exactly 768 bytes (256 RGB triples).\n  example: cncassets pal info game.pal\n",
        ("pal", "convert") => "usage: cncassets pal convert <in> <out>\n  .pal -> .txt writes 256 'R G B' decimal lines; .txt -> .pal parses that form (blank/# lines ignored) and writes raw 768 bytes via write_pal; .pal -> .pal copies validated raw bytes.\n  example: cncassets pal convert game.pal game.txt\n",
        ("pal", "merge") => "usage: cncassets pal merge <a.pal> <b.pal> <out.pal>\n  Per index: take b where a is [0,0,0] (black/unset), else take a.\n  example: cncassets pal merge base.pal extra.pal merged.pal\n",
        ("pal", "remap") => "usage: cncassets pal remap <pal> <map.txt> <out.pal>\n  map.txt holds exactly 256 whitespace-separated integers 0-255 (blank/# lines ignored); output index i takes palette[map[i]].\n  example: cncassets pal remap game.pal remap.txt out.pal\n",
        ("pal", _) => "usage:\n  cncassets pal info [--json] <file>\n  cncassets pal convert <in.pal|in.txt> <out.txt|out.pal>\n  cncassets pal merge <a.pal> <b.pal> <out.pal>\n  cncassets pal remap <pal> <map.txt> <out.pal>\n",
        ("tileset", "info") => "usage: cncassets tileset info [--json] <file>\n  example: cncassets tileset info terrain.mix\n",
        ("tileset", "render") => "usage: cncassets tileset render <file> [--palette <pal>] <out.png>\n  no --palette: grayscale ramp fallback (stderr note).\n  example: cncassets tileset render terrain.mix terrain.png\n",
        ("tileset", "dump") => "usage: cncassets tileset dump <file> <outdir>\n  writes tileset.json (layout, icon map, land-type colour map) and map.txt into <outdir>.\n  example: cncassets tileset dump terrain.mix dumpdir\n",
        ("tileset", _) => "usage:\n  cncassets tileset info [--json] <file>\n  cncassets tileset render <file> [--palette <pal>] <out.png>\n  cncassets tileset dump <file> <outdir>\n",
        ("fnt", "info") => "usage: cncassets fnt info [--json] <file>\n  example: cncassets fnt info font.fnt\n",
        ("fnt", "render") => "usage: cncassets fnt render <file> <out.png>\n  example: cncassets fnt render font.fnt font.png\n",
        ("fnt", _) => "usage:\n  cncassets fnt info [--json] <file>\n  cncassets fnt render <file> <out.png>\n",
        ("meg", "list") => "usage: cncassets meg list <archive>\n  example: cncassets meg list MAPS.MEG\n",
        ("meg", "extract") => "usage: cncassets meg extract [--force] <archive> <outdir>\n  extracts every entry; backslash paths become nested directories under <outdir>. Existing outputs are refused (per-file error line, exit 1, other files still extracted) unless --force overwrites them. Symlink outputs and symlinked parent components are always refused. Entry names with '..', '.' or empty components are rejected before any write. Payloads are extracted raw (no TED/CH decode).\n  example: cncassets meg extract MAPS.MEG out\n",
        ("meg", _) => "usage:\n  cncassets meg list <archive>\n  cncassets meg extract [--force] <archive> <outdir>\n",
        ("batch", _) => "usage: cncassets batch <indir> <outdir>\n  recursively converts every file under <indir> into <outdir>, mirroring relative paths: AUD->WAV, SHP/VQA/WSA->frame PNGs in a stem directory, PCX/TGA/BMP->PNG, MIX->extracted entries in a stem directory. Other kinds fail per file. Output must not be inside input; an output path that already exists or is claimed by an earlier file is a collision failure for that file. Processing continues after failures; exit 1 if any file failed, 0 if all succeeded. At most 10000 files.\n  example: cncassets batch assets out\n",
        ("mod", "build") => "usage: cncassets mod build <moddir> <outdir>\n  loose-scans <moddir> (cnc_deps, loose=true), validates INI filename references (movie/sound/voice/image keys and dotted filename values) resolve to loose files or MIX entries in <moddir>, packs every loose (non-MIX) file including INI files into a single <outdir>/MOD.MIX, then rescans <outdir>. Report lines distinguish 'validation error:' from 'pack error:'. Exit 1 on unresolved references or any validation/pack failure, 0 when clean.\n  example: cncassets mod build mymod out\n",
        ("mod", _) => "usage: cncassets mod build <moddir> <outdir>\n",
        _ => return usage().to_string(),
    };
    format!("{text}exit codes: 0 success, 1 runtime error, 2 usage error.\n")
}

fn usage() -> &'static str {
    "usage:\n\
     \x20 cncassets discover [--json]\n\
     \x20 cncassets inspect [--json] <file>\n\
     \x20 cncassets mix list [--json] <archive>\n\
     \x20 cncassets mix find [--json] <archive> <name>\n\
     \x20 cncassets mix extract [--force] <archive> <outdir> [--name <n>]...\n\
     \x20 cncassets mix create [--encrypted] [--digest] <archive> <file>...\n\
     \x20 cncassets mix add <archive> <name> <file>\n\
     \x20 cncassets mix remove <archive> <name>\n\
     \x20 cncassets mix replace <archive> <name> <file>\n\
     \x20 cncassets shp info [--json] <file>\n\
     \x20 cncassets shp render <file> [--frame N=0|--all] [--palette <pal>] <out.png|outdir>\n\
     \x20 cncassets shp build <out.shp> --palette <pal> <frame1> [frame2...]\n\
     \x20 cncassets aud info [--json] <file>\n\
     \x20 cncassets aud decode <file> <out.wav>\n\
     \x20 cncassets vqa info [--json] <file>\n\
     \x20 cncassets vqa decode <file> <outdir> [--palette <pal>] [--audio <out.wav>] [--mux <out.mp4>]\n\
     \x20 cncassets vqa encode <framesdir> <out.vqa> --palette <pal> [--fps N]\n\
     \x20 cncassets wsa decode <file> [--palette <pal>] <outdir>\n\
     \x20 cncassets wsa encode <framesdir> <out.wsa> --palette <pal>\n\
     \x20 cncassets img info [--json] <file>\n\
     \x20 cncassets img convert <in> <out.{png,tga,bmp,ppm}>\n\
     \x20 cncassets pal info [--json] <file>\n\
     \x20 cncassets pal convert <in.pal|in.txt> <out.txt|out.pal>
     \x20 cncassets pal merge <a.pal> <b.pal> <out.pal>
     \x20 cncassets pal remap <pal> <map.txt> <out.pal>\n\
     \x20 cncassets tileset info [--json] <file>\n\
     \x20 cncassets tileset render <file> [--palette <pal>] <out.png>\n\
     \x20 cncassets tileset dump <file> <outdir>\n\
     \x20 cncassets fnt info [--json] <file>\n\
     \x20 cncassets fnt render <file> <out.png>\n\
     \x20 cncassets aud encode [--codec pcm|ima|westwood] <in.wav> <out.aud>\n\
     \x20 cncassets batch <indir> <outdir>\n\
     \x20 cncassets mod build <moddir> <outdir>\n\
     \x20 cncassets meg list <archive>\n\
     \x20 cncassets meg extract [--force] <archive> <outdir>\n\
     \n\
     notes:\n\
     \x20 pal convert text form: 256 lines of 'R G B' decimal (0-255); blank and #-prefixed lines ignored.\n\
     \x20 batch: mirrors relative paths under outdir (must not be inside indir); per-file ok/failure lines, continues on error, exit 1 if any failed; max 10000 files; existing/claimed output path = collision failure for that file.\n\
     \x20 mod build: packs all loose files (INI included) into single MOD.MIX; validation vs pack errors distinguished in report lines.\n\
     \x20 meg extract: backslash entry paths become nested dirs under outdir; existing outputs refused unless --force; symlink outputs/parents always refused; unsafe (..) entry names rejected before any write; payloads raw (no TED/CH decode).\n\
     \x20 palette: shp render / vqa decode / wsa decode use --palette <pal> if given,\n\
     \x20 else embedded palette if present, else grayscale ramp (stderr note).\n\
     \x20 shp build: --palette required; frames PNG/TGA/BMP/PCX, identical dimensions; alpha 0 -> index 0, else nearest Euclidean RGB palette colour (exact match wins, ties lowest index).\n\
     \x20 mix create --encrypted: encrypted-index MIX, no SHA-1 digest. --digest implies encrypted plus trailing SHA-1 over data section (SHA1(data)); both flags together take digest path. Game acceptance unverified.\n\
     \x20 map info/dump: INI via cnc-map load plus sibling BIN when present; BIN status decoded/unsupported/absent. map dump writes map.json + sections.txt to outdir (created if missing); unsupported BIN still dumps INI, notes on stdout, exit 0.\n\
     \x20 aud encode --codec: pcm (default, codec 0), ima (IMA ADPCM 99, lossy), westwood (Westwood ADPCM 1, lossless).\n\
     \x20 vqa/wsa encode: --palette required; frames in <framesdir> sorted by filename, quantized like shp build; vqa --fps default 15 (encoder clamps 1-30), dimensions must be multiple of 4 for vqa.\n\
     \x20 discover with no install found exits 0 (text guidance; --json: \"install\": null).\n\
     \x20 mix extract --name is reduced to its final file-name component; writes stay in <outdir>. Existing outputs refused unless --force (per-file error, exit 1, others extracted). pal merge: per index take b where a is [0,0,0], else a. pal remap: map.txt = 256 ints 0-255; out[i] = pal[map[i]].\n\
     \x20 errors: `cncassets: {msg}` on stderr.\n\
     \x20 exit codes: 0 success, 1 runtime error, 2 usage error.\n\
     \x20 hidden: --completions <bash|zsh|fish> prints a shell completion script; --man prints a man page.\n\
     \x20 vqa decode --mux <out.mp4>: after frames (+WAV if --audio/audio track) are written, muxes via external ffmpeg binary (CNC_FFMPEG env var overrides the binary name/path, default `ffmpeg` from PATH). Mux failure exits 1 with frames kept.\n\
     \n\
     examples:\n\
     \x20 cncassets discover\n\
     \x20 cncassets inspect game.mix\n\
     \x20 cncassets mix list game.mix\n\
     \x20 cncassets mix find game.mix audio.aud\n\
     \x20 cncassets mix extract game.mix out --name audio.aud\n\
     \x20 cncassets mix create out.mix file.txt\n\
     \x20 cncassets mix add game.mix audio.aud audio.aud\n\
     \x20 cncassets mix remove game.mix audio.aud\n\
     \x20 cncassets mix replace game.mix audio.aud audio.aud\n\
     \x20 cncassets shp info unit.shp\n\
     \x20 cncassets shp render unit.shp --frame 0 unit.png\n\
     \x20 cncassets shp build unit.shp --palette game.pal frame0.png frame1.png\n\
     \x20 cncassets aud info horn.aud\n\
     \x20 cncassets aud decode horn.aud horn.wav\n\
     \x20 cncassets vqa info intro.vqa\n\
     \x20 cncassets vqa decode intro.vqa frames\n\
     \x20 cncassets wsa decode intro.wsa frames\n\
     \x20 cncassets img info icon.pcx\n\
     \x20 cncassets img convert icon.pcx icon.png\n\
     \x20 cncassets pal info game.pal\n     \x20 cncassets tileset info terrain.mix\n     \x20 cncassets fnt render font.fnt font.png\n     \x20 cncassets aud encode horn.wav horn.aud\n     \x20 cncassets batch assets out\n     \x20 cncassets mod build mymod out\n     \x20 cncassets meg list MAPS.MEG\n"
}

/// Top-level command names: single source for completions/man drift tests.
const COMMANDS: &[&str] = &[
    "discover", "inspect", "mix", "map", "shp", "aud", "vqa", "wsa", "img", "pal", "tileset",
    "fnt", "batch", "mod", "meg", "help",
];

/// Second-level subcommands per top-level command, for completions.
const SUBCOMMANDS: &[(&str, &[&str])] = &[
    (
        "mix",
        &[
            "list", "find", "extract", "create", "add", "remove", "replace",
        ],
    ),
    ("map", &["info", "dump"]),
    ("shp", &["info", "render", "build"]),
    ("aud", &["info", "decode", "encode"]),
    ("vqa", &["info", "decode", "encode"]),
    ("wsa", &["decode", "encode"]),
    ("img", &["info", "convert"]),
    ("pal", &["info", "convert", "merge", "remap"]),
    ("tileset", &["info", "render", "dump"]),
    ("fnt", &["info", "render"]),
    ("mod", &["build"]),
    ("meg", &["list", "extract"]),
];

fn completions(shell: &str) -> CliResult<String> {
    let words = COMMANDS.join(" ");
    match shell {
        "bash" => {
            let mut arms = String::new();
            for (cmd, subs) in SUBCOMMANDS {
                arms.push_str(&format!(
                    "        {cmd}) COMPREPLY=( $(compgen -W \"{}\" -- \"$cur\") ); return ;;\n",
                    subs.join(" ")
                ));
            }
            Ok(format!(
                "# bash completion for cncassets\n_cncassets() {{\n    local cur prev\n    cur=\"${{COMP_WORDS[COMP_CWORD]}}\"\n    prev=\"${{COMP_WORDS[COMP_CWORD-1]}}\"\n    case \"$prev\" in\n{arms}    esac\n    COMPREPLY=( $(compgen -W \"{words} --help --completions --man\" -- \"$cur\") )\n}}\ncomplete -F _cncassets cncassets\n"
            ))
        }
        "zsh" => {
            let mut lines = String::new();
            for c in COMMANDS {
                lines.push_str(&format!("        '{c}:{c}'\n"));
            }
            Ok(format!(
                "#compdef cncassets\n_cncassets() {{\n    local -a commands\n    commands=(\n{lines}    )\n    _describe 'command' commands\n}}\n_cncassets \"$@\"\n"
            ))
        }
        "fish" => {
            let mut out = format!(
                "complete -c cncassets -f\ncomplete -c cncassets -n '__fish_use_subcommand' -a '{words} --help --completions --man'\n"
            );
            for (cmd, subs) in SUBCOMMANDS {
                out.push_str(&format!(
                    "complete -c cncassets -n '__fish_seen_subcommand_from {cmd}' -f -a '{}'\n",
                    subs.join(" ")
                ));
            }
            Ok(out)
        }
        other => Err(CliError::usage(format!(
            "unknown shell '{other}' for --completions (expected bash, zsh, or fish)"
        ))),
    }
}

fn man_text() -> String {
    format!(
        ".TH CNCASSETS 1\n.SH NAME\ncncassets \\- C&C Remastered asset archive and format CLI\n.SH SYNOPSIS\n.B cncassets\n.I command\n.RI [ options ]\n.br\n.B cncassets --completions\n.I bash|zsh|fish\n.br\n.B cncassets --man\n.SH COMMANDS\n{}\n.SH EXIT STATUS\n0 success\n.br\n1 runtime error\n.br\n2 usage error\n.SH NOTES\nErrors print as `cncassets: {{msg}}` on stderr. `vqa decode --mux` uses the external ffmpeg binary (CNC_FFMPEG env var overrides it).\n",
        COMMANDS.join(", ")
    )
}

// ---------------------------------------------------------------------------
// helpers
// ---------------------------------------------------------------------------

fn read_file(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("cannot read {path}: {e}"))
}

/// Extract repeated `--name <n>` flags, returning (names, remaining args).
fn take_name_flags(args: &[String]) -> CliResult<(Vec<String>, Vec<String>)> {
    let mut names = Vec::new();
    let mut rest = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--name" {
            let v = args
                .get(i + 1)
                .filter(|v| !v.starts_with("--"))
                .ok_or_else(|| CliError::usage("--name needs a value"))?;
            names.push(v.clone());
            i += 2;
        } else {
            rest.push(args[i].clone());
            i += 1;
        }
    }
    Ok((names, rest))
}

/// Extract `--<flag> <value>` once; returns (value, remaining args).
fn take_flag(flag: &str, args: &[String]) -> CliResult<(Option<String>, Vec<String>)> {
    let mut value = None;
    let mut rest = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == flag {
            let v = args
                .get(i + 1)
                .filter(|v| !v.starts_with("--"))
                .ok_or_else(|| CliError::usage(format!("{flag} needs a value")))?;
            value = Some(v.clone());
            i += 2;
        } else {
            rest.push(args[i].clone());
            i += 1;
        }
    }
    Ok((value, rest))
}

/// Strip `--json` flags; returns (json, remaining args).
fn take_json_flag(args: &[String]) -> (bool, Vec<String>) {
    let json = args.iter().any(|a| a == "--json");
    let rest = args.iter().filter(|a| *a != "--json").cloned().collect();
    (json, rest)
}

/// Error naming any `--*` arg not in `allowed`.
fn reject_unknown_flags(rest: &[String], allowed: &[&str]) -> CliResult<()> {
    for a in rest {
        if a.starts_with("--") && !allowed.contains(&a.as_str()) {
            return Err(CliError::usage(format!("unknown flag '{a}'")));
        }
    }
    Ok(())
}

fn one_arg(rest: &[String], cmd: &str) -> CliResult<String> {
    reject_unknown_flags(rest, &[])?;
    if rest.len() != 1 {
        return Err(CliError::usage(format!("{cmd} needs exactly one argument")));
    }
    Ok(rest[0].clone())
}

/// Reduce a `--name` value to its final file-name component (splitting on
/// both `/` and `\`), so `mix extract` writes stay inside the outdir.
/// Rejects empty, `.` and `..` final components.
fn sanitize_extract_name(name: &str) -> CliResult<String> {
    let last = name.rsplit(['/', '\\']).next().unwrap_or("");
    if last.is_empty() || last == "." || last == ".." || last.contains('\0') {
        return Err(CliError::usage(format!(
            "--name '{name}' has no usable file name"
        )));
    }
    // Path::file_name agrees on the host separator; keep the split result.
    let _ = Path::new(name).file_name();
    Ok(last.to_string())
}

fn load_palette(path: &str) -> Result<[u8; 768], String> {
    imaging::read_pal(Path::new(path)).map_err(|e| format!("palette {path}: {e}"))
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// File kind sniffer for `inspect`.
#[derive(Debug, PartialEq, Eq)]
enum Kind {
    Mix,
    Shp,
    Vqa,
    Wsa,
    Aud,
    Pcx,
    Tga,
    Bmp,
    Pal,
    Fnt,
    Tileset,
    Unknown,
}

fn le_u16(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}

fn sniff(bytes: &[u8], hint_name: &str) -> Kind {
    let hint = hint_name
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    // Local-only kinds that cnc_deps::detect_kind collapses into Image
    // (BMP magic first, as before; tileset and FNT keep distinct labels).
    if bytes.len() >= 2 && &bytes[0..2] == b"BM" {
        return Kind::Bmp;
    }
    if cnc_tileset::looks_like(bytes) {
        return Kind::Tileset;
    }
    if bytes.len() >= 20
        && bytes[2..4] == [0x00, 0x05]
        && bytes[4..6] == [0x0E, 0x00]
        && bytes[6..8] == [0x14, 0x00]
        && bytes[14..16] == [0x12, 0x10]
    {
        return Kind::Fnt;
    }
    // Canonical MIX/SHP/VQA/WSA/AUD/PCX/TGA/PAL detection lives in
    // cnc_deps; map NodeKind back to the finer kinds inspect prints.
    match cnc_deps::detect_kind(hint_name, bytes) {
        cnc_deps::NodeKind::Archive => Kind::Mix,
        cnc_deps::NodeKind::Shape => Kind::Shp,
        cnc_deps::NodeKind::Audio => Kind::Aud,
        cnc_deps::NodeKind::Palette => Kind::Pal,
        cnc_deps::NodeKind::Video => {
            // NodeKind::Video collapses VQA/WSA: FORM/VQHD magic wins,
            // then the extension hint, else WSA (structural table).
            if (bytes.len() >= 12 && &bytes[0..4] == b"FORM" && &bytes[8..12] == b"WVQA")
                || bytes.starts_with(b"VQHD")
                || hint == "vqa"
            {
                Kind::Vqa
            } else {
                Kind::Wsa
            }
        }
        cnc_deps::NodeKind::Image => {
            // NodeKind::Image collapses PCX/TGA/BMP (FNT/tileset above):
            // magic wins, then the extension hint.
            if bytes.len() >= 128
                && bytes[0] == 0x0A
                && matches!(bytes[1], 0 | 2 | 3 | 4 | 5)
                && matches!(bytes[2], 0 | 1)
            {
                Kind::Pcx
            } else if bytes.len() >= 18 && &bytes[bytes.len() - 18..] == b"TRUEVISION-XFILE.\0" {
                Kind::Tga
            } else {
                match hint.as_str() {
                    "tga" => Kind::Tga,
                    "bmp" => Kind::Bmp,
                    _ => Kind::Pcx,
                }
            }
        }
        // deps reports Palette only for exactly 768 bytes; inspect has
        // always accepted any whole number of palette triplets.
        cnc_deps::NodeKind::Entry
        | cnc_deps::NodeKind::Other
        | cnc_deps::NodeKind::IniSection
        | cnc_deps::NodeKind::IniKey => {
            if !bytes.is_empty() && bytes.len() % 768 == 0 {
                Kind::Pal
            } else {
                Kind::Unknown
            }
        }
    }
}

// ---------------------------------------------------------------------------
// discover
// ---------------------------------------------------------------------------

fn cmd_discover(args: &[String]) -> CliResult<()> {
    reject_unknown_flags(args, &["--json"])?;
    let json = args.iter().any(|a| a == "--json");
    let others: Vec<_> = args.iter().filter(|a| !a.starts_with("--")).collect();
    if !others.is_empty() {
        return Err(CliError::usage("discover needs no positional arguments"));
    }

    let install = mix::discover_install();
    let mixes = install
        .as_ref()
        .map(|p| mix::mixes_in(p))
        .unwrap_or_default();

    if json {
        let install_json = match &install {
            Some(p) => format!("\"{}\"", json_escape(&p.to_string_lossy())),
            None => "null".to_string(),
        };
        let mixes_json: Vec<String> = mixes
            .iter()
            .map(|p| format!("\"{}\"", json_escape(&p.to_string_lossy())))
            .collect();
        println!(
            "{{\"install\": {}, \"mixes\": [{}]}}",
            install_json,
            mixes_json.join(", ")
        );
        return Ok(());
    }

    match install {
        Some(p) => {
            println!("install: {}", p.display());
            for m in &mixes {
                println!("  {}", m.display());
            }
            if mixes.is_empty() {
                println!("  (no .MIX files found)");
            }
        }
        None => {
            println!("no C&C Remastered install found");
            println!("set CNC_STEAM_DATA or install via Steam");
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// inspect
// ---------------------------------------------------------------------------

fn cmd_inspect(args: &[String]) -> CliResult<()> {
    let (json, rest) = take_json_flag(args);
    let path = one_arg(&rest, "inspect")?;
    let bytes = read_file(&path)?;
    let kind = sniff(&bytes, &path);

    if json {
        println!("{}", inspect_json(&bytes, &path, &kind)?);
        if kind == Kind::Unknown {
            return Err(CliError::silent_runtime());
        }
        return Ok(());
    }
    if kind == Kind::Unknown {
        println!("{path}: unknown format ({} bytes)", bytes.len());
        return Err(CliError::silent_runtime());
    }
    let name = match kind {
        Kind::Mix => describe_mix(&bytes)?,
        Kind::Shp => describe_shp(&bytes)?,
        Kind::Vqa => describe_vqa(&bytes)?,
        Kind::Wsa => describe_wsa(&bytes)?,
        Kind::Aud => describe_aud(&bytes)?,
        Kind::Pcx => describe_image(&bytes, &path, "PCX")?,
        Kind::Tga => describe_image(&bytes, &path, "TGA")?,
        Kind::Bmp => describe_image(&bytes, &path, "BMP")?,
        Kind::Pal => format!(
            "PAL raw palette ({} bytes = {} colours)",
            bytes.len(),
            bytes.len() / 3
        ),
        Kind::Fnt => describe_fnt(&bytes)?,
        Kind::Tileset => describe_tileset(&bytes)?,
        Kind::Unknown => unreachable!(),
    };
    println!("{path}: {name}");
    Ok(())
}

/// One JSON object for `inspect --json`; keys mirror the text fields.
fn inspect_json(bytes: &[u8], path: &str, kind: &Kind) -> Result<String, String> {
    let p = json_escape(path);
    let size = bytes.len();
    Ok(match kind {
        Kind::Mix => {
            let a =
                mix::MixArchive::from_data(bytes.to_vec()).map_err(|e| format!("MIX: {e:?}"))?;
            format!("{{\"path\": \"{p}\", \"format\": \"MIX\", \"entries\": {}, \"size\": {size}, \"digest\": {}}}", a.entries().len(), a.has_digest())
        }
        Kind::Shp => {
            let s = shp::decode(bytes).map_err(|e| format!("SHP: {e}"))?;
            format!("{{\"path\": \"{p}\", \"format\": \"SHP\", \"width\": {}, \"height\": {}, \"frames\": {}}}", s.width, s.height, s.frame_count())
        }
        Kind::Vqa => {
            let v = cnc_vqa::decode_vqa(bytes).map_err(|e| format!("VQA: {e}"))?;
            let a = &v.animation;
            format!("{{\"path\": \"{p}\", \"format\": \"VQA\", \"width\": {}, \"height\": {}, \"fps\": {:.2}, \"frames\": {}, \"palette\": {}, \"audio\": {}}}", a.width, a.height, a.fps, a.frames.len(), a.palette.is_some(), v.audio.is_some())
        }
        Kind::Wsa => {
            let a = cnc_vqa::decode_wsa(bytes).map_err(|e| format!("WSA: {e}"))?;
            format!("{{\"path\": \"{p}\", \"format\": \"WSA\", \"width\": {}, \"height\": {}, \"fps\": {:.2}, \"frames\": {}, \"embedded_palette\": {}}}", a.width, a.height, a.fps, a.frames.len(), a.palette.is_some())
        }
        Kind::Aud => {
            let a = cnc_aud::Audio::decode(bytes).map_err(|e| format!("AUD: {e:?}"))?;
            format!("{{\"path\": \"{p}\", \"format\": \"AUD\", \"sample_rate\": {}, \"channels\": {}, \"samples\": {}}}", a.sample_rate, a.channels, a.samples.len() / a.channels.max(1) as usize)
        }
        Kind::Pcx | Kind::Tga | Kind::Bmp => {
            let what = match kind {
                Kind::Pcx => "PCX",
                Kind::Tga => "TGA",
                _ => "BMP",
            };
            let img = imaging::load_image(bytes, path).map_err(|e| format!("{what}: {e}"))?;
            format!(
                "{{\"path\": \"{p}\", \"format\": \"{what}\", \"width\": {}, \"height\": {}}}",
                img.width, img.height
            )
        }
        Kind::Pal => format!(
            "{{\"path\": \"{p}\", \"format\": \"PAL\", \"size\": {size}, \"colours\": {}}}",
            size / 3
        ),
        Kind::Fnt => {
            if bytes.len() < 20 {
                return Err("FNT: truncated".into());
            }
            format!("{{\"path\": \"{p}\", \"format\": \"FNT\", \"glyphs\": {}, \"height\": {}, \"max_width\": {}, \"bpp\": 4}}", le_u16(bytes, 16) as usize + 1, bytes[18], bytes[19])
        }
        Kind::Tileset => {
            let ts = cnc_tileset::decode(bytes).map_err(|e| e.to_string())?;
            format!("{{\"path\": \"{p}\", \"format\": \"Tileset\", \"red_alert\": {}, \"width\": {}, \"height\": {}, \"count\": {}, \"images\": {}, \"map_width\": {}, \"map_height\": {}}}", ts.red_alert, ts.width, ts.height, ts.count, ts.images.len(), ts.map_width, ts.map_height)
        }
        Kind::Unknown => {
            format!("{{\"path\": \"{p}\", \"format\": \"unknown\", \"size\": {size}}}")
        }
    })
}

fn describe_mix(bytes: &[u8]) -> Result<String, String> {
    match mix::MixArchive::from_data(bytes.to_vec()) {
        Ok(a) => Ok(format!(
            "MIX archive ({} entries, {} bytes, digest={})",
            a.entries().len(),
            bytes.len(),
            a.has_digest()
        )),
        Err(e) => Err(format!("MIX: {e:?}")),
    }
}

fn describe_shp(bytes: &[u8]) -> Result<String, String> {
    let shape = shp::decode(bytes).map_err(|e| format!("SHP: {e}"))?;
    Ok(format!(
        "SHP shape {}x{}, {} frame(s)",
        shape.width,
        shape.height,
        shape.frame_count()
    ))
}

fn describe_vqa(bytes: &[u8]) -> Result<String, String> {
    let vqa = cnc_vqa::decode_vqa(bytes).map_err(|e| format!("VQA: {e}"))?;
    let anim = &vqa.animation;
    Ok(format!(
        "VQA {}x{}, {:.2} fps, {} frame(s), palette={}, audio={}",
        anim.width,
        anim.height,
        anim.fps,
        anim.frames.len(),
        anim.palette.is_some(),
        vqa.audio.is_some()
    ))
}

fn describe_wsa(bytes: &[u8]) -> Result<String, String> {
    let anim = cnc_vqa::decode_wsa(bytes).map_err(|e| format!("WSA: {e}"))?;
    Ok(format!(
        "WSA {}x{}, {:.2} fps, {} frame(s), embedded_palette={}",
        anim.width,
        anim.height,
        anim.fps,
        anim.frames.len(),
        anim.palette.is_some()
    ))
}

fn describe_aud(bytes: &[u8]) -> Result<String, String> {
    let audio = cnc_aud::Audio::decode(bytes).map_err(|e| format!("AUD: {e:?}"))?;
    Ok(format!(
        "AUD {} Hz, {} channel(s), {} samples",
        audio.sample_rate,
        audio.channels,
        audio.samples.len() / audio.channels.max(1) as usize
    ))
}

fn describe_tileset(bytes: &[u8]) -> Result<String, String> {
    let ts = cnc_tileset::decode(bytes).map_err(|e| e.to_string())?;
    Ok(format!(
        "{} tileset ({}x{} icons, {} cells, {} images{})",
        if ts.red_alert { "Red Alert" } else { "C&C TD" },
        ts.width,
        ts.height,
        ts.count,
        ts.images.len(),
        if ts.red_alert {
            format!(", map {}x{}", ts.map_width, ts.map_height)
        } else {
            String::new()
        }
    ))
}

fn describe_fnt(bytes: &[u8]) -> Result<String, String> {
    if bytes.len() < 20 {
        return Err("FNT: truncated".into());
    }
    let nchars = le_u16(bytes, 16) as usize + 1;
    let height = bytes[18];
    let max_width = bytes[19];
    Ok(format!(
        "FNT font ({nchars} glyphs, height {height}, max width {max_width}, 4bpp)"
    ))
}

fn describe_image(bytes: &[u8], path: &str, what: &str) -> Result<String, String> {
    let img = imaging::load_image(bytes, path).map_err(|e| format!("{what}: {e}"))?;
    Ok(format!("{what} image {}x{}", img.width, img.height))
}

// ---------------------------------------------------------------------------
// mix
// ---------------------------------------------------------------------------

fn cmd_mix(args: &[String]) -> CliResult<()> {
    let Some(sub) = args.first() else {
        return Err(CliError::usage(
            "mix needs a subcommand (list/find/extract/create/add/remove/replace)",
        ));
    };
    let rest = &args[1..];
    match sub.as_str() {
        "list" => {
            let (json, rest) = take_json_flag(rest);
            let path = one_arg(&rest, "mix list")?;
            let archive = open_mix(&path)?;
            if json {
                let entries: Vec<String> = archive
                    .entries()
                    .iter()
                    .map(|e| {
                        format!(
                            "{{\"id\": \"{:08X}\", \"offset\": {}, \"size\": {}}}",
                            e.id, e.offset, e.size
                        )
                    })
                    .collect();
                println!(
                    "{{\"path\": \"{}\", \"entries\": [{}]}}",
                    json_escape(&path),
                    entries.join(", ")
                );
                return Ok(());
            }
            println!("{path}: {} entries", archive.entries().len());
            for e in archive.entries() {
                println!("  {:08X}  offset {:8}  size {:8}", e.id, e.offset, e.size);
            }
            Ok(())
        }
        "find" => {
            let (json, rest) = take_json_flag(rest);
            reject_unknown_flags(&rest, &[])?;
            if rest.len() != 2 {
                return Err(CliError::usage("mix find needs <archive> <name>"));
            }
            let archive = open_mix(&rest[0])?;
            match archive.find_name(&rest[1]) {
                Some(id) => {
                    if json {
                        println!(
                            "{{\"path\": \"{}\", \"name\": \"{}\", \"id\": \"{:08X}\"}}",
                            json_escape(&rest[0]),
                            json_escape(&rest[1]),
                            id
                        );
                    } else {
                        println!("{:08X}", id);
                    }
                    Ok(())
                }
                None => {
                    if json {
                        println!("{{\"path\": \"{}\", \"name\": \"{}\", \"found\": false, \"id\": null}}", json_escape(&rest[0]), json_escape(&rest[1]));
                        Err(CliError::silent_runtime())
                    } else {
                        Err(CliError::runtime(format!(
                            "'{}' not in {}",
                            rest[1], rest[0]
                        )))
                    }
                }
            }
        }
        "extract" => {
            let force = rest.iter().any(|a| a == "--force");
            let rest: Vec<String> = rest.iter().filter(|a| *a != "--force").cloned().collect();
            let (names, rest) = take_name_flags(&rest)?;
            reject_unknown_flags(&rest, &[])?;
            if rest.len() != 2 {
                return Err(CliError::usage(
                    "mix extract needs [--force] <archive> <outdir> [--name <n>]...",
                ));
            }
            cmd_mix_extract(&rest[0], &rest[1], &names, force)
        }
        "create" => {
            let encrypted = rest.iter().any(|a| a == "--encrypted");
            let digest = rest.iter().any(|a| a == "--digest");
            let rest: Vec<String> = rest
                .iter()
                .filter(|a| *a != "--encrypted" && *a != "--digest")
                .cloned()
                .collect();
            reject_unknown_flags(&rest, &[])?;
            if rest.len() < 2 {
                return Err(CliError::usage(
                    "mix create needs [--encrypted] [--digest] <archive> <file>...",
                ));
            }
            cmd_mix_create(&rest[0], &rest[1..], encrypted, digest)
        }
        "add" => {
            reject_unknown_flags(rest, &[])?;
            if rest.len() != 3 {
                return Err(CliError::usage("mix add needs <archive> <name> <file>"));
            }
            let data = read_file(&rest[2])?;
            mix::add_entry(Path::new(&rest[0]), &rest[1], &data)
                .map_err(|e| format!("{}: {e}", rest[0]))?;
            println!("{}: added {} ({} bytes)", rest[0], rest[1], data.len());
            Ok(())
        }
        "remove" => {
            reject_unknown_flags(rest, &[])?;
            if rest.len() != 2 {
                return Err(CliError::usage("mix remove needs <archive> <name>"));
            }
            mix::remove_entry(Path::new(&rest[0]), &rest[1])
                .map_err(|e| format!("{}: {e}", rest[0]))?;
            println!("{}: removed {}", rest[0], rest[1]);
            Ok(())
        }
        "replace" => {
            reject_unknown_flags(rest, &[])?;
            if rest.len() != 3 {
                return Err(CliError::usage("mix replace needs <archive> <name> <file>"));
            }
            let data = read_file(&rest[2])?;
            mix::replace_entry(Path::new(&rest[0]), &rest[1], &data)
                .map_err(|e| format!("{}: {e}", rest[0]))?;
            println!("{}: replaced {} ({} bytes)", rest[0], rest[1], data.len());
            Ok(())
        }
        other => Err(CliError::usage(format!("unknown mix subcommand '{other}'"))),
    }
}

fn open_mix(path: &str) -> Result<mix::MixArchive, String> {
    mix::MixArchive::open(Path::new(path)).map_err(|e| format!("{path}: {e}"))
}

fn cmd_mix_extract(
    archive_path: &str,
    outdir: &str,
    names: &[String],
    force: bool,
) -> CliResult<()> {
    let archive = open_mix(archive_path)?;
    std::fs::create_dir_all(outdir).map_err(|e| format!("{outdir}: {e}"))?;

    // --name entries map crc id -> sanitized display name; ids without a
    // name land as <ID>.bin. With no --name at all, extract everything.
    // Sanitizing up front rejects traversal names before any write.
    let mut name_by_id = std::collections::HashMap::new();
    for name in names {
        let safe = sanitize_extract_name(name)?;
        let id = mix::crc_name(name);
        if archive.find_name(name).is_none() {
            return Err(CliError::runtime(format!(
                "'{}' not in {}",
                name, archive_path
            )));
        }
        name_by_id.insert(id, safe);
    }

    let targets: Vec<mix::MixEntry> = if names.is_empty() {
        archive.entries().to_vec()
    } else {
        archive
            .entries()
            .iter()
            .filter(|e| name_by_id.contains_key(&e.id))
            .copied()
            .collect()
    };

    let mut refused = false;
    for entry in targets {
        let data = archive
            .read(entry.id)
            .ok_or_else(|| format!("{archive_path}: cannot read {:08X}", entry.id))?;
        let out_name = match name_by_id.get(&entry.id) {
            Some(name) => {
                // Known extension keeps it; otherwise .bin, per the contract.
                let has_ext = Path::new(name).extension().is_some_and(|e| !e.is_empty());
                if has_ext {
                    name.clone()
                } else {
                    format!("{name}.bin")
                }
            }
            None => format!("{:08X}.bin", entry.id),
        };
        // out_name is a single file-name component by construction; assert
        // the joined path stays directly inside outdir before writing.
        let out_path = Path::new(outdir).join(&out_name);
        if out_path.parent() != Some(Path::new(outdir))
            || Path::new(&out_name)
                .file_name()
                .map_or(true, |f| f != out_name.as_str())
        {
            return Err(CliError::runtime(format!(
                "--name '{out_name}' escapes output directory"
            )));
        }
        if !force && out_path.symlink_metadata().is_ok() {
            eprintln!(
                "cncassets: {}: already exists (use --force to overwrite)",
                out_path.display()
            );
            refused = true;
            continue;
        }
        std::fs::write(&out_path, data).map_err(|e| format!("{}: {e}", out_path.display()))?;
        println!("{} -> {}", out_name, out_path.display());
    }
    if refused {
        return Err(CliError::silent_runtime());
    }
    Ok(())
}

fn cmd_mix_create(
    archive_path: &str,
    files: &[String],
    encrypted: bool,
    digest: bool,
) -> CliResult<()> {
    let mut entries = Vec::with_capacity(files.len());
    for file in files {
        let data = read_file(file)?;
        let name = Path::new(file)
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| format!("{file}: no usable file name"))?;
        entries.push((name.to_string(), data));
    }
    if digest {
        // --digest implies encrypted; both flags together take this path.
        mix::create_encrypted_digest(Path::new(archive_path), &entries)
            .map_err(|e| format!("{archive_path}: {e}"))?;
    } else if encrypted {
        mix::create_encrypted(Path::new(archive_path), &entries)
            .map_err(|e| format!("{archive_path}: {e}"))?;
    } else {
        mix::create(Path::new(archive_path), &entries)
            .map_err(|e| format!("{archive_path}: {e}"))?;
    }
    println!("{}: {} files written", archive_path, entries.len());
    Ok(())
}

// ---------------------------------------------------------------------------
// meg
// ---------------------------------------------------------------------------

fn cmd_meg(args: &[String]) -> CliResult<()> {
    let Some(sub) = args.first() else {
        return Err(CliError::usage("meg needs a subcommand (list/extract)"));
    };
    let rest = &args[1..];
    match sub.as_str() {
        "list" => {
            reject_unknown_flags(rest, &[])?;
            let path = one_arg(rest, "meg list")?;
            let archive = open_meg(&path)?;
            println!("{path}: {} entries", archive.entries().len());
            for e in archive.entries() {
                println!("  {}  size {}  offset {}", e.name, e.size, e.offset);
            }
            Ok(())
        }
        "extract" => {
            let force = rest.iter().any(|a| a == "--force");
            let rest: Vec<String> = rest.iter().filter(|a| *a != "--force").cloned().collect();
            reject_unknown_flags(&rest, &[])?;
            if rest.len() != 2 {
                return Err(CliError::usage(
                    "meg extract needs [--force] <archive> <outdir>",
                ));
            }
            cmd_meg_extract(&rest[0], &rest[1], force)
        }
        other => Err(CliError::usage(format!("unknown meg subcommand '{other}'"))),
    }
}

fn open_meg(path: &str) -> Result<meg::MegArchive, String> {
    meg::MegArchive::open(Path::new(path)).map_err(|e| format!("{path}: {e}"))
}

/// Split a MEG entry name (backslash path; `/` also accepted) into safe
/// relative components. Rejects empty names and empty, `.` or `..`
/// components, so the joined path always stays inside the outdir.
fn meg_safe_components(name: &str) -> CliResult<Vec<String>> {
    let mut parts = Vec::new();
    for comp in name.split(['\\', '/']) {
        if comp.is_empty() || comp == "." || comp == ".." {
            return Err(CliError::runtime(format!(
                "meg extract: entry '{name}' has unsafe path component '{comp}'"
            )));
        }
        parts.push(comp.to_string());
    }
    if parts.is_empty() {
        return Err(CliError::runtime(format!(
            "meg extract: entry '{name}' has empty path"
        )));
    }
    Ok(parts)
}

fn cmd_meg_extract(archive_path: &str, outdir: &str, force: bool) -> CliResult<()> {
    let archive = open_meg(archive_path)?;
    // Validate every entry name before any write.
    let mut targets: Vec<(String, std::path::PathBuf)> = Vec::new();
    for entry in archive.entries() {
        let parts = meg_safe_components(&entry.name)?;
        let mut rel = std::path::PathBuf::new();
        for part in &parts {
            rel.push(part);
        }
        targets.push((entry.name.clone(), rel));
    }
    std::fs::create_dir_all(outdir).map_err(|e| format!("{outdir}: {e}"))?;

    let mut claimed = std::collections::HashSet::new();
    let mut refused = false;
    for (i, (name, rel)) in targets.iter().enumerate() {
        let out_path = Path::new(outdir).join(rel);
        if !claimed.insert(out_path.clone()) {
            eprintln!(
                "cncassets: {}: output collision (duplicate entry '{name}')",
                out_path.display()
            );
            refused = true;
            continue;
        }
        // Refuse symlinked or non-directory parent components (like
        // batch claim_output): writing through a symlink could escape
        // the outdir. Checked even with --force.
        let mut bad_parent = false;
        let mut probe = Path::new(outdir).to_path_buf();
        let parent_len = rel.components().count().saturating_sub(1);
        for comp in rel.components().take(parent_len) {
            probe.push(comp.as_os_str());
            match std::fs::symlink_metadata(&probe) {
                Ok(md) if md.file_type().is_symlink() => {
                    eprintln!(
                        "cncassets: {}: parent is a symlink (refusing to write through it)",
                        probe.display()
                    );
                    bad_parent = true;
                    break;
                }
                Ok(md) if !md.is_dir() => {
                    eprintln!("cncassets: {}: parent is not a directory", probe.display());
                    bad_parent = true;
                    break;
                }
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
                Err(e) => return Err(CliError::runtime(format!("{}: {e}", probe.display()))),
            }
        }
        if bad_parent {
            refused = true;
            continue;
        }
        match std::fs::symlink_metadata(&out_path) {
            Ok(md) if md.file_type().is_symlink() => {
                eprintln!(
                    "cncassets: {}: output is a symlink (refusing to write through it)",
                    out_path.display()
                );
                refused = true;
                continue;
            }
            Ok(md) if md.is_dir() => {
                eprintln!("cncassets: {}: output is a directory", out_path.display());
                refused = true;
                continue;
            }
            Ok(_) if !force => {
                eprintln!(
                    "cncassets: {}: already exists (use --force to overwrite)",
                    out_path.display()
                );
                refused = true;
                continue;
            }
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                return Err(CliError::runtime(format!("{}: {e}", out_path.display())));
            }
        }
        let data = archive
            .read_index(i)
            .ok_or_else(|| format!("{archive_path}: cannot read entry '{name}'"))?;
        if let Some(parent) = out_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("{}: {e}", parent.display()))?;
            }
        }
        if force {
            std::fs::write(&out_path, data).map_err(|e| format!("{}: {e}", out_path.display()))?;
        } else {
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&out_path)
                .map_err(|e| format!("{}: {e}", out_path.display()))?;
            use std::io::Write;
            file.write_all(data)
                .map_err(|e| format!("{}: {e}", out_path.display()))?;
        }
        println!("{name} -> {}", out_path.display());
    }
    if refused {
        return Err(CliError::silent_runtime());
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// map
// ---------------------------------------------------------------------------

const MAP_PLACEMENT_SECTIONS: &[&str] = &[
    "Terrain",
    "Overlay",
    "Smudge",
    "Infantry",
    "Units",
    "Structures",
    "Waypoints",
];

struct LoadedMap {
    map: cmap::Map,
    bin_status: &'static str,
    bin_cells: Option<usize>,
    bin_detail: Option<String>,
}

/// Load via `cnc_map::load`. An unsupported sibling BIN layout is not fatal:
/// fall back to `parse_ini` so info/dump can still report the INI and name
/// the BIN problem (dump choice: still dump INI, note on stdout, exit 0).
fn load_map(path: &str) -> CliResult<LoadedMap> {
    match cmap::load(Path::new(path)) {
        Ok(f) => {
            let (bin_status, bin_cells) = match &f.bin_cells {
                Some(cells) => ("decoded", Some(cells.len())),
                None => ("absent", None),
            };
            Ok(LoadedMap {
                map: f.map,
                bin_status,
                bin_cells,
                bin_detail: None,
            })
        }
        Err(e @ cmap::MapError::UnsupportedBinLayout { .. }) => {
            let detail = e.to_string();
            let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
            let map = cmap::parse_ini(&text).map_err(|e| format!("{path}: {e}"))?;
            Ok(LoadedMap {
                map,
                bin_status: "unsupported",
                bin_cells: None,
                bin_detail: Some(detail),
            })
        }
        Err(e) => Err(CliError::runtime(format!("{path}: {e}"))),
    }
}

fn json_opt_str(v: &Option<String>) -> String {
    match v {
        Some(s) => format!("\"{}\"", json_escape(s)),
        None => "null".to_string(),
    }
}

fn map_placements_json(map: &cmap::Map) -> String {
    MAP_PLACEMENT_SECTIONS
        .iter()
        .map(|name| format!("\"{name}\": {}", map.cell_placements(name).len()))
        .collect::<Vec<_>>()
        .join(", ")
}

fn map_bin_json(loaded: &LoadedMap) -> String {
    let cells = match loaded.bin_cells {
        Some(n) => n.to_string(),
        None => "null".to_string(),
    };
    format!(
        "{{\"status\": \"{}\", \"cells\": {}, \"detail\": {}}}",
        loaded.bin_status,
        cells,
        json_opt_str(&loaded.bin_detail)
    )
}

fn map_typed_json(path: &str, loaded: &LoadedMap) -> String {
    let m = &loaded.map;
    format!(
        "{{\"path\": \"{}\", \"name\": {}, \"player\": {}, \"author\": {}, \"x\": {}, \"y\": {}, \"width\": {}, \"height\": {}, \"theater\": \"{}\", \"section_count\": {}, \"placements\": {{{}}}, \"bin\": {}}}",
        json_escape(path),
        json_opt_str(&m.basic.name),
        json_opt_str(&m.basic.player),
        json_opt_str(&m.basic.author),
        m.info.x,
        m.info.y,
        m.info.width,
        m.info.height,
        json_escape(&m.info.theater),
        m.sections.len(),
        map_placements_json(m),
        map_bin_json(loaded),
    )
}

fn map_info_json(path: &str, loaded: &LoadedMap) -> String {
    map_typed_json(path, loaded)
}

fn map_dump_json(path: &str, loaded: &LoadedMap) -> String {
    let sections: Vec<String> = loaded
        .map
        .sections
        .iter()
        .map(|s| {
            let entries: Vec<String> = s
                .entries
                .iter()
                .map(|e| {
                    format!(
                        "{{\"key\": \"{}\", \"value\": \"{}\"}}",
                        json_escape(&e.key),
                        json_escape(&e.value)
                    )
                })
                .collect();
            format!(
                "{{\"name\": \"{}\", \"entries\": [{}]}}",
                json_escape(&s.name),
                entries.join(", ")
            )
        })
        .collect();
    let typed = map_typed_json(path, loaded);
    // Insert sections array before closing brace of typed object.
    let mut out = typed;
    out.pop();
    out.push_str(&format!(", \"sections\": [{}]}}", sections.join(", ")));
    out
}

fn cmd_map(args: &[String]) -> CliResult<()> {
    let Some(sub) = args.first() else {
        return Err(CliError::usage("map needs a subcommand (info/dump)"));
    };
    let rest = &args[1..];
    match sub.as_str() {
        "info" => {
            let (json, rest) = take_json_flag(rest);
            let path = one_arg(&rest, "map info")?;
            let loaded = load_map(&path)?;
            if json {
                println!("{}", map_info_json(&path, &loaded));
                return Ok(());
            }
            let m = &loaded.map;
            fn opt(v: &Option<String>) -> &str {
                v.as_deref().unwrap_or("(none)")
            }
            println!("{}: {}", path, opt(&m.basic.name));
            println!("  player: {}", opt(&m.basic.player));
            println!("  author: {}", opt(&m.basic.author));
            println!(
                "  X: {}  Y: {}  Width: {}  Height: {}  Theater: {}",
                m.info.x, m.info.y, m.info.width, m.info.height, m.info.theater
            );
            println!("  sections: {}", m.sections.len());
            for name in MAP_PLACEMENT_SECTIONS {
                println!("  {name}: {}", m.cell_placements(name).len());
            }
            match loaded.bin_status {
                "decoded" => {
                    println!("  BIN: decoded ({} cells)", loaded.bin_cells.unwrap_or(0))
                }
                "unsupported" => println!(
                    "  BIN: unsupported layout: {}",
                    loaded.bin_detail.as_deref().unwrap_or("")
                ),
                _ => println!("  BIN: absent"),
            }
            Ok(())
        }
        "dump" => {
            reject_unknown_flags(rest, &[])?;
            if rest.len() != 2 {
                return Err(CliError::usage("map dump needs <file.ini> <outdir>"));
            }
            cmd_map_dump(&rest[0], &rest[1])
        }
        other => Err(CliError::usage(format!("unknown map subcommand '{other}'"))),
    }
}

fn cmd_map_dump(path: &str, outdir: &str) -> CliResult<()> {
    let loaded = load_map(path)?;
    let out = Path::new(outdir);
    std::fs::create_dir_all(out).map_err(|e| format!("{outdir}: {e}"))?;
    let json_path = out.join("map.json");
    std::fs::write(&json_path, format!("{}\n", map_dump_json(path, &loaded)))
        .map_err(|e| format!("{}: {e}", json_path.display()))?;
    let mut ini = String::new();
    for (i, s) in loaded.map.sections.iter().enumerate() {
        if i > 0 {
            ini.push('\n');
        }
        ini.push_str(&format!("[{}]\n", s.name));
        for e in &s.entries {
            ini.push_str(&format!("{}={}\n", e.key, e.value));
        }
    }
    let txt_path = out.join("sections.txt");
    std::fs::write(&txt_path, ini).map_err(|e| format!("{}: {e}", txt_path.display()))?;
    println!(
        "{path}: dumped {} sections to {outdir} (map.json, sections.txt)",
        loaded.map.sections.len()
    );
    if loaded.bin_status == "unsupported" {
        println!(
            "note: BIN unsupported layout: {} (INI dumped; BIN not decoded)",
            loaded.bin_detail.as_deref().unwrap_or("")
        );
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// shp
// ---------------------------------------------------------------------------

fn cmd_shp(args: &[String]) -> CliResult<()> {
    let Some(sub) = args.first() else {
        return Err(CliError::usage(
            "shp needs a subcommand (info/render/build)",
        ));
    };
    let rest = &args[1..];
    match sub.as_str() {
        "info" => {
            let (json, rest) = take_json_flag(rest);
            let path = one_arg(&rest, "shp info")?;
            let bytes = read_file(&path)?;
            let shape = shp::decode(&bytes).map_err(|e| format!("{path}: {e}"))?;
            if json {
                println!("{{\"path\": \"{}\", \"format\": \"SHP\", \"width\": {}, \"height\": {}, \"frames\": {}}}", json_escape(&path), shape.width, shape.height, shape.frame_count());
            } else {
                println!(
                    "{path}: SHP {}x{}, {} frame(s)",
                    shape.width,
                    shape.height,
                    shape.frame_count()
                );
            }
            Ok(())
        }
        "render" => cmd_shp_render(rest),
        "build" => cmd_shp_build(rest),
        other => Err(CliError::usage(format!("unknown shp subcommand '{other}'"))),
    }
}

fn cmd_shp_render(args: &[String]) -> CliResult<()> {
    let (palette_flag, rest) = take_flag("--palette", args)?;
    // --frame N / --all; default --frame 0.
    let mut all = false;
    let mut frame: usize = 0;
    let mut rest_final = Vec::new();
    let mut i = 0;
    while i < rest.len() {
        match rest[i].as_str() {
            "--all" => all = true,
            "--frame" => {
                let v = rest
                    .get(i + 1)
                    .filter(|v| !v.starts_with("--"))
                    .ok_or_else(|| CliError::usage("--frame needs a value"))?;
                frame = v
                    .parse()
                    .map_err(|_| CliError::usage(format!("bad --frame value '{v}'")))?;
                i += 1;
            }
            other if other.starts_with("--") => {
                return Err(CliError::usage(format!("unknown flag '{other}'")))
            }
            other => rest_final.push(other.to_string()),
        }
        i += 1;
    }
    if rest_final.len() != 2 {
        return Err(CliError::usage(
            "shp render needs <file> [--frame N=0|--all] [--palette <pal>] <out.png|outdir>",
        ));
    }
    let (file, out) = (&rest_final[0], &rest_final[1]);

    let bytes = read_file(file)?;
    let shape = shp::decode(&bytes).map_err(|e| format!("{file}: {e}"))?;
    let palette = match palette_flag {
        Some(p) => load_palette(&p)?,
        None => {
            eprintln!("note: no palette embedded and none given; using grayscale ramp");
            imaging::grayscale_palette()
        }
    };

    let out_path = Path::new(out);
    let frames: Vec<usize> = if all {
        (0..shape.frame_count()).collect()
    } else {
        if frame >= shape.frame_count() {
            return Err(CliError::runtime(format!(
                "frame {} out of range ({})",
                frame,
                shape.frame_count()
            )));
        }
        vec![frame]
    };

    // Single frame to a file path, many frames (or --all) into a directory.
    if frames.len() == 1 && out_path.extension().is_some() {
        let img = shape.render(frames[0], &palette);
        img.save(out_path)
            .map_err(|e| format!("{}: {e}", out_path.display()))?;
        println!("frame {} -> {}", frames[0], out_path.display());
    } else {
        std::fs::create_dir_all(out_path).map_err(|e| format!("{out}: {e}"))?;
        for f in frames {
            let img = shape.render(f, &palette);
            let dest = out_path.join(format!("{:04}.png", f));
            img.save(&dest)
                .map_err(|e| format!("{}: {e}", dest.display()))?;
            println!("frame {} -> {}", f, dest.display());
        }
    }
    Ok(())
}

/// Load one `shp build` / `vqa encode` frame image. `cnc_imaging::load_image`
/// covers PNG (via the `png` crate, CRC/Adler checked there), PCX, TGA and BMP.
/// Any failure is a named runtime error.
fn load_shp_frame(path: &str) -> Result<imaging::Image, String> {
    let bytes = read_file(path)?;
    imaging::load_image(&bytes, path).map_err(|e| format!("{path}: {e}"))
}

fn cmd_shp_build(args: &[String]) -> CliResult<()> {
    let (palette_flag, rest) = take_flag("--palette", args)?;
    reject_unknown_flags(&rest, &[])?;
    let Some(palette_path) = palette_flag else {
        return Err(CliError::usage(
            "shp build needs --palette <pal>: usage: cncassets shp build <out.shp> --palette <pal> <frame1> [frame2...]",
        ));
    };
    if rest.len() < 2 {
        return Err(CliError::usage(
            "shp build needs <out.shp> --palette <pal> <frame1> [frame2...]",
        ));
    }
    let out = &rest[0];
    let frame_paths = &rest[1..];
    let palette = load_palette(&palette_path)?;

    let mut dims: Option<(u32, u32)> = None;
    let mut frames: Vec<shp::ShapeFrame> = Vec::with_capacity(frame_paths.len());
    for path in frame_paths {
        let img = load_shp_frame(path)?;
        match dims {
            None => {
                if img.width > u16::MAX as u32 || img.height > u16::MAX as u32 {
                    return Err(CliError::runtime(format!(
                        "{path}: frame dimensions {}x{} exceed SHP u16 header field",
                        img.width, img.height
                    )));
                }
                dims = Some((img.width, img.height));
            }
            Some((w, h)) if img.width != w || img.height != h => {
                return Err(CliError::runtime(format!(
                    "{path}: frame dimensions {}x{} do not match first frame {}x{}",
                    img.width, img.height, w, h
                )));
            }
            _ => {}
        }
        let expected = (img.width as usize)
            .checked_mul(img.height as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or_else(|| CliError::runtime(format!("{path}: frame dimensions overflow")))?;
        if img.rgba.len() != expected {
            return Err(CliError::runtime(format!(
                "{path}: frame RGBA length {} != expected {} for {}x{}",
                img.rgba.len(),
                expected,
                img.width,
                img.height
            )));
        }
        frames.push(shp::ShapeFrame {
            remap: None,
            indices: imaging::quantize_nearest(&img.rgba, &palette),
        });
    }
    let (width, height) = dims.unwrap_or((0, 0));
    let shape = shp::Shape {
        width: width as u16,
        height: height as u16,
        frames,
    };
    // Encode before creating the output file, so an encode error leaves
    // no partial .shp behind.
    let bytes = shp::encode(&shape).map_err(|e| format!("{out}: {e}"))?;
    std::fs::write(out, &bytes).map_err(|e| format!("{out}: {e}"))?;
    println!(
        "{out}: SHP {}x{}, {} frame(s)",
        shape.width,
        shape.height,
        shape.frame_count()
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// aud
// ---------------------------------------------------------------------------

fn cmd_aud(args: &[String]) -> CliResult<()> {
    let Some(sub) = args.first() else {
        return Err(CliError::usage(
            "aud needs a subcommand (info/decode/encode)",
        ));
    };
    let rest = &args[1..];
    match sub.as_str() {
        "info" => {
            let (json, rest) = take_json_flag(rest);
            let path = one_arg(&rest, "aud info")?;
            let bytes = read_file(&path)?;
            let audio = cnc_aud::Audio::decode(&bytes).map_err(|e| format!("{path}: {e:?}"))?;
            let samples = audio.samples.len() / audio.channels.max(1) as usize;
            if json {
                println!("{{\"path\": \"{}\", \"format\": \"AUD\", \"sample_rate\": {}, \"channels\": {}, \"samples\": {}}}", json_escape(&path), audio.sample_rate, audio.channels, samples);
            } else {
                println!(
                    "{path}: AUD {} Hz, {} channel(s), {} samples",
                    audio.sample_rate, audio.channels, samples
                );
            }
            Ok(())
        }
        "decode" => {
            reject_unknown_flags(rest, &[])?;
            if rest.len() != 2 {
                return Err(CliError::usage("aud decode needs <file> <out.wav>"));
            }
            let bytes = read_file(&rest[0])?;
            let audio =
                cnc_aud::Audio::decode(&bytes).map_err(|e| format!("{}: {e:?}", rest[0]))?;
            cnc_aud::write_wav(Path::new(&rest[1]), &audio)
                .map_err(|e| format!("{}: {e}", rest[1]))?;
            println!("{} -> {}", rest[0], rest[1]);
            Ok(())
        }
        "encode" => {
            let (codec_flag, rest) = take_flag("--codec", rest)?;
            reject_unknown_flags(&rest, &[])?;
            let codec = codec_flag.as_deref().unwrap_or("pcm");
            if !matches!(codec, "pcm" | "ima" | "westwood") {
                return Err(CliError::usage(format!(
                    "unknown codec '{codec}' for aud encode (expected pcm, ima, or westwood)"
                )));
            }
            if rest.len() != 2 {
                return Err(CliError::usage(
                    "aud encode needs [--codec pcm|ima|westwood] <in.wav> <out.aud>",
                ));
            }
            let bytes = read_file(&rest[0])?;
            let audio = cnc_aud::decode_wav(&bytes).map_err(|e| format!("{}: {e}", rest[0]))?;
            let encoded = match codec {
                "ima" => cnc_aud::encode_ima(&audio),
                "westwood" => cnc_aud::encode_westwood(&audio),
                _ => cnc_aud::encode_pcm(&audio),
            }
            .map_err(|e| format!("{}: {e}", rest[0]))?;
            std::fs::write(&rest[1], &encoded).map_err(|e| format!("{}: {e}", rest[1]))?;
            println!("{} -> {}", rest[0], rest[1]);
            Ok(())
        }
        other => Err(CliError::usage(format!("unknown aud subcommand '{other}'"))),
    }
}

// ---------------------------------------------------------------------------
// vqa / wsa
// ---------------------------------------------------------------------------

fn cmd_vqa(args: &[String]) -> CliResult<()> {
    let Some(sub) = args.first() else {
        return Err(CliError::usage(
            "vqa needs a subcommand (info/decode/encode)",
        ));
    };
    let rest = &args[1..];
    match sub.as_str() {
        "info" => {
            let (json, rest) = take_json_flag(rest);
            let path = one_arg(&rest, "vqa info")?;
            let bytes = read_file(&path)?;
            if json {
                let v = cnc_vqa::decode_vqa(&bytes).map_err(|e| format!("VQA: {e}"))?;
                let a = &v.animation;
                println!("{{\"path\": \"{}\", \"format\": \"VQA\", \"width\": {}, \"height\": {}, \"fps\": {:.2}, \"frames\": {}, \"palette\": {}, \"audio\": {}}}", json_escape(&path), a.width, a.height, a.fps, a.frames.len(), a.palette.is_some(), v.audio.is_some());
            } else {
                println!("{path}: {}", describe_vqa(&bytes)?);
            }
            Ok(())
        }
        "decode" => {
            let (palette_flag, rest) = take_flag("--palette", rest)?;
            let (audio_flag, rest) = take_flag("--audio", &rest)?;
            let (mux_flag, rest) = take_flag("--mux", &rest)?;
            reject_unknown_flags(&rest, &[])?;
            if rest.len() != 2 {
                return Err(CliError::usage(
                    "vqa decode needs <file> <outdir> [--palette <pal>] [--audio <out.wav>] [--mux <out.mp4>]",
                ));
            }
            decode_vqa_to_dir(
                &rest[0],
                Path::new(&rest[1]),
                palette_flag.as_deref(),
                audio_flag.as_deref(),
                mux_flag.as_deref(),
            )
        }
        "encode" => cmd_vqa_encode(rest),
        other => Err(CliError::usage(format!("unknown vqa subcommand '{other}'"))),
    }
}

/// Load every frame image in `framesdir`, sorted by filename, quantized
/// against `palette` like `shp build`. Returns (width, height, frames).
fn load_frames_dir(framesdir: &str, palette: &[u8; 768]) -> CliResult<(u32, u32, Vec<Vec<u8>>)> {
    let mut paths: Vec<std::path::PathBuf> = Vec::new();
    let entries = std::fs::read_dir(framesdir).map_err(|e| format!("{framesdir}: {e}"))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("{framesdir}: {e}"))?;
        let is_file = entry.file_type().map(|t| t.is_file()).unwrap_or(false);
        if is_file {
            paths.push(entry.path());
        }
    }
    paths.sort_by(|a, b| {
        a.file_name()
            .unwrap_or_default()
            .cmp(b.file_name().unwrap_or_default())
    });
    if paths.is_empty() {
        return Err(CliError::runtime(format!(
            "{framesdir}: no frame images found"
        )));
    }
    let mut dims: Option<(u32, u32)> = None;
    let mut frames: Vec<Vec<u8>> = Vec::with_capacity(paths.len());
    for path in &paths {
        let path_str = path.to_string_lossy().into_owned();
        let img = load_shp_frame(&path_str)?;
        match dims {
            None => dims = Some((img.width, img.height)),
            Some((w, h)) if img.width != w || img.height != h => {
                return Err(CliError::runtime(format!(
                    "{path_str}: frame dimensions {}x{} do not match first frame {}x{}",
                    img.width, img.height, w, h
                )));
            }
            _ => {}
        }
        let expected = (img.width as usize)
            .checked_mul(img.height as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or_else(|| CliError::runtime(format!("{path_str}: frame dimensions overflow")))?;
        if img.rgba.len() != expected {
            return Err(CliError::runtime(format!(
                "{path_str}: frame RGBA length {} != expected {} for {}x{}",
                img.rgba.len(),
                expected,
                img.width,
                img.height
            )));
        }
        frames.push(imaging::quantize_nearest(&img.rgba, palette));
    }
    let (width, height) = dims.unwrap_or((0, 0));
    Ok((width, height, frames))
}

/// True when any palette channel has either low bit set. VQA stores
/// palette entries at 6-bit precision, so such values lose their low bits.
fn palette_has_low_bits(palette: &[u8; 768]) -> bool {
    palette.iter().any(|&v| v & 0b11 != 0)
}

fn cmd_vqa_encode(args: &[String]) -> CliResult<()> {
    let (palette_flag, rest) = take_flag("--palette", args)?;
    let (fps_flag, rest) = take_flag("--fps", &rest)?;
    reject_unknown_flags(&rest, &[])?;
    let Some(palette_path) = palette_flag else {
        return Err(CliError::usage(
            "vqa encode needs --palette <pal>: usage: cncassets vqa encode <framesdir> <out.vqa> --palette <pal> [--fps N]",
        ));
    };
    if rest.len() != 2 {
        return Err(CliError::usage(
            "vqa encode needs <framesdir> <out.vqa> --palette <pal> [--fps N]",
        ));
    }
    let fps: f64 = match &fps_flag {
        Some(v) => v
            .parse()
            .map_err(|_| CliError::usage(format!("bad --fps value '{v}'")))?,
        None => 15.0,
    };
    let palette = load_palette(&palette_path)?;
    if palette_has_low_bits(&palette) {
        eprintln!(
            "warning: palette truncated to 6-bit: palette has low-2-bits set on a channel; low bits will be dropped"
        );
    }
    let (width, height, frames) = load_frames_dir(&rest[0], &palette)?;
    let anim = cnc_vqa::Animation {
        width,
        height,
        fps,
        frames,
        palette: Some(palette),
        frame_palettes: Vec::new(),
    };
    let frame_count = anim.frames.len();
    // Encode before creating the output file, so an encode error leaves
    // no partial .vqa behind.
    let bytes = cnc_vqa::encode_vqa(&anim).map_err(|e| format!("{}: {e}", rest[1]))?;
    std::fs::write(&rest[1], &bytes).map_err(|e| format!("{}: {e}", rest[1]))?;
    println!(
        "{}: VQA {}x{}, {} frame(s)",
        rest[1], width, height, frame_count
    );
    Ok(())
}

fn cmd_wsa_encode(args: &[String]) -> CliResult<()> {
    let (palette_flag, rest) = take_flag("--palette", args)?;
    reject_unknown_flags(&rest, &[])?;
    let Some(palette_path) = palette_flag else {
        return Err(CliError::usage(
            "wsa encode needs --palette <pal>: usage: cncassets wsa encode <framesdir> <out.wsa> --palette <pal>",
        ));
    };
    if rest.len() != 2 {
        return Err(CliError::usage(
            "wsa encode needs <framesdir> <out.wsa> --palette <pal>",
        ));
    }
    let palette = load_palette(&palette_path)?;
    let (width, height, frames) = load_frames_dir(&rest[0], &palette)?;
    let anim = cnc_vqa::Animation {
        width,
        height,
        fps: 15.0,
        frames,
        palette: Some(palette),
        frame_palettes: Vec::new(),
    };
    let frame_count = anim.frames.len();
    let bytes = cnc_vqa::encode_wsa(&anim).map_err(|e| format!("{}: {e}", rest[1]))?;
    std::fs::write(&rest[1], &bytes).map_err(|e| format!("{}: {e}", rest[1]))?;
    println!(
        "{}: WSA {}x{}, {} frame(s)",
        rest[1], width, height, frame_count
    );
    Ok(())
}

fn decode_vqa_to_dir(
    file: &str,
    outdir: &Path,
    palette_flag: Option<&str>,
    audio_flag: Option<&str>,
    mux_flag: Option<&str>,
) -> CliResult<()> {
    let bytes = read_file(file)?;
    let vqa = cnc_vqa::decode_vqa(&bytes).map_err(|e| format!("{file}: {e}"))?;
    let anim = &vqa.animation;

    let palette: [u8; 768] = match (anim.palette, palette_flag) {
        (Some(p), _) => p,
        (None, Some(p)) => load_palette(p)?,
        (None, None) => {
            eprintln!("note: no palette embedded and none given; using grayscale ramp");
            imaging::grayscale_palette()
        }
    };

    std::fs::create_dir_all(outdir).map_err(|e| format!("{}: {e}", outdir.display()))?;
    let total = anim.frames.len();
    for (i, f) in anim.frames.iter().enumerate() {
        let frame_pal = anim.frame_palette(i, Some(palette)).unwrap_or(palette);
        let img = imaging::Image::from_indices(anim.width, anim.height, f, &frame_pal, None);
        let dest = outdir.join(format!("{:04}.png", i));
        img.save(&dest)
            .map_err(|e| format!("{}: {e}", dest.display()))?;
        // Stderr progress every 50 frames; silent for short clips (<50).
        if total >= 50 && (i + 1) % 50 == 0 {
            eprintln!("frame {}/{total}", i + 1);
        }
    }
    println!(
        "{file}: {} frames written to {}",
        anim.frames.len(),
        outdir.display()
    );

    let mut mux_audio: Option<std::path::PathBuf> = None;
    if let Some(dest) = audio_flag {
        match &vqa.audio {
            Some(a) => {
                let audio = cnc_aud::Audio::new(a.sample_rate, a.channels, a.samples.clone());
                cnc_aud::write_wav(Path::new(dest), &audio).map_err(|e| format!("{dest}: {e}"))?;
                mux_audio = Some(std::path::PathBuf::from(dest));
            }
            None => return Err(CliError::runtime(format!("{file}: no audio stream"))),
        }
        println!("audio -> {dest}");
    }
    if let Some(dest) = mux_flag {
        if mux_audio.is_none() {
            if let Some(a) = &vqa.audio {
                let p = outdir.join("audio.wav");
                let audio = cnc_aud::Audio::new(a.sample_rate, a.channels, a.samples.clone());
                cnc_aud::write_wav(&p, &audio).map_err(|e| format!("{}: {e}", p.display()))?;
                mux_audio = Some(p);
            }
        }
        mux_vqa(outdir, anim.fps, mux_audio.as_deref(), Path::new(dest))?;
        println!("mux -> {dest}");
    }
    Ok(())
}

/// ffmpeg binary for `--mux`: CNC_FFMPEG env var overrides, else `ffmpeg` on PATH.
fn ffmpeg_bin() -> String {
    match std::env::var("CNC_FFMPEG") {
        Ok(v) if !v.trim().is_empty() => v,
        _ => "ffmpeg".to_string(),
    }
}

fn format_fps(fps: f64) -> String {
    let fps = if fps > 0.0 { fps } else { 15.0 };
    if fps.fract() == 0.0 {
        format!("{}", fps as i64)
    } else {
        let s = format!("{fps:.3}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

fn mux_vqa(outdir: &Path, fps: f64, audio: Option<&Path>, dest: &Path) -> CliResult<()> {
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
    }
    let bin = ffmpeg_bin();
    let pattern = outdir.join("%04d.png");
    let mut cmd = std::process::Command::new(&bin);
    cmd.arg("-y")
        .arg("-framerate")
        .arg(format_fps(fps))
        .arg("-i")
        .arg(&pattern);
    if let Some(a) = audio {
        cmd.arg("-i").arg(a);
    }
    cmd.arg("-c:v")
        .arg("libx264")
        .arg("-pix_fmt")
        .arg("yuv420p")
        .arg("-map")
        .arg("0:v:0");
    if audio.is_some() {
        cmd.arg("-map").arg("1:a:0").arg("-c:a").arg("aac");
    }
    cmd.arg(dest);
    match cmd.output() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(CliError::runtime(format!(
            "ffmpeg not found (looked for '{bin}'; set CNC_FFMPEG to override); frames kept in {}",
            outdir.display()
        ))),
        Err(e) => Err(CliError::runtime(format!(
            "ffmpeg: cannot run '{bin}': {e}; frames kept in {}",
            outdir.display()
        ))),
        Ok(out) if out.status.success() => Ok(()),
        Ok(out) => {
            let stderr = String::from_utf8_lossy(&out.stderr);
            let tail: Vec<&str> = stderr.lines().rev().take(5).collect();
            let tail = tail.into_iter().rev().collect::<Vec<_>>().join("\n");
            Err(CliError::runtime(format!(
                "ffmpeg failed ({}): {tail}; frames kept in {}",
                out.status,
                outdir.display()
            )))
        }
    }
}

fn cmd_wsa(args: &[String]) -> CliResult<()> {
    let Some(sub) = args.first() else {
        return Err(CliError::usage("wsa needs a subcommand (decode/encode)"));
    };
    let rest = &args[1..];
    match sub.as_str() {
        "decode" => {
            let (palette_flag, rest) = take_flag("--palette", rest)?;
            reject_unknown_flags(&rest, &[])?;
            if rest.len() != 2 {
                return Err(CliError::usage(
                    "wsa decode needs <file> [--palette <pal>] <outdir>",
                ));
            }
            decode_wsa_to_dir(&rest[0], Path::new(&rest[1]), palette_flag.as_deref())
        }
        "encode" => cmd_wsa_encode(rest),
        other => Err(CliError::usage(format!("unknown wsa subcommand '{other}'"))),
    }
}

fn decode_wsa_to_dir(file: &str, outdir: &Path, palette_flag: Option<&str>) -> CliResult<()> {
    let bytes = read_file(file)?;
    let anim = cnc_vqa::decode_wsa(&bytes).map_err(|e| format!("{file}: {e}"))?;
    let palette = match (anim.palette, palette_flag) {
        (Some(p), _) => p,
        (None, Some(p)) => load_palette(p)?,
        (None, None) => {
            eprintln!("note: WSA has no embedded palette; using grayscale ramp");
            imaging::grayscale_palette()
        }
    };
    std::fs::create_dir_all(outdir).map_err(|e| format!("{}: {e}", outdir.display()))?;
    let total = anim.frames.len();
    for (i, img) in anim.render_rgba(&palette).iter().enumerate() {
        let dest = outdir.join(format!("{:04}.png", i));
        let conv = imaging::Image::from_rgba(img.width, img.height, img.rgba.clone())
            .map_err(|e| format!("{e:?}"))?;
        conv.save(&dest)
            .map_err(|e| format!("{}: {e}", dest.display()))?;
        if total >= 50 && (i + 1) % 50 == 0 {
            eprintln!("frame {}/{total}", i + 1);
        }
    }
    println!(
        "{file}: {} frames written to {}",
        anim.frames.len(),
        outdir.display()
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// img
// ---------------------------------------------------------------------------

fn cmd_img(args: &[String]) -> CliResult<()> {
    let Some(sub) = args.first() else {
        return Err(CliError::usage("img needs a subcommand (info/convert)"));
    };
    let rest = &args[1..];
    match sub.as_str() {
        "info" => {
            let (json, rest) = take_json_flag(rest);
            let path = one_arg(&rest, "img info")?;
            let bytes = read_file(&path)?;
            let img = imaging::load_image(&bytes, &path).map_err(|e| format!("{path}: {e:?}"))?;
            if json {
                println!(
                    "{{\"path\": \"{}\", \"format\": \"image\", \"width\": {}, \"height\": {}}}",
                    json_escape(&path),
                    img.width,
                    img.height
                );
            } else {
                println!("{path}: {}x{} RGBA", img.width, img.height);
            }
            Ok(())
        }
        "convert" => {
            reject_unknown_flags(rest, &[])?;
            if rest.len() != 2 {
                return Err(CliError::usage(
                    "img convert needs <in> <out.{png,tga,bmp,ppm}>",
                ));
            }
            let bytes = read_file(&rest[0])?;
            let img =
                imaging::load_image(&bytes, &rest[0]).map_err(|e| format!("{}: {e:?}", rest[0]))?;
            img.save(Path::new(&rest[1]))
                .map_err(|e| format!("{}: {e}", rest[1]))?;
            println!("{} -> {}", rest[0], rest[1]);
            Ok(())
        }
        other => Err(CliError::usage(format!("unknown img subcommand '{other}'"))),
    }
}

// ---------------------------------------------------------------------------
// pal
// ---------------------------------------------------------------------------

fn pal_unique_colours(bytes: &[u8]) -> usize {
    let mut seen = std::collections::HashSet::new();
    for triple in bytes.chunks_exact(3) {
        seen.insert([triple[0], triple[1], triple[2]]);
    }
    seen.len()
}

fn validate_pal768(path: &str, bytes: &[u8]) -> CliResult<()> {
    if bytes.len() != 768 {
        return Err(CliError::runtime(format!(
            "{path}: PAL must be exactly 768 bytes (got {})",
            bytes.len()
        )));
    }
    Ok(())
}

fn parse_pal_text(text: &str) -> Result<[u8; 768], String> {
    let mut pal = [0u8; 768];
    let mut n = 0usize;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() != 3 {
            return Err(format!(
                "bad palette line '{line}': expected 'R G B' decimal 0-255"
            ));
        }
        if n >= 256 {
            return Err("text palette has more than 256 triplets".to_string());
        }
        for (i, part) in parts.iter().enumerate() {
            let v: u8 = part.parse().map_err(|_| {
                format!("bad palette line '{line}': expected 'R G B' decimal 0-255")
            })?;
            pal[n * 3 + i] = v;
        }
        n += 1;
    }
    if n != 256 {
        return Err(format!("text palette needs exactly 256 triplets (got {n})"));
    }
    Ok(pal)
}

/// Merge policy: per index, take `b` where `a` is [0,0,0] (black/unset),
/// else take `a`.
fn merge_palettes(a: &[u8; 768], b: &[u8; 768]) -> [u8; 768] {
    let mut out = [0u8; 768];
    for i in 0..256 {
        let src = if a[i * 3..i * 3 + 3] == [0, 0, 0] {
            b
        } else {
            a
        };
        out[i * 3..i * 3 + 3].copy_from_slice(&src[i * 3..i * 3 + 3]);
    }
    out
}

/// Parse a remap map file: exactly 256 whitespace-separated integers
/// 0-255 (blank lines and `#` comments ignored). Permutation or any
/// substitution is accepted; duplicates allowed.
fn parse_remap_map(text: &str) -> Result<[u8; 256], String> {
    let mut map = [0u8; 256];
    let mut n = 0usize;
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("");
        for tok in line.split_whitespace() {
            if n >= 256 {
                return Err(format!(
                    "remap map has more than 256 entries (extra '{tok}')"
                ));
            }
            let v: i64 = tok
                .parse()
                .map_err(|_| format!("bad remap entry '{tok}': expected integer 0-255"))?;
            if !(0..=255).contains(&v) {
                return Err(format!("remap entry '{tok}' out of range 0-255"));
            }
            map[n] = v as u8;
            n += 1;
        }
    }
    if n != 256 {
        return Err(format!("remap map needs exactly 256 entries (got {n})"));
    }
    Ok(map)
}

/// Remap policy: output index `i` takes `pal[map[i]]`.
fn apply_remap(pal: &[u8; 768], map: &[u8; 256]) -> [u8; 768] {
    let mut out = [0u8; 768];
    for i in 0..256 {
        let src = map[i] as usize;
        out[i * 3..i * 3 + 3].copy_from_slice(&pal[src * 3..src * 3 + 3]);
    }
    out
}

fn cmd_pal(args: &[String]) -> CliResult<()> {
    let Some(sub) = args.first() else {
        return Err(CliError::usage(
            "pal needs a subcommand (info/convert/merge/remap)",
        ));
    };
    let rest = &args[1..];
    match sub.as_str() {
        "info" => {
            let (json, rest) = take_json_flag(rest);
            let path = one_arg(&rest, "pal info")?;
            let bytes = read_file(&path)?;
            validate_pal768(&path, &bytes)?;
            let unique = pal_unique_colours(&bytes);
            if json {
                println!("{{\"path\": \"{}\", \"format\": \"PAL\", \"size\": 768, \"colours\": 256, \"unique_colours\": {}}}", json_escape(&path), unique);
            } else {
                println!("{path}: PAL 768 bytes, 256 colours, {unique} unique");
            }
            Ok(())
        }
        "convert" => {
            reject_unknown_flags(rest, &[])?;
            if rest.len() != 2 {
                return Err(CliError::usage(
                    "pal convert needs <in> <out> (.pal<->.txt)",
                ));
            }
            let (inp, outp) = (&rest[0], &rest[1]);
            let in_ext = Path::new(inp)
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let out_ext = Path::new(outp)
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let bytes = read_file(inp)?;
            if out_ext == "pal" && in_ext == "pal" {
                validate_pal768(inp, &bytes)?;
                let mut pal = [0u8; 768];
                pal.copy_from_slice(&bytes);
                imaging::write_pal(Path::new(outp), &pal).map_err(|e| format!("{outp}: {e}"))?;
            } else if out_ext == "pal" {
                let text = String::from_utf8(bytes)
                    .map_err(|_| format!("{inp}: text palette is not valid UTF-8"))?;
                let pal = parse_pal_text(&text).map_err(|e| format!("{inp}: {e}"))?;
                imaging::write_pal(Path::new(outp), &pal).map_err(|e| format!("{outp}: {e}"))?;
            } else if out_ext == "txt" {
                validate_pal768(inp, &bytes)?;
                let mut text = String::with_capacity(256 * 12);
                for triple in bytes.chunks_exact(3) {
                    text.push_str(&format!("{} {} {}\n", triple[0], triple[1], triple[2]));
                }
                std::fs::write(outp, text).map_err(|e| format!("{outp}: {e}"))?;
            } else {
                return Err(CliError::runtime(format!(
                    "pal convert: unsupported conversion .{in_ext} -> .{out_ext} (use .pal<->.txt)"
                )));
            }
            println!("{inp} -> {outp}");
            Ok(())
        }
        "merge" => {
            reject_unknown_flags(rest, &[])?;
            if rest.len() != 3 {
                return Err(CliError::usage("pal merge needs <a.pal> <b.pal> <out.pal>"));
            }
            let a_bytes = read_file(&rest[0])?;
            validate_pal768(&rest[0], &a_bytes)?;
            let b_bytes = read_file(&rest[1])?;
            validate_pal768(&rest[1], &b_bytes)?;
            let mut a = [0u8; 768];
            a.copy_from_slice(&a_bytes);
            let mut b = [0u8; 768];
            b.copy_from_slice(&b_bytes);
            let merged = merge_palettes(&a, &b);
            imaging::write_pal(Path::new(&rest[2]), &merged)
                .map_err(|e| format!("{}: {e}", rest[2]))?;
            println!("{} + {} -> {}", rest[0], rest[1], rest[2]);
            Ok(())
        }
        "remap" => {
            reject_unknown_flags(rest, &[])?;
            if rest.len() != 3 {
                return Err(CliError::usage("pal remap needs <pal> <map.txt> <out.pal>"));
            }
            let pal_bytes = read_file(&rest[0])?;
            validate_pal768(&rest[0], &pal_bytes)?;
            let mut pal = [0u8; 768];
            pal.copy_from_slice(&pal_bytes);
            let map_bytes = read_file(&rest[1])?;
            let map_text = String::from_utf8(map_bytes)
                .map_err(|_| format!("{}: remap map is not valid UTF-8", rest[1]))?;
            let map = parse_remap_map(&map_text).map_err(|e| format!("{}: {e}", rest[1]))?;
            let out = apply_remap(&pal, &map);
            imaging::write_pal(Path::new(&rest[2]), &out)
                .map_err(|e| format!("{}: {e}", rest[2]))?;
            println!("{} + {} -> {}", rest[0], rest[1], rest[2]);
            Ok(())
        }
        other => Err(CliError::usage(format!("unknown pal subcommand '{other}'"))),
    }
}

// ---------------------------------------------------------------------------
// tileset
// ---------------------------------------------------------------------------

fn cmd_tileset(args: &[String]) -> CliResult<()> {
    let Some(sub) = args.first() else {
        return Err(CliError::usage(
            "tileset needs a subcommand (info/render/dump)",
        ));
    };
    let rest = &args[1..];
    match sub.as_str() {
        "info" => {
            let (json, rest) = take_json_flag(rest);
            let path = one_arg(&rest, "tileset info")?;
            let bytes = read_file(&path)?;
            let ts = cnc_tileset::decode(&bytes).map_err(|e| format!("{path}: {e}"))?;
            let layout = if ts.red_alert { "RA" } else { "TD" };
            if json {
                println!("{{\"path\": \"{}\", \"format\": \"Tileset\", \"layout\": \"{layout}\", \"red_alert\": {}, \"width\": {}, \"height\": {}, \"count\": {}, \"images\": {}, \"map_width\": {}, \"map_height\": {}}}", json_escape(&path), ts.red_alert, ts.width, ts.height, ts.count, ts.images.len(), ts.map_width, ts.map_height);
            } else {
                println!(
                    "{path}: {} tileset ({}x{} icons, {} cells, {} images{})",
                    if ts.red_alert { "Red Alert" } else { "C&C TD" },
                    ts.width,
                    ts.height,
                    ts.count,
                    ts.images.len(),
                    if ts.red_alert {
                        format!(", map {}x{}", ts.map_width, ts.map_height)
                    } else {
                        String::new()
                    }
                );
            }
            Ok(())
        }
        "render" => {
            let (palette_flag, rest) = take_flag("--palette", rest)?;
            reject_unknown_flags(&rest, &[])?;
            if rest.len() != 2 {
                return Err(CliError::usage(
                    "tileset render needs <file> [--palette <pal>] <out.png>",
                ));
            }
            let bytes = read_file(&rest[0])?;
            let ts = cnc_tileset::decode(&bytes).map_err(|e| format!("{}: {e}", rest[0]))?;
            let palette = match palette_flag {
                Some(p) => load_palette(&p)?,
                None => {
                    eprintln!("note: no palette given; using grayscale ramp");
                    imaging::grayscale_palette()
                }
            };
            let img = ts.render(&palette).ok_or_else(|| {
                CliError::runtime(format!(
                    "{}: tileset render produced no image (dimensions too large)",
                    rest[0]
                ))
            })?;
            img.save(Path::new(&rest[1]))
                .map_err(|e| format!("{}: {e}", rest[1]))?;
            println!("{} -> {}", rest[0], rest[1]);
            Ok(())
        }
        "dump" => {
            reject_unknown_flags(rest, &[])?;
            if rest.len() != 2 {
                return Err(CliError::usage("tileset dump needs <file> <outdir>"));
            }
            let bytes = read_file(&rest[0])?;
            let ts = cnc_tileset::decode(&bytes).map_err(|e| format!("{}: {e}", rest[0]))?;
            let outdir = Path::new(&rest[1]);
            std::fs::create_dir_all(outdir).map_err(|e| format!("{}: {e}", rest[1]))?;
            let join_nums = |v: &[u8]| {
                v.iter()
                    .map(|n| n.to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let json = format!("{{\"layout\": \"{}\", \"red_alert\": {}, \"width\": {}, \"height\": {}, \"count\": {}, \"images\": {}, \"map_width\": {}, \"map_height\": {}, \"map\": [{}], \"color_map\": [{}]}}\n", if ts.red_alert { "RA" } else { "TD" }, ts.red_alert, ts.width, ts.height, ts.count, ts.images.len(), ts.map_width, ts.map_height, join_nums(&ts.map), join_nums(&ts.color_map));
            let json_path = outdir.join("tileset.json");
            std::fs::write(&json_path, json)
                .map_err(|e| format!("{}: {e}", json_path.display()))?;
            let mut map_text = String::new();
            if ts.map_width > 0 {
                for row in ts.map.chunks(ts.map_width) {
                    map_text.push_str(
                        &row.iter()
                            .map(|n| n.to_string())
                            .collect::<Vec<_>>()
                            .join(" "),
                    );
                    map_text.push('\n');
                }
            } else {
                map_text.push_str(
                    &ts.map
                        .iter()
                        .map(|n| n.to_string())
                        .collect::<Vec<_>>()
                        .join(" "),
                );
                map_text.push('\n');
            }
            let map_path = outdir.join("map.txt");
            std::fs::write(&map_path, map_text)
                .map_err(|e| format!("{}: {e}", map_path.display()))?;
            println!("{} -> {}", rest[0], json_path.display());
            println!("{} -> {}", rest[0], map_path.display());
            Ok(())
        }
        other => Err(CliError::usage(format!(
            "unknown tileset subcommand '{other}'"
        ))),
    }
}

// ---------------------------------------------------------------------------
// fnt
// ---------------------------------------------------------------------------

fn cmd_fnt(args: &[String]) -> CliResult<()> {
    let Some(sub) = args.first() else {
        return Err(CliError::usage("fnt needs a subcommand (info/render)"));
    };
    let rest = &args[1..];
    match sub.as_str() {
        "info" => {
            let (json, rest) = take_json_flag(rest);
            let path = one_arg(&rest, "fnt info")?;
            let bytes = read_file(&path)?;
            let font = cnc_fnt::decode_fnt(&bytes).map_err(|e| format!("{path}: {e}"))?;
            if json {
                println!("{{\"path\": \"{}\", \"format\": \"FNT\", \"glyphs\": {}, \"height\": {}, \"max_width\": {}}}", json_escape(&path), font.glyphs.len(), font.height, font.max_width);
            } else {
                println!(
                    "{path}: FNT font ({} glyphs, height {}, max width {})",
                    font.glyphs.len(),
                    font.height,
                    font.max_width
                );
            }
            Ok(())
        }
        "render" => {
            reject_unknown_flags(rest, &[])?;
            if rest.len() != 2 {
                return Err(CliError::usage("fnt render needs <file> <out.png>"));
            }
            let bytes = read_file(&rest[0])?;
            let font = cnc_fnt::decode_fnt(&bytes).map_err(|e| format!("{}: {e}", rest[0]))?;
            let img = cnc_fnt::preview_image(&font);
            img.save(Path::new(&rest[1]))
                .map_err(|e| format!("{}: {e}", rest[1]))?;
            println!("{} -> {}", rest[0], rest[1]);
            Ok(())
        }
        other => Err(CliError::usage(format!("unknown fnt subcommand '{other}'"))),
    }
}

// ---------------------------------------------------------------------------
// batch
// ---------------------------------------------------------------------------

/// Thin wrapper over the shared `cnc-batch` core. cncassets batch
/// exposes no `--force`/`--palette`/`--audio`/`--mux` flags (unchanged):
/// force=false, palette=None (embedded wins, else grayscale), no audio
/// extraction, no mux. The standalone `vqa decode`/`wsa decode`
/// commands keep their own palette/audio/mux handling above.
fn cmd_batch(args: &[String]) -> CliResult<()> {
    reject_unknown_flags(args, &[])?;
    if args.len() != 2 {
        return Err(CliError::usage("batch needs <indir> <outdir>"));
    }
    let opts = cnc_batch::Options {
        prefix: "cncassets: batch",
        ..Default::default()
    };
    let summary = cnc_batch::run_batch(Path::new(&args[0]), Path::new(&args[1]), &opts)?;
    if summary.failed > 0 {
        Err(CliError::silent_runtime())
    } else {
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// mod build
// ---------------------------------------------------------------------------

fn ini_text(data: &[u8]) -> Option<String> {
    if data.is_empty() || data.len() > 4 * 1024 * 1024 || data.contains(&0) {
        return None;
    }
    let text = String::from_utf8_lossy(data).into_owned();
    if cnc_deps::parse_ini(&text).is_empty() {
        return None;
    }
    Some(text)
}

fn split_ini_tokens(v: &str) -> Vec<String> {
    v.split([',', ' ', '\t'])
        .map(|t| t.trim().trim_matches('"').to_ascii_uppercase())
        .filter(|t| {
            !t.is_empty()
                && t.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.')
        })
        .collect()
}

const INI_KNOWN_EXTS: &[&str] = &[
    "SHP", "VQA", "WSA", "AUD", "PCX", "TGA", "BMP", "PAL", "MIX", "INI", "TXT", "MAP", "FNT",
];

fn ini_token_resolves(tok: &str, known_ids: &std::collections::HashSet<u32>) -> bool {
    if known_ids.contains(&mix::crc_name(tok)) {
        return true;
    }
    INI_KNOWN_EXTS
        .iter()
        .any(|ext| known_ids.contains(&mix::crc_name(&format!("{tok}.{ext}"))))
}

fn ini_token_is_candidate(tok: &str, special_key: bool) -> bool {
    if special_key {
        return true;
    }
    match tok.rsplit_once('.') {
        Some((_, ext)) => {
            (2..=4).contains(&ext.len())
                && ext.chars().all(|c| c.is_ascii_alphabetic())
                && INI_KNOWN_EXTS.contains(&ext)
        }
        None => false,
    }
}

fn find_unresolved_ini_refs(
    payloads: &[(String, String)],
    known_ids: &std::collections::HashSet<u32>,
) -> Vec<String> {
    let mut out = Vec::new();
    for (src, text) in payloads {
        let mut section = String::new();
        for line in cnc_deps::parse_ini(text) {
            match line {
                cnc_deps::IniLine::Section(s) => section = s,
                cnc_deps::IniLine::KeyValue(k, v) => {
                    let special = matches!(
                        k.to_ascii_uppercase().as_str(),
                        "MOVIE" | "SOUND" | "VOICE" | "IMAGE"
                    );
                    for tok in split_ini_tokens(&v) {
                        if !ini_token_is_candidate(&tok, special) {
                            continue;
                        }
                        if !ini_token_resolves(&tok, known_ids) {
                            let label = if section.is_empty() {
                                k.clone()
                            } else {
                                format!("{section}.{k}")
                            };
                            out.push(format!("{src}: {label} -> {tok}"));
                        }
                    }
                }
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

fn cmd_mod(args: &[String]) -> CliResult<()> {
    let Some(sub) = args.first() else {
        return Err(CliError::usage("mod needs a subcommand (build)"));
    };
    match sub.as_str() {
        "build" => cmd_mod_build(&args[1..]),
        other => Err(CliError::usage(format!("unknown mod subcommand '{other}'"))),
    }
}

fn canonicalize_loose(path: &Path) -> std::path::PathBuf {
    for anc in path.ancestors() {
        if let Ok(canon) = std::fs::canonicalize(anc) {
            return match path.strip_prefix(anc) {
                Ok(rest) => canon.join(rest),
                Err(_) => canon,
            };
        }
    }
    path.to_path_buf()
}

fn cmd_mod_build(args: &[String]) -> CliResult<()> {
    reject_unknown_flags(args, &[])?;
    if args.len() != 2 {
        return Err(CliError::usage("mod build needs <moddir> <outdir>"));
    }
    let moddir = Path::new(&args[0]);
    let outdir = Path::new(&args[1]);
    if !moddir.is_dir() {
        return Err(CliError::runtime(format!("{}: not a directory", args[0])));
    }
    let mod_canon = canonicalize_loose(moddir);
    let out_canon = canonicalize_loose(outdir);
    if out_canon.starts_with(&mod_canon) {
        return Err(CliError::runtime(format!(
            "mod build: output directory {} must not be inside or equal to mod directory {}",
            args[1], args[0]
        )));
    }
    let all_files = match cnc_batch::collect_files_recursive(moddir) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("pack error: {e}");
            return Err(CliError::silent_runtime());
        }
    };
    let opts = cnc_deps::ScanOptions {
        loose: true,
        parse_ini: true,
        ..Default::default()
    };
    let graph = match cnc_deps::scan_root(moddir, &opts) {
        Ok(g) => g,
        Err(e) => {
            eprintln!("validation error: scan failed: {e}");
            return Err(CliError::silent_runtime());
        }
    };
    let resolved_refs = graph
        .nodes
        .iter()
        .filter(|n| n.kind == cnc_deps::NodeKind::IniKey)
        .count();
    std::fs::create_dir_all(outdir).map_err(|e| format!("{}: {e}", args[1]))?;
    let is_mix = |p: &Path| {
        p.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("MIX"))
    };
    let loose: Vec<std::path::PathBuf> = all_files.iter().filter(|p| !is_mix(p)).cloned().collect();
    let mut loose = loose;
    let out_mix_target = canonicalize_loose(&outdir.join("MOD.MIX"));
    loose.retain(|p| canonicalize_loose(p) != out_mix_target);
    if loose.is_empty() {
        eprintln!("pack error: no loose files in {} to pack", moddir.display());
        return Err(CliError::silent_runtime());
    }
    let mut known_ids = std::collections::HashSet::new();
    for f in &loose {
        if let Some(name) = f.file_name().and_then(|n| n.to_str()) {
            known_ids.insert(mix::crc_name(name));
        }
    }
    let mut ini_payloads: Vec<(String, String)> = Vec::new();
    for f in &loose {
        let is_ini = f
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("INI"));
        if is_ini {
            if let Ok(bytes) = std::fs::read(f) {
                if let Some(text) = ini_text(&bytes) {
                    ini_payloads.push((
                        f.file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("INI")
                            .to_string(),
                        text,
                    ));
                }
            }
        }
    }
    for mf in all_files.iter().filter(|p| is_mix(p)) {
        if let Ok(archive) = open_mix(&mf.to_string_lossy()) {
            let mf_name = mf
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("MIX")
                .to_string();
            for entry in archive.entries() {
                known_ids.insert(entry.id);
                if let Some(data) = archive.read(entry.id) {
                    if let Some(text) = ini_text(data) {
                        ini_payloads.push((format!("{mf_name}:{:08X}", entry.id), text));
                    }
                }
            }
        }
    }
    let unresolved = find_unresolved_ini_refs(&ini_payloads, &known_ids);
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    for f in &loose {
        let name = match f.file_name().and_then(|n| n.to_str()) {
            Some(n) => n.to_string(),
            None => {
                eprintln!("pack error: {}: no usable file name", f.display());
                return Err(CliError::silent_runtime());
            }
        };
        match std::fs::read(f) {
            Ok(data) => entries.push((name, data)),
            Err(e) => {
                eprintln!("pack error: {}: {e}", f.display());
                return Err(CliError::silent_runtime());
            }
        }
    }
    let out_mix = outdir.join("MOD.MIX");
    if let Err(e) = mix::create(&out_mix, &entries) {
        eprintln!("pack error: {}: {e}", out_mix.display());
        return Err(CliError::silent_runtime());
    }
    println!(
        "mod build: packed {} files into {}",
        entries.len(),
        out_mix.display()
    );
    match cnc_deps::scan_root(outdir, &opts) {
        Ok(_) => {}
        Err(e) => {
            eprintln!("pack error: rescan failed: {e}");
            return Err(CliError::silent_runtime());
        }
    }
    match open_mix(&out_mix.to_string_lossy()) {
        Ok(archive) if archive.entries().len() == entries.len() => {
            println!("mod build: rescan ok, {} entries", archive.entries().len());
        }
        Ok(archive) => {
            eprintln!(
                "pack error: rescan found {} entries, expected {}",
                archive.entries().len(),
                entries.len()
            );
            return Err(CliError::silent_runtime());
        }
        Err(e) => {
            eprintln!("pack error: rescan failed: {e}");
            return Err(CliError::silent_runtime());
        }
    }
    for u in &unresolved {
        eprintln!("validation error: unresolved reference {u}");
    }
    if !unresolved.is_empty() {
        eprintln!(
            "mod build: {} unresolved reference(s), {resolved_refs} resolved reference(s)",
            unresolved.len()
        );
        return Err(CliError::silent_runtime());
    }
    println!("mod build: {resolved_refs} resolved reference(s), 0 unresolved");
    Ok(())
}

// ---------------------------------------------------------------------------
// tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn take_name_flags_extracts_repeats() {
        let (names, rest) = take_name_flags(&args(&[
            "a.mix", "--name", "FOO.TXT", "outdir", "--name", "BAR.TXT",
        ]))
        .unwrap();
        assert_eq!(names, vec!["FOO.TXT", "BAR.TXT"]);
        assert_eq!(rest, vec!["a.mix", "outdir"]);
    }

    #[test]
    fn take_name_flags_no_flags() {
        let (names, rest) = take_name_flags(&args(&["a.mix", "outdir"])).unwrap();
        assert!(names.is_empty());
        assert_eq!(rest, vec!["a.mix", "outdir"]);
    }

    #[test]
    fn take_flag_pulls_value() {
        let (value, rest) = take_flag(
            "--palette",
            &args(&["f.shp", "--palette", "p.pal", "o.png"]),
        )
        .unwrap();
        assert_eq!(value.as_deref(), Some("p.pal"));
        assert_eq!(rest, vec!["f.shp", "o.png"]);
    }

    #[test]
    fn strict_parsing_errors_name_flag() {
        let e = run(&args(&["discover", "--bogus"])).unwrap_err();
        assert_eq!(e.code, 2);
        assert!(e.msg.contains("--bogus"), "{}", e.msg);
        let e = run(&args(&["shp", "render", "f.shp", "o.png", "--palette"])).unwrap_err();
        assert_eq!(e.code, 2);
        assert!(e.msg.contains("--palette"), "{}", e.msg);
        let e = run(&args(&["discover", "extra"])).unwrap_err();
        assert_eq!(e.code, 2);
        assert!(e.msg.contains("positional"), "{}", e.msg);
        assert!(run(&args(&["mix", "--help"])).is_ok());
        assert!(run(&args(&["mix", "list", "--help"])).is_ok());
        let e = run(&args(&["boguscmd"])).unwrap_err();
        assert_eq!(e.code, 2);
        assert!(e.msg.contains("unknown command 'boguscmd'"), "{}", e.msg);
        let e = run(&args(&[])).unwrap_err();
        assert_eq!(e.code, 2);
    }

    #[test]
    fn sanitize_extract_name_stays_in_outdir() {
        assert_eq!(sanitize_extract_name("../../x.txt").unwrap(), "x.txt");
        assert_eq!(sanitize_extract_name("/etc/passwd").unwrap(), "passwd");
        assert_eq!(sanitize_extract_name("a/b/c.txt").unwrap(), "c.txt");
        assert_eq!(
            sanitize_extract_name("..\\..\\evil.txt").unwrap(),
            "evil.txt"
        );
        assert_eq!(sanitize_extract_name("plain.txt").unwrap(), "plain.txt");
        assert!(sanitize_extract_name("").is_err());
        assert!(sanitize_extract_name("..").is_err());
        assert!(sanitize_extract_name("../").is_err());
        assert!(sanitize_extract_name(".").is_err());
    }

    #[test]
    fn inspect_json_has_expected_keys() {
        let mut mixb = vec![0u8; 6 + 12 + 4];
        mixb[0..2].copy_from_slice(&1u16.to_le_bytes());
        mixb[2..6].copy_from_slice(&4u32.to_le_bytes());
        let j = inspect_json(&mixb, "x.bin", &Kind::Mix).unwrap();
        assert!(j.contains("\"format\": \"MIX\""), "{j}");
        assert!(j.contains("\"entries\": 1"), "{j}");
        assert!(j.contains("\"path\": \"x.bin\""), "{j}");
        let j = inspect_json(b"\x01\x02", "x.bin", &Kind::Unknown).unwrap();
        assert!(j.contains("\"format\": \"unknown\""), "{j}");
    }

    #[test]
    fn inspect_unknown_is_runtime_error() {
        let dir =
            std::env::temp_dir().join(format!("cncassets-test-unknown-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("x.bin");
        std::fs::write(&f, b"\x01\x02\x03").unwrap();
        let e = run(&args(&["inspect", f.to_str().unwrap()])).unwrap_err();
        assert_eq!(e.code, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sniff_identifies_formats() {
        assert_eq!(sniff(b"BM\x36\x00", "x.bmp"), Kind::Bmp);
        let mut pcx = vec![0u8; 128];
        pcx[0] = 0x0A;
        pcx[1] = 5;
        pcx[2] = 1;
        assert_eq!(sniff(&pcx, "x.pcx"), Kind::Pcx);

        let mut tga = vec![0u8; 40];
        tga[40 - 18..].copy_from_slice(b"TRUEVISION-XFILE.\0");
        assert_eq!(sniff(&tga, "x.tga"), Kind::Tga);

        // Westwood AUD: rate 22050, data size, IMA codec.
        let mut aud = vec![0u8; 16];
        aud[0..2].copy_from_slice(&22050u16.to_le_bytes());
        aud[2..6].copy_from_slice(&4u32.to_le_bytes());
        aud[11] = 99;
        assert_eq!(sniff(&aud, "x.aud"), Kind::Aud);

        // Classic MIX: count=1, declared size = data-section size (4).
        let mut mixb = vec![0u8; 6 + 12 + 4];
        mixb[0..2].copy_from_slice(&1u16.to_le_bytes());
        mixb[2..6].copy_from_slice(&4u32.to_le_bytes());
        assert_eq!(sniff(&mixb, "x.mix"), Kind::Mix);
        assert_eq!(sniff(&mixb, "x.bin"), Kind::Mix);

        // Newer MIX: 0, flags=0, count=1, declared size = data size (4).
        let mut newb = vec![0u8; 10 + 12 + 4];
        newb[4..6].copy_from_slice(&1u16.to_le_bytes());
        newb[6..10].copy_from_slice(&4u32.to_le_bytes());
        assert_eq!(sniff(&newb, "x.bin"), Kind::Mix);

        // TD SHP: frames/w/h header plus a full (frames+2)*8 table.
        let mut shpb = vec![0u8; 14 + 3 * 8];
        shpb[0..2].copy_from_slice(&1u16.to_le_bytes());
        shpb[6..8].copy_from_slice(&4u16.to_le_bytes());
        shpb[8..10].copy_from_slice(&4u16.to_le_bytes());
        let table = 14 + 3 * 8;
        shpb.extend_from_slice(&[0x90]);
        shpb.extend_from_slice(&[1u8; 16]);
        shpb.push(0x80);
        let first = ((table as u32) | (0x80 << 24)).to_le_bytes();
        shpb[14..18].copy_from_slice(&first);
        assert_eq!(sniff(&shpb, "x.shp"), Kind::Shp);

        assert_eq!(sniff(&[0u8; 768], "x.pal"), Kind::Pal);
        assert_eq!(sniff(b"\x01\x02\x03", "x.bin"), Kind::Unknown);
    }

    #[test]
    fn json_escapes_controls() {
        assert_eq!(json_escape("a\"b\\c\n"), "a\\\"b\\\\c\\n");
    }

    #[test]
    fn grayscale_ramp_is_identity() {
        let pal = imaging::grayscale_palette();
        assert_eq!(pal[0..3], [0, 0, 0]);
        assert_eq!(pal[255 * 3..255 * 3 + 3], [255, 255, 255]);
        assert_eq!(pal[100 * 3], 100);
    }

    #[test]
    fn mix_extract_names_roundtrip_through_crc() {
        // The --name resolution path: crc of the name must find the entry.
        let entries = vec![("TESTFILE.TXT".to_string(), b"payload".to_vec())];
        let dir = std::env::temp_dir().join(format!("cncassets-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let archive = dir.join("test.mix");
        mix::create(&archive, &entries).unwrap();

        let opened = mix::MixArchive::open(&archive).unwrap();
        assert_eq!(
            opened.find_name("testfile.txt"),
            Some(mix::crc_name("TESTFILE.TXT"))
        );
        assert_eq!(opened.read_by_name("TESTFILE.TXT"), Some(&b"payload"[..]));
        // Archive created by mix::create sniffs as MIX with no extension hint.
        let bytes = std::fs::read(&archive).unwrap();
        assert_eq!(sniff(&bytes, "test.bin"), Kind::Mix);
        assert_eq!(sniff(&bytes, "test"), Kind::Mix);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn mix_add_replace_remove_roundtrip() {
        let dir = std::env::temp_dir().join(format!("cncassets-test-edit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let archive = dir.join("test.mix");
        mix::create(&archive, &[("AAA.TXT".to_string(), b"a".to_vec())]).unwrap();
        let payload = dir.join("payload.bin");
        std::fs::write(&payload, b"new-data").unwrap();
        let arch = archive.to_str().unwrap();
        let pay = payload.to_str().unwrap();

        run(&args(&["mix", "add", arch, "BBB.TXT", pay])).unwrap();
        let opened = mix::MixArchive::open(&archive).unwrap();
        assert_eq!(opened.read_by_name("BBB.TXT"), Some(&b"new-data"[..]));

        let before = std::fs::read(&archive).unwrap();
        let e = run(&args(&["mix", "add", arch, "BBB.TXT", pay])).unwrap_err();
        assert_eq!(e.code, 1);
        assert_eq!(std::fs::read(&archive).unwrap(), before);

        std::fs::write(&payload, b"replaced!").unwrap();
        run(&args(&["mix", "replace", arch, "bbb.txt", pay])).unwrap();
        let opened = mix::MixArchive::open(&archive).unwrap();
        assert_eq!(opened.entries()[1].id, mix::crc_name("BBB.TXT"));
        assert_eq!(opened.read_by_name("BBB.TXT"), Some(&b"replaced!"[..]));

        run(&args(&["mix", "remove", arch, "AAA.TXT"])).unwrap();
        let opened = mix::MixArchive::open(&archive).unwrap();
        assert_eq!(opened.entries().len(), 1);
        assert_eq!(opened.read_by_name("AAA.TXT"), None);

        let e = run(&args(&["mix", "add", arch, "ONLY.TWO"])).unwrap_err();
        assert_eq!(e.code, 2);
        assert!(run(&args(&["mix", "add", "--help"])).is_ok());

        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn mix_create_digest_roundtrip() {
        let dir = tmpdir("mix-digest");
        let payload = dir.join("hello.txt");
        std::fs::write(&payload, b"digest-payload").unwrap();
        let archive = dir.join("digest.mix");
        let arch = archive.to_str().unwrap();
        let pay = payload.to_str().unwrap();
        run(&args(&["mix", "create", "--digest", arch, pay])).unwrap();
        // Both flags together also take digest path.
        let archive2 = dir.join("digest2.mix");
        run(&args(&[
            "mix",
            "create",
            "--encrypted",
            "--digest",
            archive2.to_str().unwrap(),
            pay,
        ]))
        .unwrap();
        for a in [&archive, &archive2] {
            let opened = mix::MixArchive::open(a).unwrap();
            assert!(opened.has_digest(), "digest flag via mix lib open");
            assert_eq!(opened.entries().len(), 1);
            assert_eq!(
                opened.find_name("hello.txt"),
                Some(mix::crc_name("hello.txt"))
            );
            assert_eq!(
                opened.read_by_name("hello.txt"),
                Some(&b"digest-payload"[..])
            );
            // Trailing digest: flags word 0x0003 and 20 trailing bytes
            // beyond the data section (open already length-checks this).
            let bytes = std::fs::read(a).unwrap();
            assert_eq!(u16::from_le_bytes([bytes[0], bytes[1]]), 0);
            assert_eq!(u16::from_le_bytes([bytes[2], bytes[3]]), 0x0003);
            let total: usize = opened.entries().iter().map(|e| e.size as usize).sum();
            assert!(bytes.len() > total + 20);
        }
        // list/find via CLI succeed on digest archive.
        assert!(run(&args(&["mix", "list", arch])).is_ok());
        assert!(run(&args(&["mix", "find", arch, "hello.txt"])).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    const SYNTHETIC_MAP: &str = "[Basic]\nName=Synthetic Mission\nPlayer=GoodGuy\nAuthor=Tester\n\n[Map]\nX=10\nY=20\nWidth=4\nHeight=3\nTheater=temperate\n\n[Terrain]\n42=t09,None\n43=t10,None\n\n[Infantry]\n030=GoodGuy,E1,256,42,0,Guard,0,None\n\n[Waypoints]\n1=42\n2=43\n";

    #[test]
    fn map_info_and_dump_synthetic() {
        let dir = tmpdir("map-info");
        let ini = dir.join("synthetic.ini");
        std::fs::write(&ini, SYNTHETIC_MAP).unwrap();
        let path = ini.to_str().unwrap();
        let loaded = load_map(path).unwrap();
        assert_eq!(loaded.bin_status, "absent");
        assert_eq!(loaded.map.cell_placements("Terrain").len(), 2);
        assert_eq!(loaded.map.cell_placements("Infantry").len(), 1);
        assert_eq!(loaded.map.cell_placements("Waypoints").len(), 2);
        assert_eq!(loaded.map.cell_placements("Units").len(), 0);
        let j = map_info_json(path, &loaded);
        for k in [
            "\"name\": \"Synthetic Mission\"",
            "\"player\": \"GoodGuy\"",
            "\"author\": \"Tester\"",
            "\"x\": 10",
            "\"y\": 20",
            "\"width\": 4",
            "\"height\": 3",
            "\"theater\": \"temperate\"",
            "\"section_count\": 5",
            "\"Terrain\": 2",
            "\"Infantry\": 1",
            "\"Waypoints\": 2",
            "\"status\": \"absent\"",
        ] {
            assert!(j.contains(k), "missing {k} in {j}");
        }
        assert!(run(&args(&["map", "info", path])).is_ok());
        assert!(run(&args(&["map", "info", "--json", path])).is_ok());
        let outdir = dir.join("dumped");
        assert!(run(&args(&["map", "dump", path, outdir.to_str().unwrap()])).is_ok());
        let dump = std::fs::read_to_string(outdir.join("map.json")).unwrap();
        assert!(dump.contains("\"sections\": ["), "{dump}");
        assert!(dump.contains("\"key\": \"Name\""), "{dump}");
        assert!(dump.contains("Synthetic Mission"), "{dump}");
        let txt = std::fs::read_to_string(outdir.join("sections.txt")).unwrap();
        assert!(txt.contains("[Map]\nX=10"), "{txt}");
        assert!(txt.contains("Theater=temperate"), "{txt}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn map_missing_map_section_and_unsupported_bin() {
        let dir = tmpdir("map-bad");
        let bad = dir.join("bad.ini");
        std::fs::write(&bad, "[Basic]\nName=NoMap\n").unwrap();
        let e = run(&args(&["map", "info", bad.to_str().unwrap()])).unwrap_err();
        assert_eq!(e.code, 1);
        assert!(e.msg.contains("missing section [Map]"), "{}", e.msg);

        // Unsupported BIN (wrong size for 4x3): info/dump still succeed.
        let ini = dir.join("withbin.ini");
        std::fs::write(&ini, SYNTHETIC_MAP).unwrap();
        std::fs::write(dir.join("withbin.BIN"), vec![0u8; 10]).unwrap();
        let loaded = load_map(ini.to_str().unwrap()).unwrap();
        assert_eq!(loaded.bin_status, "unsupported");
        let j = map_info_json(ini.to_str().unwrap(), &loaded);
        assert!(j.contains("\"status\": \"unsupported\""), "{j}");
        assert!(j.contains("unsupported BIN layout"), "{j}");
        let outdir = dir.join("dump2");
        assert!(run(&args(&[
            "map",
            "dump",
            ini.to_str().unwrap(),
            outdir.to_str().unwrap()
        ]))
        .is_ok());
        assert!(outdir.join("map.json").exists());
        assert!(outdir.join("sections.txt").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn tmpdir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("cncassets-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn fnt_fixture() -> Vec<u8> {
        let mut b = vec![0u8; 32];
        b[3] = 0x05;
        let put =
            |b: &mut Vec<u8>, off: usize, v: u16| b[off..off + 2].copy_from_slice(&v.to_le_bytes());
        put(&mut b, 4, 14);
        put(&mut b, 6, 20);
        put(&mut b, 8, 24);
        put(&mut b, 10, 30);
        put(&mut b, 12, 26);
        b[14] = 0x12;
        b[15] = 0x10;
        b[17] = 1;
        b[18] = 4;
        b[19] = 2;
        put(&mut b, 20, 30);
        put(&mut b, 22, 0);
        b[24] = 2;
        put(&mut b, 26, (2 << 8) | 1);
        b[30] = 0x21;
        b[31] = 0x43;
        b
    }

    fn tileset_ra_fixture() -> Vec<u8> {
        let (w, h) = (2usize, 2usize);
        let count = 2usize;
        let icons_off = 40usize;
        let cell = w * h;
        let map_off = icons_off + cell * 2;
        let cmap_off = map_off + count;
        let trans_off = cmap_off + count;
        let total = trans_off + count;
        let mut b = vec![0u8; total];
        b[0..2].copy_from_slice(&(w as u16).to_le_bytes());
        b[2..4].copy_from_slice(&(h as u16).to_le_bytes());
        b[4..6].copy_from_slice(&(count as u16).to_le_bytes());
        b[8..10].copy_from_slice(&2u16.to_le_bytes());
        b[10..12].copy_from_slice(&1u16.to_le_bytes());
        b[12..16].copy_from_slice(&(total as u32).to_le_bytes());
        b[16..20].copy_from_slice(&(icons_off as u32).to_le_bytes());
        b[28..32].copy_from_slice(&(trans_off as u32).to_le_bytes());
        b[32..36].copy_from_slice(&(cmap_off as u32).to_le_bytes());
        b[36..40].copy_from_slice(&(map_off as u32).to_le_bytes());
        for i in 0..cell * 2 {
            b[icons_off + i] = (i % 4) as u8;
        }
        b[map_off] = 1;
        b
    }

    #[test]
    fn pal_info_convert_roundtrip() {
        let dir = tmpdir("pal");
        let pal_path = dir.join("game.pal");
        let mut bytes = vec![0u8; 768];
        for i in 0..256 {
            bytes[i * 3] = i as u8;
            bytes[i * 3 + 1] = (255 - i) as u8;
            bytes[i * 3 + 2] = 7;
        }
        std::fs::write(&pal_path, &bytes).unwrap();
        let p = pal_path.to_str().unwrap();
        run(&args(&["pal", "info", p])).unwrap();
        run(&args(&["pal", "info", "--json", p])).unwrap();
        let txt = dir.join("game.txt");
        run(&args(&["pal", "convert", p, txt.to_str().unwrap()])).unwrap();
        let text = std::fs::read_to_string(&txt).unwrap();
        assert_eq!(text.lines().count(), 256);
        assert!(text.starts_with("0 255 7\n"), "{}", &text[..20]);
        let back = dir.join("back.pal");
        run(&args(&[
            "pal",
            "convert",
            txt.to_str().unwrap(),
            back.to_str().unwrap(),
        ]))
        .unwrap();
        assert_eq!(std::fs::read(&back).unwrap(), bytes);
        let bad = dir.join("bad.pal");
        std::fs::write(&bad, b"short").unwrap();
        let e = run(&args(&["pal", "info", bad.to_str().unwrap()])).unwrap_err();
        assert_eq!(e.code, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tileset_info_render_dump() {
        let dir = tmpdir("tileset");
        let f = dir.join("terrain.bin");
        std::fs::write(&f, tileset_ra_fixture()).unwrap();
        let p = f.to_str().unwrap();
        run(&args(&["tileset", "info", p])).unwrap();
        run(&args(&["tileset", "info", "--json", p])).unwrap();
        let png = dir.join("out.png");
        run(&args(&["tileset", "render", p, png.to_str().unwrap()])).unwrap();
        assert!(png.exists() && std::fs::metadata(&png).unwrap().len() > 0);
        let dumpdir = dir.join("dump");
        run(&args(&["tileset", "dump", p, dumpdir.to_str().unwrap()])).unwrap();
        let json = std::fs::read_to_string(dumpdir.join("tileset.json")).unwrap();
        assert!(json.contains("\"layout\": \"RA\""), "{json}");
        assert!(json.contains("\"map\": [1, 0]"), "{json}");
        assert!(dumpdir.join("map.txt").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fnt_info_render() {
        let dir = tmpdir("fnt");
        let f = dir.join("font.fnt");
        std::fs::write(&f, fnt_fixture()).unwrap();
        let p = f.to_str().unwrap();
        run(&args(&["fnt", "info", p])).unwrap();
        run(&args(&["fnt", "info", "--json", p])).unwrap();
        let png = dir.join("font.png");
        run(&args(&["fnt", "render", p, png.to_str().unwrap()])).unwrap();
        assert!(png.exists() && std::fs::metadata(&png).unwrap().len() > 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn aud_encode_roundtrip_via_cli() {
        let dir = tmpdir("audenc");
        let audio = cnc_aud::Audio::new(22050, 1, vec![0, 100, -100, 32767, -32768]);
        let wav = dir.join("horn.wav");
        std::fs::write(&wav, cnc_aud::wav_bytes(&audio)).unwrap();
        let aud = dir.join("horn.aud");
        run(&args(&[
            "aud",
            "encode",
            wav.to_str().unwrap(),
            aud.to_str().unwrap(),
        ]))
        .unwrap();
        let decoded = cnc_aud::Audio::decode(&std::fs::read(&aud).unwrap()).unwrap();
        assert_eq!(decoded.samples, audio.samples);
        assert_eq!(decoded.sample_rate, 22050);
        let bad = dir.join("bad.wav");
        std::fs::write(&bad, b"not a wav file at all........").unwrap();
        let e = run(&args(&[
            "aud",
            "encode",
            bad.to_str().unwrap(),
            dir.join("x.aud").to_str().unwrap(),
        ]))
        .unwrap_err();
        assert_eq!(e.code, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn batch_mixed_tree_exit1_and_outputs() {
        let dir = tmpdir("batch");
        let indir = dir.join("in");
        let outdir = dir.join("out");
        std::fs::create_dir_all(indir.join("sub")).unwrap();
        let audio = cnc_aud::Audio::new(22050, 1, vec![1, 2, 3]);
        std::fs::write(indir.join("horn.aud"), cnc_aud::encode_pcm(&audio).unwrap()).unwrap();
        mix::create(
            &indir.join("sub").join("pack.mix"),
            &[("HELLO.TXT".to_string(), b"hi".to_vec())],
        )
        .unwrap();
        std::fs::write(indir.join("bad.bin"), b"\x01\x02\x03").unwrap();
        let e = run(&args(&[
            "batch",
            indir.to_str().unwrap(),
            outdir.to_str().unwrap(),
        ]))
        .unwrap_err();
        assert_eq!(e.code, 1);
        assert!(outdir.join("horn.wav").exists(), "wav output missing");
        let pack_dir = outdir.join("sub").join("pack");
        assert!(
            pack_dir
                .read_dir()
                .map(|mut r| r.next().is_some())
                .unwrap_or(false),
            "mix extract output missing in {}",
            pack_dir.display()
        );
        let e2 = run(&args(&["batch", indir.to_str().unwrap()])).unwrap_err();
        assert_eq!(e2.code, 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn mod_build_clean_and_broken_ref() {
        let dir = tmpdir("modbuild");
        let moddir = dir.join("mod");
        std::fs::create_dir_all(&moddir).unwrap();
        std::fs::write(
            moddir.join("RULES.INI"),
            "[X]\nImage=FOO.SHP\nSound=BOOM.AUD\nCost=1000\n",
        )
        .unwrap();
        std::fs::write(moddir.join("FOO.SHP"), b"fake shp").unwrap();
        std::fs::write(moddir.join("BOOM.AUD"), b"fake aud").unwrap();
        let outdir = dir.join("out");
        run(&args(&[
            "mod",
            "build",
            moddir.to_str().unwrap(),
            outdir.to_str().unwrap(),
        ]))
        .unwrap();
        let built = outdir.join("MOD.MIX");
        assert!(built.exists());
        let archive = mix::MixArchive::open(&built).unwrap();
        assert_eq!(archive.entries().len(), 3);
        assert!(archive.read_by_name("RULES.INI").is_some());
        std::fs::write(moddir.join("RULES.INI"), "[X]\nImage=MISSING.SHP\n").unwrap();
        let out2 = dir.join("out2");
        let e = run(&args(&[
            "mod",
            "build",
            moddir.to_str().unwrap(),
            out2.to_str().unwrap(),
        ]))
        .unwrap_err();
        assert_eq!(e.code, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn mod_build_outdir_inside_moddir_rejected() {
        let dir = tmpdir("modbuild-outdir");
        let moddir = dir.join("mod");
        std::fs::create_dir_all(&moddir).unwrap();
        std::fs::write(moddir.join("FOO.SHP"), b"fake shp").unwrap();
        for out in [moddir.clone(), moddir.join("out")] {
            let e = run(&args(&[
                "mod",
                "build",
                moddir.to_str().unwrap(),
                out.to_str().unwrap(),
            ]))
            .unwrap_err();
            assert_eq!(e.code, 1);
            assert!(e.msg.contains(out.to_str().unwrap()), "{}", e.msg);
            assert!(e.msg.contains("output directory"), "{}", e.msg);
        }
        assert!(!moddir.join("MOD.MIX").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn png_corrupt_rejected_via_imaging() {
        let dir = tmpdir("pngcrc");
        let path = dir.join("ok.png");
        imaging::Image::from_rgba(2, 1, vec![255, 0, 0, 255, 0, 255, 0, 255])
            .unwrap()
            .save(&path)
            .unwrap();
        let good = std::fs::read(&path).unwrap();
        assert!(imaging::load_image(&good, "ok.png").is_ok());
        assert!(load_shp_frame(path.to_str().unwrap()).is_ok());
        let mut pos = 8usize;
        let (idat_data, idat_crc) = loop {
            let len = u32::from_be_bytes([good[pos], good[pos + 1], good[pos + 2], good[pos + 3]])
                as usize;
            if &good[pos + 4..pos + 8] == b"IDAT" {
                break (pos + 8, pos + 8 + len);
            }
            pos += 8 + len + 4;
        };
        let mut bad_crc = good.clone();
        bad_crc[idat_crc] ^= 0xFF;
        assert!(imaging::load_image(&bad_crc, "ok.png").is_err());
        let mut bad_data = good.clone();
        bad_data[idat_data] ^= 0xFF;
        assert!(imaging::load_image(&bad_data, "ok.png").is_err());
        let bad_path = dir.join("bad.png");
        std::fs::write(&bad_path, &bad_data).unwrap();
        assert!(load_shp_frame(bad_path.to_str().unwrap()).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[cfg(unix)]
    #[test]
    fn batch_symlink_output_rejected() {
        let dir = tmpdir("batchsymlink");
        let indir = dir.join("in");
        let outdir = dir.join("out");
        std::fs::create_dir_all(&indir).unwrap();
        std::fs::create_dir_all(&outdir).unwrap();
        let audio = cnc_aud::Audio::new(22050, 1, vec![1, 2, 3]);
        std::fs::write(indir.join("horn.aud"), cnc_aud::encode_pcm(&audio).unwrap()).unwrap();
        let victim = dir.join("victim.wav");
        std::fs::write(&victim, b"victim").unwrap();
        std::os::unix::fs::symlink(&victim, outdir.join("horn.wav")).unwrap();
        let e = run(&args(&[
            "batch",
            indir.to_str().unwrap(),
            outdir.to_str().unwrap(),
        ]))
        .unwrap_err();
        assert_eq!(e.code, 1);
        assert_eq!(std::fs::read(&victim).unwrap(), b"victim");
        let mut claimed = std::collections::HashSet::new();
        let dangling = dir.join("dangling.wav");
        std::os::unix::fs::symlink(dir.join("nope.wav"), &dangling).unwrap();
        let e = cnc_batch::claim_output(&mut claimed, &dangling, false).unwrap_err();
        assert!(e.contains("symlink"), "{e}");
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn shp_build_roundtrip_mismatch_and_missing_palette() {
        let dir = tmpdir("shpbuild");
        // Palette: 0 black, 1 red, 2 green, 3 blue, rest black.
        let mut pal = vec![0u8; 768];
        pal[3..6].copy_from_slice(&[255, 0, 0]);
        pal[6..9].copy_from_slice(&[0, 255, 0]);
        pal[9..12].copy_from_slice(&[0, 0, 255]);
        let pal_path = dir.join("game.pal");
        std::fs::write(&pal_path, &pal).unwrap();
        let pal_s = pal_path.to_str().unwrap();

        let save_png = |name: &str, w: u32, h: u32, rgba: Vec<u8>| {
            let path = dir.join(name);
            imaging::Image::from_rgba(w, h, rgba)
                .unwrap()
                .save(&path)
                .unwrap();
            path
        };
        // Frame 1: exact red, exact green, transparent (->0), near-red (->1).
        let f1 = save_png(
            "f1.png",
            2,
            2,
            vec![
                255, 0, 0, 255, 0, 255, 0, 255, 255, 0, 0, 0, 250, 10, 10, 255,
            ],
        );
        // Frame 2: exact blue, transparent red (->0), exact green, exact red.
        let f2 = save_png(
            "f2.png",
            2,
            2,
            vec![0, 0, 255, 255, 255, 0, 0, 0, 0, 255, 0, 255, 255, 0, 0, 255],
        );
        let out = dir.join("unit.shp");
        run(&args(&[
            "shp",
            "build",
            out.to_str().unwrap(),
            "--palette",
            pal_s,
            f1.to_str().unwrap(),
            f2.to_str().unwrap(),
        ]))
        .unwrap();
        let shape = shp::decode(&std::fs::read(&out).unwrap()).unwrap();
        assert_eq!((shape.width, shape.height), (2, 2));
        assert_eq!(shape.frames.len(), 2);
        assert_eq!(shape.frames[0].indices, vec![1, 2, 0, 1]);
        assert_eq!(shape.frames[1].indices, vec![3, 0, 2, 1]);

        // Mismatched dimensions: runtime error naming the frame, no output.
        let bad = save_png("bad.png", 3, 2, vec![0u8; 3 * 2 * 4]);
        let out2 = dir.join("bad.shp");
        let e = run(&args(&[
            "shp",
            "build",
            out2.to_str().unwrap(),
            "--palette",
            pal_s,
            f1.to_str().unwrap(),
            bad.to_str().unwrap(),
        ]))
        .unwrap_err();
        assert_eq!(e.code, 1);
        assert!(e.msg.contains("bad.png"), "{}", e.msg);
        assert!(e.msg.contains("dimensions"), "{}", e.msg);
        assert!(!out2.exists());

        // Missing --palette: usage error (exit 2).
        let e = run(&args(&[
            "shp",
            "build",
            out.to_str().unwrap(),
            f1.to_str().unwrap(),
        ]))
        .unwrap_err();
        assert_eq!(e.code, 2);
        assert!(e.msg.contains("--palette"), "{}", e.msg);
        assert!(run(&args(&["shp", "build", "--help"])).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn completions_contain_every_command_and_reject_unknown_shell() {
        for shell in ["bash", "zsh", "fish"] {
            let out = completions(shell).unwrap();
            for c in COMMANDS {
                assert!(out.contains(c), "{shell} completions missing {c}:\n{out}");
                assert!(usage().contains(c) || *c == "help", "usage missing {c}");
            }
            assert!(run(&args(&["--completions", shell])).is_ok());
        }
        let e = run(&args(&["--completions", "powershell"])).unwrap_err();
        assert_eq!(e.code, 2);
        assert!(e.msg.contains("powershell"), "{}", e.msg);
        let e = run(&args(&["--completions"])).unwrap_err();
        assert_eq!(e.code, 2);
    }

    #[test]
    fn man_contains_required_sections() {
        let m = man_text();
        for s in ["NAME", "SYNOPSIS", "COMMANDS", "EXIT STATUS"] {
            assert!(m.contains(s), "man missing {s}:\n{m}");
        }
        assert!(run(&args(&["--man"])).is_ok());
    }

    fn synthetic_meg(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut name_table: Vec<u8> = Vec::new();
        for (name, _) in entries {
            name_table.extend_from_slice(&(name.len() as u16).to_le_bytes());
            name_table.extend_from_slice(name.as_bytes());
        }
        let count = entries.len() as u32;
        let data_start = (24 + name_table.len() + entries.len() * 20) as u32;
        let mut out: Vec<u8> = Vec::new();
        out.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
        out.extend_from_slice(&0x3F7D_70A4u32.to_le_bytes());
        out.extend_from_slice(&data_start.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&(name_table.len() as u32).to_le_bytes());
        out.extend_from_slice(&name_table);
        let mut offset = data_start;
        for (i, (_, blob)) in entries.iter().enumerate() {
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&(i as u32).to_le_bytes());
            out.extend_from_slice(&(blob.len() as u32).to_le_bytes());
            out.extend_from_slice(&offset.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            offset += blob.len() as u32;
        }
        for (_, blob) in entries {
            out.extend_from_slice(blob);
        }
        out
    }

    #[test]
    fn meg_list_extract_refuse_force_and_symlink() {
        let dir = tmpdir("meg");
        let archive_path = dir.join("MAPS.MEG");
        std::fs::write(
            &archive_path,
            synthetic_meg(&[
                ("DATA\\ART\\MAPS\\MOBIUS_BASE_MAP.TED", b"ted-bytes"),
                ("DATA\\MOVIES\\INTRO.CH", b"ch-bytes"),
            ]),
        )
        .unwrap();
        let outdir = dir.join("out");
        assert!(run(&args(&["meg", "list", archive_path.to_str().unwrap()])).is_ok());
        assert!(run(&args(&[
            "meg",
            "extract",
            archive_path.to_str().unwrap(),
            outdir.to_str().unwrap()
        ]))
        .is_ok());
        let ted = outdir
            .join("DATA")
            .join("ART")
            .join("MAPS")
            .join("MOBIUS_BASE_MAP.TED");
        let ch = outdir.join("DATA").join("MOVIES").join("INTRO.CH");
        assert_eq!(std::fs::read(&ted).unwrap(), b"ted-bytes");
        assert_eq!(std::fs::read(&ch).unwrap(), b"ch-bytes");

        // Second extract without --force: refused, exit 1, contents kept.
        std::fs::write(&ted, b"changed").unwrap();
        let e = run(&args(&[
            "meg",
            "extract",
            archive_path.to_str().unwrap(),
            outdir.to_str().unwrap(),
        ]))
        .unwrap_err();
        assert_eq!(e.code, 1);
        assert_eq!(std::fs::read(&ted).unwrap(), b"changed");

        // --force overwrites.
        assert!(run(&args(&[
            "meg",
            "extract",
            "--force",
            archive_path.to_str().unwrap(),
            outdir.to_str().unwrap()
        ]))
        .is_ok());
        assert_eq!(std::fs::read(&ted).unwrap(), b"ted-bytes");

        // Symlink output refused even with --force; target untouched.
        #[cfg(unix)]
        {
            let target = dir.join("target.bin");
            std::fs::write(&target, b"target").unwrap();
            std::fs::remove_file(&ted).unwrap();
            std::os::unix::fs::symlink(&target, &ted).unwrap();
            let e = run(&args(&[
                "meg",
                "extract",
                "--force",
                archive_path.to_str().unwrap(),
                outdir.to_str().unwrap(),
            ]))
            .unwrap_err();
            assert_eq!(e.code, 1);
            assert_eq!(std::fs::read(&target).unwrap(), b"target");
        }

        // Usage errors.
        let e = run(&args(&["meg"])).unwrap_err();
        assert_eq!(e.code, 2);
        let e = run(&args(&["meg", "extract", archive_path.to_str().unwrap()])).unwrap_err();
        assert_eq!(e.code, 2);
        assert!(run(&args(&["meg", "--help"])).is_ok());
        assert!(run(&args(&["meg", "extract", "--help"])).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn meg_extract_rejects_dotdot_entry_before_writing() {
        let dir = tmpdir("meg-dotdot");
        let archive_path = dir.join("EVIL.MEG");
        std::fs::write(
            &archive_path,
            synthetic_meg(&[("..\\EVIL.TED", b"evil"), ("OK.TED", b"ok")]),
        )
        .unwrap();
        let outdir = dir.join("out");
        let e = run(&args(&[
            "meg",
            "extract",
            archive_path.to_str().unwrap(),
            outdir.to_str().unwrap(),
        ]))
        .unwrap_err();
        assert_eq!(e.code, 1);
        assert!(e.msg.contains("..\\EVIL.TED"), "{}", e.msg);
        assert!(e.msg.contains("unsafe"), "{}", e.msg);
        assert!(!dir.join("EVIL.TED").exists());
        assert!(!outdir.join("OK.TED").exists(), "no entry may be written");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn synthetic_vqa() -> Vec<u8> {
        fn chunk(tag: &[u8; 4], payload: &[u8]) -> Vec<u8> {
            let mut v = Vec::new();
            v.extend_from_slice(tag);
            v.extend_from_slice(&(payload.len() as u32).to_be_bytes());
            v.extend_from_slice(payload);
            if payload.len() % 2 == 1 {
                v.push(0);
            }
            v
        }
        let mut hd = vec![0u8; 42];
        hd[0..2].copy_from_slice(&1u16.to_le_bytes());
        hd[6..8].copy_from_slice(&4u16.to_le_bytes());
        hd[8..10].copy_from_slice(&2u16.to_le_bytes());
        hd[10] = 4;
        hd[11] = 2;
        hd[12] = 15;
        hd[13] = 1;
        hd[24..26].copy_from_slice(&22050u16.to_le_bytes());
        hd[26] = 1;
        hd[27] = 8;
        let mut body = Vec::new();
        body.extend_from_slice(&chunk(b"VQHD", &hd));
        body.extend_from_slice(&chunk(b"VPTR", &[0, 0xFF]));
        let mut out = Vec::new();
        out.extend_from_slice(b"FORM");
        out.extend_from_slice(&((body.len() + 4) as u32).to_be_bytes());
        out.extend_from_slice(b"WVQA");
        out.extend_from_slice(&body);
        out
    }

    static FFMPEG_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn vqa_mux_ffmpeg_absent_keeps_frames_exit1() {
        let _guard = FFMPEG_ENV_LOCK.lock().unwrap();
        let dir = tmpdir("vqamuabsent");
        let f = dir.join("clip.vqa");
        std::fs::write(&f, synthetic_vqa()).unwrap();
        let outdir = dir.join("frames");
        let mp4 = dir.join("out.mp4");
        std::env::set_var("CNC_FFMPEG", "/nonexistent-cncassets-test/ffmpeg");
        let e = run(&args(&[
            "vqa",
            "decode",
            f.to_str().unwrap(),
            outdir.to_str().unwrap(),
            "--mux",
            mp4.to_str().unwrap(),
        ]))
        .unwrap_err();
        std::env::remove_var("CNC_FFMPEG");
        assert_eq!(e.code, 1);
        assert!(e.msg.contains("ffmpeg not found"), "{}", e.msg);
        assert!(e.msg.contains("frames kept"), "{}", e.msg);
        assert!(outdir.join("0000.png").exists(), "frames must be kept");
        assert!(!mp4.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn vqa_mux_with_ffmpeg_if_present() {
        let _guard = FFMPEG_ENV_LOCK.lock().unwrap();
        std::env::remove_var("CNC_FFMPEG");
        let present = std::process::Command::new("ffmpeg")
            .arg("-version")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !present {
            return;
        }
        let dir = tmpdir("vqamuok");
        let f = dir.join("clip.vqa");
        std::fs::write(&f, synthetic_vqa()).unwrap();
        let outdir = dir.join("frames");
        let mp4 = dir.join("out.mp4");
        run(&args(&[
            "vqa",
            "decode",
            f.to_str().unwrap(),
            outdir.to_str().unwrap(),
            "--mux",
            mp4.to_str().unwrap(),
        ]))
        .unwrap();
        assert!(
            mp4.exists() && std::fs::metadata(&mp4).unwrap().len() > 0,
            "mp4 missing"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn encode_test_palette() -> [u8; 768] {
        let mut pal = [0u8; 768];
        pal[3..6].copy_from_slice(&[255, 0, 0]);
        pal[6..9].copy_from_slice(&[0, 255, 0]);
        pal[9..12].copy_from_slice(&[0, 0, 255]);
        pal
    }

    fn write_encode_frames(
        dir: &Path,
        pal: &[u8; 768],
        frames: &[Vec<u8>],
        w: u32,
        h: u32,
    ) -> Vec<Vec<u8>> {
        std::fs::create_dir_all(dir).unwrap();
        let mut expected = Vec::new();
        for (i, indices) in frames.iter().enumerate() {
            let rgba: Vec<u8> = indices
                .iter()
                .flat_map(|&idx| {
                    let idx = idx as usize;
                    [pal[idx * 3], pal[idx * 3 + 1], pal[idx * 3 + 2], 255]
                })
                .collect();
            let path = dir.join(format!("{:04}.png", i));
            imaging::Image::from_rgba(w, h, rgba.clone())
                .unwrap()
                .save(&path)
                .unwrap();
            expected.push(imaging::quantize_nearest(&rgba, pal));
        }
        expected
    }

    #[test]
    fn aud_encode_ima_westwood_roundtrip_and_unknown_codec() {
        let dir = tmpdir("audcodec");
        let mut samples: Vec<i16> = (0..256)
            .map(|i| (8000.0 * (2.0 * std::f64::consts::PI * i as f64 / 64.0).sin()).round() as i16)
            .collect();
        samples.extend(std::iter::repeat(1000i16).take(256));
        let audio = cnc_aud::Audio::new(22050, 1, samples.clone());
        let wav = dir.join("horn.wav");
        std::fs::write(&wav, cnc_aud::wav_bytes(&audio)).unwrap();
        let wav_s = wav.to_str().unwrap();

        let ima = dir.join("horn-ima.aud");
        run(&args(&[
            "aud",
            "encode",
            "--codec",
            "ima",
            wav_s,
            ima.to_str().unwrap(),
        ]))
        .unwrap();
        let ima_bytes = std::fs::read(&ima).unwrap();
        assert_eq!(ima_bytes[11], 99);
        let decoded = cnc_aud::Audio::decode(&ima_bytes).unwrap();
        assert_eq!(decoded.samples.len(), samples.len());
        let err = decoded
            .samples
            .iter()
            .zip(&samples)
            .map(|(a, b)| (*a as i32 - *b as i32).abs())
            .max()
            .unwrap_or(0);
        assert!(err <= 4096, "IMA max err {err} exceeds bound");

        let west = dir.join("horn-west.aud");
        run(&args(&[
            "aud",
            "encode",
            "--codec",
            "westwood",
            wav_s,
            west.to_str().unwrap(),
        ]))
        .unwrap();
        let west_bytes = std::fs::read(&west).unwrap();
        assert_eq!(west_bytes[11], 1);
        let decoded = cnc_aud::Audio::decode(&west_bytes).unwrap();
        assert_eq!(decoded.samples, samples);

        let e = run(&args(&[
            "aud",
            "encode",
            "--codec",
            "bogus",
            wav_s,
            dir.join("x.aud").to_str().unwrap(),
        ]))
        .unwrap_err();
        assert_eq!(e.code, 2);
        assert!(e.msg.contains("bogus"), "{}", e.msg);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn mix_create_encrypted_list_find_extract() {
        let dir = tmpdir("mixenc");
        let payload = dir.join("payload.txt");
        std::fs::write(&payload, b"encrypted payload bytes").unwrap();
        let archive = dir.join("enc.mix");
        let arch_s = archive.to_str().unwrap();
        run(&args(&[
            "mix",
            "create",
            "--encrypted",
            arch_s,
            payload.to_str().unwrap(),
        ]))
        .unwrap();
        run(&args(&["mix", "list", arch_s])).unwrap();
        run(&args(&["mix", "find", arch_s, "payload.txt"])).unwrap();
        let outdir = dir.join("out");
        run(&args(&["mix", "extract", arch_s, outdir.to_str().unwrap()])).unwrap();
        let extracted: Vec<_> = std::fs::read_dir(&outdir)
            .unwrap()
            .filter_map(|e| e.ok())
            .collect();
        assert_eq!(extracted.len(), 1);
        assert_eq!(
            std::fs::read(extracted[0].path()).unwrap(),
            b"encrypted payload bytes"
        );
        let e = run(&args(&[
            "mix",
            "create",
            "--bogus",
            arch_s,
            payload.to_str().unwrap(),
        ]))
        .unwrap_err();
        assert_eq!(e.code, 2);
        assert!(e.msg.contains("--bogus"), "{}", e.msg);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn vqa_encode_roundtrip_missing_palette_and_bad_dims() {
        let dir = tmpdir("vqaenc");
        let pal = encode_test_palette();
        let pal_path = dir.join("game.pal");
        std::fs::write(&pal_path, pal).unwrap();
        let pal_s = pal_path.to_str().unwrap();
        let frames_dir = dir.join("frames");
        let f0: Vec<u8> = (0..64).map(|i| [1u8, 2, 3, 0][i % 4]).collect();
        let f1: Vec<u8> = (0..64).map(|i| [3u8, 0, 2, 1][i % 4]).collect();
        let expected = write_encode_frames(&frames_dir, &pal, &[f0, f1], 8, 8);
        let out = dir.join("clip.vqa");
        run(&args(&[
            "vqa",
            "encode",
            frames_dir.to_str().unwrap(),
            out.to_str().unwrap(),
            "--palette",
            pal_s,
            "--fps",
            "20",
        ]))
        .unwrap();
        let decoded = cnc_vqa::decode_vqa(&std::fs::read(&out).unwrap()).unwrap();
        assert_eq!(decoded.animation.frames, expected);
        assert_eq!(decoded.animation.fps, 20.0);

        let e = run(&args(&[
            "vqa",
            "encode",
            frames_dir.to_str().unwrap(),
            dir.join("x.vqa").to_str().unwrap(),
        ]))
        .unwrap_err();
        assert_eq!(e.code, 2);
        assert!(e.msg.contains("--palette"), "{}", e.msg);

        let bad_dir = dir.join("badframes");
        write_encode_frames(&bad_dir, &pal, &[vec![1u8; 48]], 6, 8);
        let bad_out = dir.join("bad.vqa");
        let e = run(&args(&[
            "vqa",
            "encode",
            bad_dir.to_str().unwrap(),
            bad_out.to_str().unwrap(),
            "--palette",
            pal_s,
        ]))
        .unwrap_err();
        assert_eq!(e.code, 1);
        assert!(e.msg.contains("multiple of 4"), "{}", e.msg);
        assert!(!bad_out.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn wsa_encode_roundtrip_and_missing_palette() {
        let dir = tmpdir("wsaenc");
        let pal = encode_test_palette();
        let pal_path = dir.join("game.pal");
        std::fs::write(&pal_path, pal).unwrap();
        let pal_s = pal_path.to_str().unwrap();
        let frames_dir = dir.join("frames");
        let f0: Vec<u8> = (0..64).map(|i| [1u8, 2, 3, 0][i % 4]).collect();
        let f1: Vec<u8> = (0..64).map(|i| [0u8, 3, 2, 1][i % 4]).collect();
        let expected = write_encode_frames(&frames_dir, &pal, &[f0, f1], 8, 8);
        let out = dir.join("clip.wsa");
        run(&args(&[
            "wsa",
            "encode",
            frames_dir.to_str().unwrap(),
            out.to_str().unwrap(),
            "--palette",
            pal_s,
        ]))
        .unwrap();
        let decoded = cnc_vqa::decode_wsa(&std::fs::read(&out).unwrap()).unwrap();
        assert_eq!(decoded.frames, expected);

        let e = run(&args(&[
            "wsa",
            "encode",
            frames_dir.to_str().unwrap(),
            dir.join("x.wsa").to_str().unwrap(),
        ]))
        .unwrap_err();
        assert_eq!(e.code, 2);
        assert!(e.msg.contains("--palette"), "{}", e.msg);
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn pal_merge_and_remap_roundtrip_and_bad_map() {
        let dir = tmpdir("palmerge");
        let mut a = [0u8; 768];
        a[3..6].copy_from_slice(&[255, 0, 0]); // index1 red; index0 black
        let mut b = [0u8; 768];
        b[0..3].copy_from_slice(&[0, 255, 0]); // index0 green
        b[3..6].copy_from_slice(&[0, 0, 255]); // index1 blue
        let a_path = dir.join("a.pal");
        let b_path = dir.join("b.pal");
        std::fs::write(&a_path, a).unwrap();
        std::fs::write(&b_path, b).unwrap();
        let merged_path = dir.join("merged.pal");
        run(&args(&[
            "pal",
            "merge",
            a_path.to_str().unwrap(),
            b_path.to_str().unwrap(),
            merged_path.to_str().unwrap(),
        ]))
        .unwrap();
        let merged = std::fs::read(&merged_path).unwrap();
        assert_eq!(&merged[0..3], &[0, 255, 0], "black a index takes b");
        assert_eq!(&merged[3..6], &[255, 0, 0], "non-black a index kept");

        // Remap: swap indices 0 and 1, identity elsewhere.
        let mut map = (0..256).collect::<Vec<u32>>();
        map[0] = 1;
        map[1] = 0;
        let map_path = dir.join("map.txt");
        let map_text = map
            .iter()
            .map(|v| v.to_string())
            .collect::<Vec<_>>()
            .join(" ");
        std::fs::write(&map_path, &map_text).unwrap();
        let out_path = dir.join("remapped.pal");
        run(&args(&[
            "pal",
            "remap",
            a_path.to_str().unwrap(),
            map_path.to_str().unwrap(),
            out_path.to_str().unwrap(),
        ]))
        .unwrap();
        let remapped = std::fs::read(&out_path).unwrap();
        assert_eq!(
            &remapped[0..3],
            &[255, 0, 0],
            "out[0] = pal[map[0]] = pal[1]"
        );
        assert_eq!(&remapped[3..6], &[0, 0, 0], "out[1] = pal[map[1]] = pal[0]");

        // Bad maps: wrong count and out-of-range both Err naming the map file.
        let short_path = dir.join("short.txt");
        std::fs::write(&short_path, "0 1 2").unwrap();
        let e = run(&args(&[
            "pal",
            "remap",
            a_path.to_str().unwrap(),
            short_path.to_str().unwrap(),
            dir.join("x.pal").to_str().unwrap(),
        ]))
        .unwrap_err();
        assert_eq!(e.code, 1);
        assert!(e.msg.contains("short.txt"), "{}", e.msg);
        assert!(e.msg.contains("256"), "{}", e.msg);

        let mut bad = map.clone();
        bad[5] = 256;
        let bad_path = dir.join("bad.txt");
        std::fs::write(
            &bad_path,
            bad.iter()
                .map(|v| v.to_string())
                .collect::<Vec<_>>()
                .join("\n"),
        )
        .unwrap();
        let e = run(&args(&[
            "pal",
            "remap",
            a_path.to_str().unwrap(),
            bad_path.to_str().unwrap(),
            dir.join("y.pal").to_str().unwrap(),
        ]))
        .unwrap_err();
        assert_eq!(e.code, 1);
        assert!(e.msg.contains("bad.txt"), "{}", e.msg);
        assert!(e.msg.contains("256"), "{}", e.msg);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn mix_extract_refuses_existing_unless_force() {
        let dir = tmpdir("mixforce");
        let archive = dir.join("test.mix");
        mix::create(
            &archive,
            &[
                ("AAA.TXT".to_string(), b"aaa-data".to_vec()),
                ("BBB.TXT".to_string(), b"bbb-data".to_vec()),
            ],
        )
        .unwrap();
        let outdir = dir.join("out");
        std::fs::create_dir_all(&outdir).unwrap();
        std::fs::write(outdir.join("AAA.TXT"), b"old").unwrap();
        let arch = archive.to_str().unwrap();
        let out = outdir.to_str().unwrap();
        let e = run(&args(&[
            "mix", "extract", arch, out, "--name", "AAA.TXT", "--name", "BBB.TXT",
        ]))
        .unwrap_err();
        assert_eq!(e.code, 1);
        assert_eq!(std::fs::read(outdir.join("AAA.TXT")).unwrap(), b"old");
        assert_eq!(
            std::fs::read(outdir.join("BBB.TXT")).unwrap(),
            b"bbb-data",
            "other files still extracted"
        );
        run(&args(&[
            "mix", "extract", "--force", arch, out, "--name", "AAA.TXT",
        ]))
        .unwrap();
        assert_eq!(std::fs::read(outdir.join("AAA.TXT")).unwrap(), b"aaa-data");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn palette_low_bits_helper() {
        let mut pal = [0u8; 768];
        assert!(!palette_has_low_bits(&pal));
        pal[0] = 4;
        pal[1] = 252;
        assert!(!palette_has_low_bits(&pal));
        pal[2] = 1;
        assert!(palette_has_low_bits(&pal));
        pal[2] = 0;
        pal[3] = 255;
        assert!(palette_has_low_bits(&pal));
    }
}
