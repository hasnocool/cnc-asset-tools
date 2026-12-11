//! `cncassets` — CLI for C&C Remastered asset archives and formats.
//!
//! Hand-rolled argument parsing (no clap). Commands follow the AGENTS.md CLI
//! contract; see `usage()` for the full listing. Exit codes: 0 success,
//! 1 error (message on stderr).
//!
//! Sibling crates called per their frozen APIs: `cnc-mix`, `cnc-shp`,
//! `cnc-aud`, `cnc-vqa`, `cnc-imaging`.
//!
//! Note on palettes: `shp render` and `vqa/wsa decode` need a 256-colour
//! palette. `--palette <file>` reads one (raw 768 bytes via `cnc_imaging`);
//! if the file embeds its own palette that wins. With neither, a grayscale
//! ramp (index i -> RGB (i,i,i)) is used — documented fallback, not a
//! faithful colour match. VQA audio is written at 22050 Hz mono, the format's
//! standard rate; the VQA decoder does not expose the file's real rate.

use cnc_imaging as imaging;
use cnc_mix as mix;
use cnc_shp as shp;
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("cncassets: {msg}");
            ExitCode::from(1)
        }
    }
}

fn run(args: &[String]) -> Result<(), String> {
    let cmd = args.first().ok_or_else(|| usage().to_string())?;
    let rest = &args[1..];
    // Consistent choice: subcommand `--help`/`-h` anywhere prints top-level
    // usage and exits 0 (same as bare `--help`).
    if rest.iter().any(|a| a == "--help" || a == "-h") {
        print!("{}", usage());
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
        other => Err(format!("unknown command '{other}'\n\n{}", usage())),
    }
}

fn usage() -> &'static str {
    "usage:\n\
     \x20 cncassets discover [--json]\n\
     \x20 cncassets inspect <file>\n\
     \x20 cncassets mix list <archive>\n\
     \x20 cncassets mix find <archive> <name>\n\
     \x20 cncassets mix extract <archive> <outdir> [--name <n>]...\n\
     \x20 cncassets mix create <archive> <file>...\n\
     \x20 cncassets shp info <file>\n\
     \x20 cncassets shp render <file> [--frame N|--all] [--palette <pal>] <out.png|outdir>\n\
     \x20 cncassets aud info <file>\n\
     \x20 cncassets aud decode <file> <out.wav>\n\
     \x20 cncassets vqa info <file>\n\
     \x20 cncassets vqa decode <file> <outdir> [--palette <pal>] [--audio <out.wav>]\n\
     \x20 cncassets wsa decode <file> [--palette <pal>] <outdir>\n\
     \x20 cncassets img info <file>\n\
     \x20 cncassets img convert <in> <out.{png,tga,bmp,ppm}>\n"
}

// ---------------------------------------------------------------------------
// helpers
// ---------------------------------------------------------------------------

fn read_file(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("cannot read {path}: {e}"))
}

/// Extract repeated `--name <n>` flags, returning (names, remaining args).
fn take_name_flags(args: &[String]) -> Result<(Vec<String>, Vec<String>), String> {
    let mut names = Vec::new();
    let mut rest = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--name" {
            let v = args.get(i + 1).filter(|v| !v.starts_with("--"))
                .ok_or("--name needs a value")?;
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
fn take_flag(flag: &str, args: &[String]) -> Result<(Option<String>, Vec<String>), String> {
    let mut value = None;
    let mut rest = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == flag {
            let v = args.get(i + 1).filter(|v| !v.starts_with("--"))
                .ok_or_else(|| format!("{flag} needs a value"))?;
            value = Some(v.clone());
            i += 2;
        } else {
            rest.push(args[i].clone());
            i += 1;
        }
    }
    Ok((value, rest))
}

/// Error naming any `--*` arg not in `allowed`.
fn reject_unknown_flags(rest: &[String], allowed: &[&str]) -> Result<(), String> {
    for a in rest {
        if a.starts_with("--") && !allowed.contains(&a.as_str()) {
            return Err(format!("unknown flag '{a}'"));
        }
    }
    Ok(())
}

fn one_arg(rest: &[String], cmd: &str) -> Result<String, String> {
    reject_unknown_flags(rest, &[])?;
    if rest.len() != 1 {
        return Err(format!("{cmd} takes exactly one argument"));
    }
    Ok(rest[0].clone())
}

fn load_palette(path: &str) -> Result<[u8; 768], String> {
    imaging::read_pal(Path::new(path)).map_err(|e| format!("palette {path}: {e}"))
}

/// Grayscale ramp fallback: index i -> RGB (i, i, i).
fn grayscale_palette() -> [u8; 768] {
    let mut pal = [0u8; 768];
    for i in 0..256u16 {
        pal[(i * 3) as usize] = i as u8;
        pal[(i * 3 + 1) as usize] = i as u8;
        pal[(i * 3 + 2) as usize] = i as u8;
    }
    pal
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
fn le_u32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn shp_layout_plausible(bytes: &[u8], frames: usize) -> bool {
    let table_end = match 14usize.checked_add((frames + 2) * 8) {
        Some(v) if v <= bytes.len() => v,
        _ => return false,
    };
    for i in 0..frames {
        let o = 14 + i * 8;
        let v = le_u32(bytes, o);
        let fmt = (v >> 24) as u8;
        let off = (v & 0x00FF_FFFF) as usize;
        if !matches!(fmt, 0x80 | 0x40 | 0x20) || off < table_end || off >= bytes.len() {
            return false;
        }
    }
    true
}

fn sniff(bytes: &[u8], hint_name: &str) -> Kind {
    let hint = hint_name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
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
    if bytes.len() >= 128
        && bytes[0] == 0x0A
        && matches!(bytes[1], 0 | 2 | 3 | 4 | 5)
        && matches!(bytes[2], 0 | 1)
    {
        return Kind::Pcx;
    }
    if bytes.len() >= 18 && &bytes[bytes.len() - 18..] == b"TRUEVISION-XFILE.\0" {
        return Kind::Tga;
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"FORM" && &bytes[8..12] == b"WVQA" {
        return Kind::Vqa;
    }
    // Westwood AUD: u16 sample rate, i32 data size, codec at byte 11.
    if bytes.len() >= 12 {
        let rate = le_u16(bytes, 0);
        let data_size = le_u32(bytes, 2);
        let codec = bytes[11];
        if (4000..=48000).contains(&rate)
            && data_size > 0
            && data_size as usize <= bytes.len().saturating_sub(12)
            && matches!(codec, 0 | 1 | 99)
        {
            return Kind::Aud;
        }
    }
    // MIX: classic (count>0, total size == length) or newer 10-byte header.
    if bytes.len() >= 6 {
        let first = le_u16(bytes, 0);
        let size = le_u32(bytes, 2);
        if first > 0 && size as usize == bytes.len() {
            return Kind::Mix;
        }
    }
    if bytes.len() >= 10
        && le_u16(bytes, 0) == 0
        && le_u16(bytes, 4) > 0
        && le_u32(bytes, 6) as usize == bytes.len()
    {
        return Kind::Mix;
    }
    // Extension hints beat the ambiguous SHP/WSA header.
    match hint.as_str() {
        "shp" => return Kind::Shp,
        "wsa" => return Kind::Wsa,
        "vqa" => return Kind::Vqa,
        "aud" => return Kind::Aud,
        "mix" => return Kind::Mix,
        "pal" => return Kind::Pal,
        _ => {}
    }
    // SHP and WSA share the frame/width/height header; the WSA offset table
    // ends exactly at the file end (plus palette when flagged).
    if bytes.len() >= 14 {
        let frames = le_u16(bytes, 0) as usize;
        let w = le_u16(bytes, 6) as usize;
        let h = le_u16(bytes, 8) as usize;
        if frames > 0 && w > 0 && h > 0 && w <= 2048 && h <= 2048 {
            let n = frames + 2;
            if let Some(off_table_end) = 14usize.checked_add(n * 4) {
                if off_table_end <= bytes.len() {
                    let mut prev = 0usize;
                    let mut monotonic = true;
                    for i in 0..n {
                        let off = le_u32(bytes, 14 + i * 4) as usize;
                        if off < off_table_end || off > bytes.len() + 768 || (i > 0 && off < prev) {
                            monotonic = false;
                            break;
                        }
                        prev = off;
                    }
                    let flags = le_u16(bytes, 12);
                    let pal = if flags & 1 != 0 { 768 } else { 0 };
                    if monotonic && (prev == bytes.len() || prev + pal == bytes.len()) {
                        return Kind::Wsa;
                    }
                }
            }
            if shp_layout_plausible(bytes, frames) {
                return Kind::Shp;
            }
        }
    }
    if !bytes.is_empty() && bytes.len() % 768 == 0 {
        return Kind::Pal;
    }
    Kind::Unknown
}

// ---------------------------------------------------------------------------
// discover
// ---------------------------------------------------------------------------

fn cmd_discover(args: &[String]) -> Result<(), String> {
    reject_unknown_flags(args, &["--json"])?;
    let json = args.iter().any(|a| a == "--json");
    let others: Vec<_> = args.iter().filter(|a| !a.starts_with("--")).collect();
    if !others.is_empty() {
        return Err("discover takes no positional arguments".into());
    }

    let install = mix::discover_install();
    let mixes = install.as_ref().map(|p| mix::mixes_in(p)).unwrap_or_default();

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

fn cmd_inspect(args: &[String]) -> Result<(), String> {
    let path = one_arg(args, "inspect")?;
    let bytes = read_file(&path)?;
    let kind = sniff(&bytes, &path);

    let name = match kind {
        Kind::Mix => describe_mix(&bytes)?,
        Kind::Shp => describe_shp(&bytes)?,
        Kind::Vqa => describe_vqa(&bytes)?,
        Kind::Wsa => describe_wsa(&bytes)?,
        Kind::Aud => describe_aud(&bytes)?,
        Kind::Pcx => describe_image(&bytes, &path, "PCX")?,
        Kind::Tga => describe_image(&bytes, &path, "TGA")?,
        Kind::Bmp => describe_image(&bytes, &path, "BMP")?,
        Kind::Pal => format!("PAL raw palette ({} bytes = {} colours)", bytes.len(), bytes.len() / 3),
        Kind::Fnt => describe_fnt(&bytes)?,
        Kind::Tileset => describe_tileset(&bytes)?,
        Kind::Unknown => format!("unknown format ({} bytes)", bytes.len()),
    };
    println!("{path}: {name}");
    Ok(())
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
        anim.width, anim.height, anim.fps, anim.frames.len(), anim.palette.is_some()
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

fn cmd_mix(args: &[String]) -> Result<(), String> {
    let sub = args.first().ok_or("mix needs a subcommand (list/find/extract/create)")?;
    let rest = &args[1..];
    match sub.as_str() {
        "list" => {
            let path = one_arg(rest, "mix list")?;
            let archive = open_mix(&path)?;
            println!("{path}: {} entries", archive.entries().len());
            for e in archive.entries() {
                println!("  {:08X}  offset {:8}  size {:8}", e.id, e.offset, e.size);
            }
            Ok(())
        }
        "find" => {
            reject_unknown_flags(rest, &[])?;
            if rest.len() != 2 {
                return Err("mix find takes <archive> <name>".into());
            }
            let archive = open_mix(&rest[0])?;
            match archive.find_name(&rest[1]) {
                Some(id) => {
                    println!("{:08X}", id);
                    Ok(())
                }
                None => Err(format!("'{}' not in {}", rest[1], rest[0])),
            }
        }
        "extract" => {
            let (names, rest) = take_name_flags(rest)?;
            reject_unknown_flags(&rest, &[])?;
            if rest.len() != 2 {
                return Err("mix extract takes <archive> <outdir> [--name <n>]...".into());
            }
            cmd_mix_extract(&rest[0], &rest[1], &names)
        }
        "create" => {
            reject_unknown_flags(rest, &[])?;
            if rest.len() < 2 {
                return Err("mix create takes <archive> <file>...".into());
            }
            cmd_mix_create(&rest[0], &rest[1..])
        }
        other => Err(format!("unknown mix subcommand '{other}'")),
    }
}

fn open_mix(path: &str) -> Result<mix::MixArchive, String> {
    mix::MixArchive::open(Path::new(path)).map_err(|e| format!("{path}: {e}"))
}

fn cmd_mix_extract(archive_path: &str, outdir: &str, names: &[String]) -> Result<(), String> {
    let archive = open_mix(archive_path)?;
    std::fs::create_dir_all(outdir).map_err(|e| format!("{outdir}: {e}"))?;

    // --name entries map crc id -> display name; ids without a name land as
    // <ID>.bin. With no --name at all, extract everything.
    let mut name_by_id = std::collections::HashMap::new();
    for name in names {
        let id = mix::crc_name(name);
        if archive.find_name(name).is_none() {
            return Err(format!("'{}' not in {}", name, archive_path));
        }
        name_by_id.insert(id, name.clone());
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
                let has_ext = Path::new(name)
                    .extension()
                    .map_or(false, |e| !e.is_empty());
                if has_ext {
                    name.clone()
                } else {
                    format!("{name}.bin")
                }
            }
            None => format!("{:08X}.bin", entry.id),
        };
        let out_path = Path::new(outdir).join(&out_name);
        std::fs::write(&out_path, data)
            .map_err(|e| format!("{}: {e}", out_path.display()))?;
        println!("{} -> {}", out_name, out_path.display());
    }
    Ok(())
}

fn cmd_mix_create(archive_path: &str, files: &[String]) -> Result<(), String> {
    let mut entries = Vec::with_capacity(files.len());
    for file in files {
        let data = read_file(file)?;
        let stem = Path::new(file)
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| format!("{file}: no usable file stem"))?;
        entries.push((stem.to_string(), data));
    }
    mix::create(Path::new(archive_path), &entries)
        .map_err(|e| format!("{archive_path}: {e}"))?;
    println!("{}: {} files written", archive_path, entries.len());
    Ok(())
}

// ---------------------------------------------------------------------------
// shp
// ---------------------------------------------------------------------------

fn cmd_shp(args: &[String]) -> Result<(), String> {
    let sub = args.first().ok_or("shp needs a subcommand (info/render)")?;
    let rest = &args[1..];
    match sub.as_str() {
        "info" => {
            let path = one_arg(rest, "shp info")?;
            let bytes = read_file(&path)?;
            let shape = shp::decode(&bytes).map_err(|e| format!("{path}: {e}"))?;
            println!(
                "{path}: SHP {}x{}, {} frame(s)",
                shape.width,
                shape.height,
                shape.frame_count()
            );
            Ok(())
        }
        "render" => cmd_shp_render(rest),
        other => Err(format!("unknown shp subcommand '{other}'")),
    }
}

fn cmd_shp_render(args: &[String]) -> Result<(), String> {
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
                let v = rest.get(i + 1).filter(|v| !v.starts_with("--"))
                    .ok_or("--frame needs a value")?;
                frame = v.parse()
                    .map_err(|_| format!("bad --frame value '{v}'"))?;
                i += 1;
            }
            other if other.starts_with("--") => return Err(format!("unknown flag '{other}'")),
            other => rest_final.push(other.to_string()),
        }
        i += 1;
    }
    if rest_final.len() != 2 {
        return Err("shp render takes <file> [--frame N|--all] [--palette <pal>] <out.png|outdir>"
            .into());
    }
    let (file, out) = (&rest_final[0], &rest_final[1]);

    let bytes = read_file(file)?;
    let shape = shp::decode(&bytes).map_err(|e| format!("{file}: {e}"))?;
    let palette = match palette_flag {
        Some(p) => load_palette(&p)?,
        None => grayscale_palette(),
    };

    let out_path = Path::new(out);
    let frames: Vec<usize> = if all {
        (0..shape.frame_count()).collect()
    } else {
        if frame >= shape.frame_count() {
            return Err(format!(
                "frame {} out of range ({})",
                frame,
                shape.frame_count()
            ));
        }
        vec![frame]
    };

    // Single frame to a file path, many frames (or --all) into a directory.
    if frames.len() == 1 && out_path.extension().is_some() {
        let img = shape.render(frames[0], &palette);
        img.save(out_path).map_err(|e| format!("{}: {e}", out_path.display()))?;
        println!("frame {} -> {}", frames[0], out_path.display());
    } else {
        std::fs::create_dir_all(out_path).map_err(|e| format!("{out}: {e}"))?;
        for f in frames {
            let img = shape.render(f, &palette);
            let dest = out_path.join(format!("{:04}.png", f));
            img.save(&dest).map_err(|e| format!("{}: {e}", dest.display()))?;
            println!("frame {} -> {}", f, dest.display());
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// aud
// ---------------------------------------------------------------------------

fn cmd_aud(args: &[String]) -> Result<(), String> {
    let sub = args.first().ok_or("aud needs a subcommand (info/decode)")?;
    let rest = &args[1..];
    match sub.as_str() {
        "info" => {
            let path = one_arg(rest, "aud info")?;
            let bytes = read_file(&path)?;
            let audio = cnc_aud::Audio::decode(&bytes).map_err(|e| format!("{path}: {e:?}"))?;
            println!(
                "{path}: AUD {} Hz, {} channel(s), {} samples",
                audio.sample_rate,
                audio.channels,
                audio.samples.len() / audio.channels.max(1) as usize
            );
            Ok(())
        }
        "decode" => {
            reject_unknown_flags(rest, &[])?;
            if rest.len() != 2 {
                return Err("aud decode takes <file> <out.wav>".into());
            }
            let bytes = read_file(&rest[0])?;
            let audio = cnc_aud::Audio::decode(&bytes).map_err(|e| format!("{}: {e:?}", rest[0]))?;
            cnc_aud::write_wav(Path::new(&rest[1]), &audio)
                .map_err(|e| format!("{}: {e}", rest[1]))?;
            println!("{} -> {}", rest[0], rest[1]);
            Ok(())
        }
        other => Err(format!("unknown aud subcommand '{other}'")),
    }
}

// ---------------------------------------------------------------------------
// vqa / wsa
// ---------------------------------------------------------------------------

const VQA_AUDIO_HZ: u32 = 22050;

fn write_raw_audio_wav(path: &Path, samples: &[i16]) -> Result<(), String> {
    let audio = cnc_aud::Audio::new(VQA_AUDIO_HZ, 1, samples.to_vec());
    cnc_aud::write_wav(path, &audio).map_err(|e| format!("{}: {e}", path.display()))
}

fn cmd_vqa(args: &[String]) -> Result<(), String> {
    let sub = args.first().ok_or("vqa needs a subcommand (info/decode)")?;
    let rest = &args[1..];
    match sub.as_str() {
        "info" => {
            let path = one_arg(rest, "vqa info")?;
            let bytes = read_file(&path)?;
            println!("{path}: {}", describe_vqa(&bytes)?);
            Ok(())
        }
        "decode" => {
            let (palette_flag, rest) = take_flag("--palette", rest)?;
            let (audio_flag, rest) = take_flag("--audio", &rest)?;
            reject_unknown_flags(&rest, &[])?;
            if rest.len() != 2 {
                return Err("vqa decode takes <file> <outdir> [--palette <pal>] [--audio <out.wav>]"
                    .into());
            }
            decode_vqa_to_dir(&rest[0], Path::new(&rest[1]), palette_flag.as_deref(), audio_flag.as_deref())
        }
        other => Err(format!("unknown vqa subcommand '{other}'")),
    }
}

fn decode_vqa_to_dir(
    file: &str,
    outdir: &Path,
    palette_flag: Option<&str>,
    audio_flag: Option<&str>,
) -> Result<(), String> {
    let bytes = read_file(file)?;
    let vqa = cnc_vqa::decode_vqa(&bytes).map_err(|e| format!("{file}: {e}"))?;
    let anim = &vqa.animation;

    let palette: [u8; 768] = match (anim.palette, palette_flag) {
        (Some(p), _) => p,
        (None, Some(p)) => load_palette(p)?,
        (None, None) => {
            eprintln!(
                "note: no palette embedded and none given; using grayscale ramp"
            );
            grayscale_palette()
        }
    };

    std::fs::create_dir_all(outdir).map_err(|e| format!("{}: {e}", outdir.display()))?;
    for (i, f) in anim.frames.iter().enumerate() {
        let frame_pal = anim.frame_palette(i, Some(palette)).unwrap_or(palette);
        let img = imaging::Image::from_indices(anim.width, anim.height, f, &frame_pal, None);
        let dest = outdir.join(format!("{:04}.png", i));
        img.save(&dest).map_err(|e| format!("{}: {e}", dest.display()))?;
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
                cnc_aud::write_wav(Path::new(dest), &audio)
                    .map_err(|e| format!("{dest}: {e}"))?;
            }
            None => return Err(format!("{file}: no audio stream")),
        }
        println!("audio -> {dest}");
    }
    Ok(())
}

fn cmd_wsa(args: &[String]) -> Result<(), String> {
    if args.first().map(String::as_str) != Some("decode") {
        return Err("wsa needs a subcommand: decode <file> [--palette <pal>] <outdir>".into());
    }
    let (palette_flag, rest) = take_flag("--palette", &args[1..])?;
    reject_unknown_flags(&rest, &[])?;
    if rest.len() != 2 {
        return Err("wsa decode takes <file> [--palette <pal>] <outdir>".into());
    }
    let bytes = read_file(&rest[0])?;
    let anim = cnc_vqa::decode_wsa(&bytes).map_err(|e| format!("{}: {e}", rest[0]))?;

    let palette = match (anim.palette, palette_flag) {
        (Some(p), _) => p,
        (None, Some(p)) => load_palette(&p)?,
        (None, None) => {
            eprintln!("note: WSA has no embedded palette; using grayscale ramp");
            grayscale_palette()
        }
    };

    let outdir = Path::new(&rest[1]);
    std::fs::create_dir_all(outdir).map_err(|e| format!("{}: {e}", outdir.display()))?;
    for (i, img) in anim.render_rgba(&palette).iter().enumerate() {
        let dest = outdir.join(format!("{:04}.png", i));
        let conv = imaging::Image::from_rgba(img.width, img.height, img.rgba.clone())
            .map_err(|e| format!("{e:?}"))?;
        conv.save(&dest).map_err(|e| format!("{}: {e}", dest.display()))?;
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

fn cmd_img(args: &[String]) -> Result<(), String> {
    let sub = args.first().ok_or("img needs a subcommand (info/convert)")?;
    let rest = &args[1..];
    match sub.as_str() {
        "info" => {
            let path = one_arg(rest, "img info")?;
            let bytes = read_file(&path)?;
            let img =
                imaging::load_image(&bytes, &path).map_err(|e| format!("{path}: {e:?}"))?;
            println!("{path}: {}x{} RGBA", img.width, img.height);
            Ok(())
        }
        "convert" => {
            reject_unknown_flags(rest, &[])?;
            if rest.len() != 2 {
                return Err("img convert takes <in> <out.{png,tga,bmp,ppm}>".into());
            }
            let bytes = read_file(&rest[0])?;
            let img =
                imaging::load_image(&bytes, &rest[0]).map_err(|e| format!("{}: {e:?}", rest[0]))?;
            img.save(Path::new(&rest[1])).map_err(|e| format!("{}: {e}", rest[1]))?;
            println!("{} -> {}", rest[0], rest[1]);
            Ok(())
        }
        other => Err(format!("unknown img subcommand '{other}'")),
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
        ])).unwrap();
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
        let (value, rest) = take_flag("--palette", &args(&["f.shp", "--palette", "p.pal", "o.png"])).unwrap();
        assert_eq!(value.as_deref(), Some("p.pal"));
        assert_eq!(rest, vec!["f.shp", "o.png"]);
    }

    #[test]
    fn strict_parsing_errors_name_flag() {
        let e = run(&args(&["discover", "--bogus"])).unwrap_err();
        assert!(e.contains("--bogus"), "{e}");
        let e = run(&args(&["shp", "render", "f.shp", "o.png", "--palette"])).unwrap_err();
        assert!(e.contains("--palette"), "{e}");
        let e = run(&args(&["discover", "extra"])).unwrap_err();
        assert!(e.contains("positional"), "{e}");
        assert!(run(&args(&["mix", "--help"])).is_ok());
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

        // Classic MIX: count=1, size == file length.
        let mut mixb = vec![0u8; 6 + 12 + 4];
        mixb[0..2].copy_from_slice(&1u16.to_le_bytes());
        let total = mixb.len() as u32;
        mixb[2..6].copy_from_slice(&total.to_le_bytes());
        assert_eq!(sniff(&mixb, "x.mix"), Kind::Mix);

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
        let pal = grayscale_palette();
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
        assert_eq!(opened.find_name("testfile.txt"), Some(mix::crc_name("TESTFILE.TXT")));
        assert_eq!(opened.read_by_name("TESTFILE.TXT"), Some(&b"payload"[..]));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
