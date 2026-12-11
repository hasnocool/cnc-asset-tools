//! `cncconvert` — standalone recursive batch converter.
//!
//! Thin wrapper over the shared `cnc-batch` core (same core as
//! `cncassets batch`): walk the input directory recursively
//! (canonicalized visited set, at most 10000 files), mirror relative
//! paths under the output directory (which must not be inside the input
//! directory), convert AUD to WAV, SHP/VQA/WSA to frame PNGs,
//! PCX/TGA/BMP to PNG, MIX to extracted entries. Per-file ok/fail lines;
//! processing continues after failures.
//! Exit codes: 0 all ok, 1 any failure (or runtime error), 2 usage error.
//! Errors print as cncconvert: {msg} on stderr.
//!
//! --force only affects MIX extraction in batch: existing regular output
//! files and the stem directory may be overwritten. A symlink output is
//! still refused even with --force; force never follows a symlink.
//! Hidden flags: --completions and --man print completions or a man page.
//!
//! Divergence from cncassets batch, preserved via `cnc_batch::Options`:
//! per-file failures print `cncconvert: {rel}: {error}` (cncassets:
//! `cncassets: batch: ...`), top-level errors carry no `batch:` label,
//! and --force is accepted here but not by cncassets batch. Palette
//! fallback matches cncassets: embedded palette wins, else grayscale
//! ramp; no audio extraction, no mux.

use std::path::Path;
use std::process::ExitCode;

fn usage() -> &'static str {
    "usage: cncconvert [--force] <indir> <outdir>\n\
     \n\
     recursively converts every file under <indir> into <outdir>, mirroring\n\
     relative paths: AUD->WAV, SHP/VQA/WSA->frame PNGs in a stem directory,\n\
     PCX/TGA/BMP->PNG, MIX->extracted entries in a stem directory. Other\n\
     kinds fail per file. Output must not be inside input; an output path\n\
     that already exists or is claimed by an earlier file is a collision\n\
     failure for that file. Processing continues after failures; exit 1 if\n\
     any file failed, 0 if all succeeded. At most 10000 files.\n\
     --force only affects MIX extraction: existing regular MIX outputs may\n\
     be overwritten. Symlink outputs are refused even with --force.\n\
     hidden: --completions <bash|zsh|fish> prints a shell completion script; --man prints a man page.\n\
     \n\
     exit codes: 0 success, 1 runtime error / any file failed, 2 usage error.\n\
     errors: `cncconvert: {msg}` on stderr.\n\
     \n\
     example: cncconvert assets out\n"
}

/// Error with exit code: 1 runtime, 2 usage. Empty msg = silent (message
/// already printed, e.g. the per-file failure summary path).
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

type CliResult<T> = Result<T, CliError>;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            if !e.msg.is_empty() {
                eprintln!("cncconvert: {}", e.msg);
            }
            ExitCode::from(e.code)
        }
    }
}

fn run(args: &[String]) -> CliResult<()> {
    // Hidden top-level flags: shell completions and man page.
    if let Some(cmd) = args.first() {
        if cmd == "--completions" {
            let Some(shell) = args.get(1) else {
                return Err(CliError::usage(
                    "--completions needs a shell (bash|zsh|fish)",
                ));
            };
            if args.len() != 2 {
                return Err(CliError::usage(
                    "--completions takes exactly one shell (bash|zsh|fish)",
                ));
            }
            print!("{}", completions(shell)?);
            return Ok(());
        }
        if cmd == "--man" {
            if args.len() != 1 {
                return Err(CliError::usage("--man takes no arguments"));
            }
            print!("{}", man_text());
            return Ok(());
        }
    }
    if args
        .iter()
        .any(|a| a == "--help" || a == "-h" || a == "help")
    {
        print!("{}", usage());
        return Ok(());
    }
    let force = args.iter().any(|a| a == "--force");
    let positional: Vec<&String> = args.iter().filter(|a| *a != "--force").collect();
    for a in &positional {
        if a.starts_with("--") {
            return Err(CliError::usage(format!("unknown flag '{a}'")));
        }
    }
    if positional.len() != 2 {
        return Err(CliError::usage(format!(
            "needs <indir> <outdir>\n\n{}",
            usage()
        )));
    }
    cmd_convert(positional[0], positional[1], force)
}

/// Completion words: batch args plus flags; single source for completions/man drift tests.
const COMMANDS: &[&str] = &[
    "<indir>",
    "<outdir>",
    "--force",
    "--help",
    "--completions",
    "--man",
];

fn completions(shell: &str) -> CliResult<String> {
    let words = COMMANDS.join(" ");
    match shell {
        "bash" => Ok(format!(
            "# bash completion for cncconvert\n_cncconvert() {{\n    local cur\n    cur=\"${{COMP_WORDS[COMP_CWORD]}}\"\n    COMPREPLY=( $(compgen -W \"{words}\" -- \"$cur\") )\n}}\ncomplete -F _cncconvert cncconvert\n"
        )),
        "zsh" => {
            let mut lines = String::new();
            for c in COMMANDS {
                lines.push_str(&format!("        '{c}:{c}'\n"));
            }
            Ok(format!(
                "#compdef cncconvert\n_cncconvert() {{\n    local -a commands\n    commands=(\n{lines}    )\n    _describe 'command' commands\n}}\n_cncconvert \"$@\"\n"
            ))
        }
        "fish" => Ok(format!(
            "complete -c cncconvert -f\ncomplete -c cncconvert -n '__fish_use_subcommand' -a '{words}'\n"
        )),
        other => Err(CliError::usage(format!(
            "unknown shell '{other}' for --completions (expected bash, zsh, or fish)"
        ))),
    }
}

fn man_text() -> String {
    format!(
        ".TH CNCCONVERT 1\n.SH NAME\ncncconvert \\- C&C batch converter\n.SH SYNOPSIS\n.B cncconvert\n.RI [--force]\n.I <indir> <outdir>\n.br\n.B cncconvert --completions\n.I bash|zsh|fish\n.br\n.B cncconvert --man\n.SH COMMANDS\n{}\n.SH EXIT STATUS\n0 success\n.br\n1 runtime error / any file failed\n.br\n2 usage error\n.SH NOTES\nErrors print as `cncconvert: {{msg}}` on stderr. --force only affects MIX extraction and never follows a symlink output.\n",
        COMMANDS.join(", ")
    )
}

/// Thin wrapper over `cnc_batch::run_batch` with cncconvert defaults:
/// grayscale palette fallback, no audio extraction, no mux; `--force`
/// (MIX extraction only) is the only option this binary sets.
fn cmd_convert(indir_arg: &str, outdir_arg: &str, force: bool) -> CliResult<()> {
    let opts = cnc_batch::Options {
        force,
        ..Default::default()
    };
    let summary = cnc_batch::run_batch(Path::new(indir_arg), Path::new(outdir_arg), &opts)?;
    if summary.failed > 0 {
        Err(CliError::silent_runtime())
    } else {
        Ok(())
    }
}
