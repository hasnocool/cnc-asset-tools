//! `cncassets` — CLI for C&C Remastered asset archives and formats.
//!
//! Hand-rolled argument parsing (no clap). Commands follow the AGENTS.md CLI
//! contract; see `usage()` for the full listing. Exit codes: 0 success,
//! 1 runtime error, 2 usage error (usage errors on stderr).
//! Error prefix: `cncassets: {msg}` on stderr (one prefix for this binary).
//!
//! Sibling crates called per their frozen APIs: `cnc-mix`, `cnc-shp`,
//! `cnc-aud`, `cnc-vqa`, `cnc-imaging`.
//!
//! Note on palettes: `shp render` and `vqa/wsa decode` need a 256-colour
//! palette. `--palette <file>` reads one (raw 768 bytes via `cnc_imaging`);
//! if the file embeds its own palette that wins. With neither, a grayscale
//! ramp (index i -> RGB (i,i,i)) is used — documented fallback, not a
//! faithful colour match. VQA audio is written at the file's real sample
//! rate and channel count, as exposed by the VQA decoder.

use cnc_imaging as imaging;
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
        "shp" => cmd_shp(rest),
        "aud" => cmd_aud(rest),
        "vqa" => cmd_vqa(rest),
        "wsa" => cmd_wsa(rest),
        "img" => cmd_img(rest),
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
        ("mix", "extract") => "usage: cncassets mix extract <archive> <outdir> [--name <n>]...\n  --name is reduced to its final file-name component; writes stay in <outdir>.\n  example: cncassets mix extract game.mix out --name audio.aud\n",
        ("mix", "create") => "usage: cncassets mix create <archive> <file>...\n  example: cncassets mix create out.mix file.txt\n",
        ("mix", _) => "usage:\n  cncassets mix list [--json] <archive>\n  cncassets mix find [--json] <archive> <name>\n  cncassets mix extract <archive> <outdir> [--name <n>]...\n  cncassets mix create <archive> <file>...\n",
        ("shp", "info") => "usage: cncassets shp info [--json] <file>\n  example: cncassets shp info unit.shp\n",
        ("shp", "render") => "usage: cncassets shp render <file> [--frame N=0|--all] [--palette <pal>] <out.png|outdir>\n  no --palette: grayscale ramp fallback (stderr note).\n  example: cncassets shp render unit.shp --frame 0 unit.png\n",
        ("shp", _) => "usage:\n  cncassets shp info [--json] <file>\n  cncassets shp render <file> [--frame N=0|--all] [--palette <pal>] <out.png|outdir>\n",
        ("aud", "info") => "usage: cncassets aud info [--json] <file>\n  example: cncassets aud info horn.aud\n",
        ("aud", "decode") => "usage: cncassets aud decode <file> <out.wav>\n  example: cncassets aud decode horn.aud horn.wav\n",
        ("aud", _) => "usage:\n  cncassets aud info [--json] <file>\n  cncassets aud decode <file> <out.wav>\n",
        ("vqa", "info") => "usage: cncassets vqa info [--json] <file>\n  example: cncassets vqa info intro.vqa\n",
        ("vqa", "decode") => "usage: cncassets vqa decode <file> <outdir> [--palette <pal>] [--audio <out.wav>]\n  example: cncassets vqa decode intro.vqa frames\n",
        ("vqa", _) => "usage:\n  cncassets vqa info [--json] <file>\n  cncassets vqa decode <file> <outdir> [--palette <pal>] [--audio <out.wav>]\n",
        ("wsa", "decode") => "usage: cncassets wsa decode <file> [--palette <pal>] <outdir>\n  example: cncassets wsa decode intro.wsa frames\n",
        ("wsa", _) => "usage: cncassets wsa decode <file> [--palette <pal>] <outdir>\n",
        ("img", "info") => "usage: cncassets img info [--json] <file>\n  example: cncassets img info icon.pcx\n",
        ("img", "convert") => "usage: cncassets img convert <in> <out.{png,tga,bmp,ppm}>\n  example: cncassets img convert icon.pcx icon.png\n",
        ("img", _) => "usage:\n  cncassets img info [--json] <file>\n  cncassets img convert <in> <out.{png,tga,bmp,ppm}>\n",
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
     \x20 cncassets mix extract <archive> <outdir> [--name <n>]...\n\
     \x20 cncassets mix create <archive> <file>...\n\
     \x20 cncassets shp info [--json] <file>\n\
     \x20 cncassets shp render <file> [--frame N=0|--all] [--palette <pal>] <out.png|outdir>\n\
     \x20 cncassets aud info [--json] <file>\n\
     \x20 cncassets aud decode <file> <out.wav>\n\
     \x20 cncassets vqa info [--json] <file>\n\
     \x20 cncassets vqa decode <file> <outdir> [--palette <pal>] [--audio <out.wav>]\n\
     \x20 cncassets wsa decode <file> [--palette <pal>] <outdir>\n\
     \x20 cncassets img info [--json] <file>\n\
     \x20 cncassets img convert <in> <out.{png,tga,bmp,ppm}>\n\
     \n\
     notes:\n\
     \x20 palette: shp render / vqa decode / wsa decode use --palette <pal> if given,\n\
     \x20 else embedded palette if present, else grayscale ramp (stderr note).\n\
     \x20 discover with no install found exits 0 (text guidance; --json: \"install\": null).\n\
     \x20 mix extract --name is reduced to its final file-name component; writes stay in <outdir>.\n\
     \x20 errors: `cncassets: {msg}` on stderr.\n\
     \x20 exit codes: 0 success, 1 runtime error, 2 usage error.\n\
     \n\
     examples:\n\
     \x20 cncassets discover\n\
     \x20 cncassets inspect game.mix\n\
     \x20 cncassets mix list game.mix\n\
     \x20 cncassets mix find game.mix audio.aud\n\
     \x20 cncassets mix extract game.mix out --name audio.aud\n\
     \x20 cncassets mix create out.mix file.txt\n\
     \x20 cncassets shp info unit.shp\n\
     \x20 cncassets shp render unit.shp --frame 0 unit.png\n\
     \x20 cncassets aud info horn.aud\n\
     \x20 cncassets aud decode horn.aud horn.wav\n\
     \x20 cncassets vqa info intro.vqa\n\
     \x20 cncassets vqa decode intro.vqa frames\n\
     \x20 cncassets wsa decode intro.wsa frames\n\
     \x20 cncassets img info icon.pcx\n\
     \x20 cncassets img convert icon.pcx icon.png\n"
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
        && &bytes[2..4] == &[0x00, 0x05]
        && &bytes[4..6] == &[0x0E, 0x00]
        && &bytes[6..8] == &[0x14, 0x00]
        && &bytes[14..16] == &[0x12, 0x10]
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
            "mix needs a subcommand (list/find/extract/create)",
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
            let (names, rest) = take_name_flags(rest)?;
            reject_unknown_flags(&rest, &[])?;
            if rest.len() != 2 {
                return Err(CliError::usage(
                    "mix extract needs <archive> <outdir> [--name <n>]...",
                ));
            }
            cmd_mix_extract(&rest[0], &rest[1], &names)
        }
        "create" => {
            reject_unknown_flags(rest, &[])?;
            if rest.len() < 2 {
                return Err(CliError::usage("mix create needs <archive> <file>..."));
            }
            cmd_mix_create(&rest[0], &rest[1..])
        }
        other => Err(CliError::usage(format!("unknown mix subcommand '{other}'"))),
    }
}

fn open_mix(path: &str) -> Result<mix::MixArchive, String> {
    mix::MixArchive::open(Path::new(path)).map_err(|e| format!("{path}: {e}"))
}

fn cmd_mix_extract(archive_path: &str, outdir: &str, names: &[String]) -> CliResult<()> {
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

    for entry in targets {
        let data = archive
            .read(entry.id)
            .ok_or_else(|| format!("{archive_path}: cannot read {:08X}", entry.id))?;
        let out_name = match name_by_id.get(&entry.id) {
            Some(name) => {
                // Known extension keeps it; otherwise .bin, per the contract.
                let has_ext = Path::new(name).extension().map_or(false, |e| !e.is_empty());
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
        std::fs::write(&out_path, data).map_err(|e| format!("{}: {e}", out_path.display()))?;
        println!("{} -> {}", out_name, out_path.display());
    }
    Ok(())
}

fn cmd_mix_create(archive_path: &str, files: &[String]) -> CliResult<()> {
    let mut entries = Vec::with_capacity(files.len());
    for file in files {
        let data = read_file(file)?;
        let stem = Path::new(file)
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| format!("{file}: no usable file stem"))?;
        entries.push((stem.to_string(), data));
    }
    mix::create(Path::new(archive_path), &entries).map_err(|e| format!("{archive_path}: {e}"))?;
    println!("{}: {} files written", archive_path, entries.len());
    Ok(())
}

// ---------------------------------------------------------------------------
// shp
// ---------------------------------------------------------------------------

fn cmd_shp(args: &[String]) -> CliResult<()> {
    let Some(sub) = args.first() else {
        return Err(CliError::usage("shp needs a subcommand (info/render)"));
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

// ---------------------------------------------------------------------------
// aud
// ---------------------------------------------------------------------------

fn cmd_aud(args: &[String]) -> CliResult<()> {
    let Some(sub) = args.first() else {
        return Err(CliError::usage("aud needs a subcommand (info/decode)"));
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
        other => Err(CliError::usage(format!("unknown aud subcommand '{other}'"))),
    }
}

// ---------------------------------------------------------------------------
// vqa / wsa
// ---------------------------------------------------------------------------

fn cmd_vqa(args: &[String]) -> CliResult<()> {
    let Some(sub) = args.first() else {
        return Err(CliError::usage("vqa needs a subcommand (info/decode)"));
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
            reject_unknown_flags(&rest, &[])?;
            if rest.len() != 2 {
                return Err(CliError::usage(
                    "vqa decode needs <file> <outdir> [--palette <pal>] [--audio <out.wav>]",
                ));
            }
            decode_vqa_to_dir(
                &rest[0],
                Path::new(&rest[1]),
                palette_flag.as_deref(),
                audio_flag.as_deref(),
            )
        }
        other => Err(CliError::usage(format!("unknown vqa subcommand '{other}'"))),
    }
}

fn decode_vqa_to_dir(
    file: &str,
    outdir: &Path,
    palette_flag: Option<&str>,
    audio_flag: Option<&str>,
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

    if let Some(dest) = audio_flag {
        match &vqa.audio {
            Some(a) => {
                let audio = cnc_aud::Audio::new(a.sample_rate, a.channels, a.samples.clone());
                cnc_aud::write_wav(Path::new(dest), &audio).map_err(|e| format!("{dest}: {e}"))?;
            }
            None => return Err(CliError::runtime(format!("{file}: no audio stream"))),
        }
        println!("audio -> {dest}");
    }
    Ok(())
}

fn cmd_wsa(args: &[String]) -> CliResult<()> {
    if args.first().map(String::as_str) != Some("decode") {
        return Err(CliError::usage(
            "wsa needs a subcommand (decode <file> [--palette <pal>] <outdir>)",
        ));
    }
    let (palette_flag, rest) = take_flag("--palette", &args[1..])?;
    reject_unknown_flags(&rest, &[])?;
    if rest.len() != 2 {
        return Err(CliError::usage(
            "wsa decode needs <file> [--palette <pal>] <outdir>",
        ));
    }
    let bytes = read_file(&rest[0])?;
    let anim = cnc_vqa::decode_wsa(&bytes).map_err(|e| format!("{}: {e}", rest[0]))?;

    let palette = match (anim.palette, palette_flag) {
        (Some(p), _) => p,
        (None, Some(p)) => load_palette(&p)?,
        (None, None) => {
            eprintln!("note: WSA has no embedded palette; using grayscale ramp");
            imaging::grayscale_palette()
        }
    };

    let outdir = Path::new(&rest[1]);
    std::fs::create_dir_all(outdir).map_err(|e| format!("{}: {e}", outdir.display()))?;
    let total = anim.frames.len();
    for (i, img) in anim.render_rgba(&palette).iter().enumerate() {
        let dest = outdir.join(format!("{:04}.png", i));
        let conv = imaging::Image::from_rgba(img.width, img.height, img.rgba.clone())
            .map_err(|e| format!("{e:?}"))?;
        conv.save(&dest)
            .map_err(|e| format!("{}: {e}", dest.display()))?;
        // Stderr progress every 50 frames; silent for short clips (<50).
        if total >= 50 && (i + 1) % 50 == 0 {
            eprintln!("frame {}/{total}", i + 1);
        }
    }
    println!(
        "{}: {} frames written to {}",
        rest[0],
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
}
