//! cncdeps — scan C&C asset dependencies, export trees/DOT/Mermaid/JSON,
//! query the graph.
//!
//! Usage:
//! ```text
//! cncdeps diff [--json] <a.json> <b.json>
//! cncdeps stats [--json] <graph.json>
//! cncdeps query [--json] <graph.json> <node-label-or-id> [--refs] [--deps] [--path <target>]
//! cncdeps tree <graph.json> <root> [--depth N=5]
//! cncdeps dot <graph.json> [--edge contains|references|palette|audio|video|remap] [--out file]
//! cncdeps mermaid <graph.json> [--edge K] [--out file]
//! ```
//! Exit 0 success, 1 runtime error, 2 usage error (usage errors on stderr).
//! `diff` exits 1 when differences are found (report on stdout); load
//! errors also exit 1 but print `error: ...` on stderr. 0 = identical.
//! Error prefix: `error: {msg}` on stderr (one prefix for this binary).

use std::collections::{HashSet, VecDeque};
use std::process::ExitCode;

use cnc_deps::{EdgeKind, Graph, NodeId, ScanOptions};

/// Error with exit code: 1 runtime, 2 usage. Empty msg = silent.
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
        Ok(code) => code,
        Err(e) => {
            if !e.msg.is_empty() {
                eprintln!("error: {}", e.msg);
            }
            ExitCode::from(e.code)
        }
    }
}

fn run(args: &[String]) -> CliResult<ExitCode> {
    let Some(cmd) = args.first() else {
        return Err(CliError::usage(usage_text()));
    };
    // Hidden top-level flags: shell completions and man page.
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
        return Ok(ExitCode::SUCCESS);
    }
    if cmd == "--man" {
        if args.len() != 1 {
            return Err(CliError::usage("--man takes no arguments"));
        }
        print!("{}", man_text());
        return Ok(ExitCode::SUCCESS);
    }
    // `<cmd> --help` prints that subcommand's usage to stdout, exit 0.
    if args[1..].iter().any(|a| a == "--help" || a == "-h") {
        print!("{}", help_for(cmd));
        return Ok(ExitCode::SUCCESS);
    }
    match cmd.as_str() {
        "scan" => cmd_scan(&args[1..]),
        "stats" => cmd_stats(&args[1..]),
        "query" => cmd_query(&args[1..]),
        "tree" => cmd_tree(&args[1..]),
        "dot" => cmd_dot(&args[1..]),
        "mermaid" => cmd_mermaid(&args[1..]),
        "diff" => cmd_diff(&args[1..]),
        "-h" | "--help" | "help" => {
            print_usage();
            Ok(ExitCode::SUCCESS)
        }
        other => Err(CliError::usage(format!(
            "unknown command '{other}' (try --help)"
        ))),
    }
}

fn help_for(cmd: &str) -> String {
    let text = match cmd {
        "scan" => "usage: cncdeps scan <root> [--loose] [--no-ini] [--max-entries N=100000] [--out graph.json]\n  example: cncdeps scan /path/to/install --out graph.json\n",
        "stats" => "usage: cncdeps stats [--json] <graph.json>\n  example: cncdeps stats graph.json\n",
        "query" => "usage: cncdeps query [--json] <graph.json> <node-label-or-id> [--refs] [--deps] [--path <target>]\n  example: cncdeps query graph.json conquer.mix --deps\n",
        "tree" => "usage: cncdeps tree <graph.json> <root> [--depth N=5]\n  example: cncdeps tree graph.json conquer.mix --depth 5\n",
        "dot" => "usage: cncdeps dot <graph.json> [--edge contains|references|palette|audio|video|remap] [--out file]\n  example: cncdeps dot graph.json --out graph.dot\n",
        "mermaid" => "usage: cncdeps mermaid <graph.json> [--edge KIND] [--out file]\n  example: cncdeps mermaid graph.json --out graph.mmd\n",
        "diff" => "usage: cncdeps diff [--json] <a.json> <b.json>\n  example: cncdeps diff before.json after.json\n",
        _ => return usage_text().to_string(),
    };
    if cmd == "diff" {
        return format!("{text}exit codes: 0 identical, 1 differences found or load/runtime error (load errors print `error: ...` on stderr), 2 usage error.\n");
    }
    format!("{text}exit codes: 0 success, 1 runtime error, 2 usage error.\n")
}

fn usage_text() -> &'static str {
    "usage:\n  cncdeps scan <root> [--loose] [--no-ini] [--max-entries N=100000] [--out graph.json]\n  cncdeps stats [--json] <graph.json>\n  cncdeps query [--json] <graph.json> <node-label-or-id> [--refs] [--deps] [--path <target>]\n  cncdeps tree <graph.json> <root> [--depth N=5]\n  cncdeps dot <graph.json> [--edge contains|references|palette|audio|video|remap] [--out file]\n  cncdeps mermaid <graph.json> [--edge KIND] [--out file]\n  cncdeps diff [--json] <a.json> <b.json>\n\nnotes:\n  errors: `error: {msg}` on stderr.\n  exit codes: 0 success, 1 runtime error, 2 usage error.\n  diff: 0 identical, 1 differences found (report on stdout) or load/runtime error (`error: ...` on stderr), 2 usage error.\n  hidden: --completions <bash|zsh|fish> prints a shell completion script; --man prints a man page.\n\nexamples:\n  cncdeps scan /path/to/install --out graph.json\n  cncdeps stats graph.json\n  cncdeps query graph.json conquer.mix --deps\n  cncdeps tree graph.json conquer.mix --depth 5\n  cncdeps dot graph.json --out graph.dot\n  cncdeps mermaid graph.json --out graph.mmd\n  cncdeps diff before.json after.json\n"
}

fn print_usage() {
    print!("{}", usage_text());
}

/// Top-level command names: single source for completions/man drift tests.
const COMMANDS: &[&str] = &[
    "scan", "stats", "query", "tree", "dot", "mermaid", "diff", "help",
];

fn completions(shell: &str) -> CliResult<String> {
    let words = COMMANDS.join(" ");
    match shell {
        "bash" => Ok(format!(
            "# bash completion for cncdeps\n_cncdeps() {{\n    local cur\n    cur=\"${{COMP_WORDS[COMP_CWORD]}}\"\n    COMPREPLY=( $(compgen -W \"{words} --help --completions --man\" -- \"$cur\") )\n}}\ncomplete -F _cncdeps cncdeps\n"
        )),
        "zsh" => {
            let mut lines = String::new();
            for c in COMMANDS {
                lines.push_str(&format!("        '{c}:{c}'\n"));
            }
            Ok(format!(
                "#compdef cncdeps\n_cncdeps() {{\n    local -a commands\n    commands=(\n{lines}    )\n    _describe 'command' commands\n}}\n_cncdeps \"$@\"\n"
            ))
        }
        "fish" => Ok(format!(
            "complete -c cncdeps -f\ncomplete -c cncdeps -n '__fish_use_subcommand' -a '{words} --help --completions --man'\n"
        )),
        other => Err(CliError::usage(format!(
            "unknown shell '{other}' for --completions (expected bash, zsh, or fish)"
        ))),
    }
}

fn man_text() -> String {
    format!(
        ".TH CNCDEPS 1\n.SH NAME\ncncdeps \\- C&C asset dependency scanner and query CLI\n.SH SYNOPSIS\n.B cncdeps\n.I command\n.RI [ options ]\n.br\n.B cncdeps --completions\n.I bash|zsh|fish\n.br\n.B cncdeps --man\n.SH COMMANDS\n{}\n.SH EXIT STATUS\n0 success (diff: identical)\n.br\n1 runtime error (diff: differences found)\n.br\n2 usage error\n.SH NOTES\nErrors print as `error: {{msg}}` on stderr.\n",
        COMMANDS.join(", ")
    )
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

/// Strip `--json` flags; returns (json, remaining args).
fn take_json_flag(args: &[String]) -> (bool, Vec<String>) {
    let json = args.iter().any(|a| a == "--json");
    let rest = args.iter().filter(|a| *a != "--json").cloned().collect();
    (json, rest)
}

// ---------------------------------------------------------------------------
// helpers
// ---------------------------------------------------------------------------

fn parse_edge_kind(s: &str) -> CliResult<EdgeKind> {
    match s {
        "contains" => Ok(EdgeKind::Contains),
        "references" => Ok(EdgeKind::References),
        "palette" => Ok(EdgeKind::Palette),
        "audio" => Ok(EdgeKind::Audio),
        "video" => Ok(EdgeKind::Video),
        "remap" => Ok(EdgeKind::Remap),
        other => Err(CliError::usage(format!(
            "unknown edge kind '{other}' (contains|references|palette|audio|video|remap)"
        ))),
    }
}

fn load_graph(path: &str) -> Result<Graph, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path))?;
    cnc_deps::from_json(&text).map_err(|e| e.to_string())
}

fn write_out(path: Option<&String>, content: &str) -> Result<(), String> {
    match path {
        Some(p) => std::fs::write(p, content).map_err(|e| format!("{p}: {e}")),
        None => {
            print!("{content}");
            Ok(())
        }
    }
}

fn find_node<'g>(g: &'g Graph, spec: &str) -> Option<&'g cnc_deps::Node> {
    if let Ok(id) = spec.parse::<u32>() {
        if let Some(n) = g.node(NodeId(id)) {
            return Some(n);
        }
    }
    g.nodes.iter().find(|n| n.label.eq_ignore_ascii_case(spec))
}

fn node_id(g: &Graph, spec: &str) -> Option<NodeId> {
    if let Ok(id) = spec.parse::<u32>() {
        if g.node(NodeId(id)).is_some() {
            return Some(NodeId(id));
        }
    }
    g.nodes
        .iter()
        .find(|n| n.label.eq_ignore_ascii_case(spec))
        .map(|n| n.id)
}

fn print_node(n: &cnc_deps::Node) {
    println!("node {}: {} [kind: {:?}]", n.id.0, n.label, n.kind);
    println!("  detail: {}", n.detail);
}

/// Value after flag at `*i`; advances `*i`. Errors naming flag if missing or another flag.
fn flag_value(args: &[String], i: &mut usize, flag: &str) -> CliResult<String> {
    *i += 1;
    args.get(*i)
        .filter(|v| !v.starts_with("--"))
        .ok_or_else(|| CliError::usage(format!("{flag} needs a value")))
        .cloned()
}

fn unknown_flag(a: &str) -> CliError {
    CliError::usage(format!("unknown flag '{a}'"))
}

fn unexpected_arg(a: &str) -> CliError {
    CliError::usage(format!("unexpected argument '{a}'"))
}

fn node_json(n: &cnc_deps::Node) -> String {
    format!(
        "{{\"id\": {}, \"label\": \"{}\", \"kind\": \"{:?}\", \"detail\": \"{}\"}}",
        n.id.0,
        json_escape(&n.label),
        n.kind,
        json_escape(&n.detail)
    )
}

fn neighbor_json(a: &cnc_deps::Adjacent, n: &cnc_deps::Node) -> String {
    format!("{{\"id\": {}, \"label\": \"{}\", \"kind\": \"{:?}\", \"edge\": \"{}\", \"edge_label\": \"{}\"}}", n.id.0, json_escape(&n.label), n.kind, edge_name(a.kind), json_escape(&a.label))
}

/// One JSON object for `stats --json`; keys mirror the text fields.
fn stats_json(s: &cnc_deps::GraphStats) -> String {
    let by_kind: Vec<String> = s
        .by_kind
        .iter()
        .map(|(k, n)| format!("\"{:?}\": {n}", k))
        .collect();
    let edges_by_kind: Vec<String> = s
        .edges_by_kind
        .iter()
        .map(|(k, n)| format!("\"{:?}\": {n}", k))
        .collect();
    format!(
        "{{\"nodes\": {}, \"edges\": {}, \"by_kind\": {{{}}}, \"edges_by_kind\": {{{}}}}}",
        s.nodes,
        s.edges,
        by_kind.join(", "),
        edges_by_kind.join(", ")
    )
}

/// One JSON object for `query --json`. `path` is Some only when --path given
/// (None inner = no path found, emitted as null).
fn query_json(
    g: &Graph,
    node: &cnc_deps::Node,
    refs: bool,
    deps: bool,
    path: Option<Option<Vec<NodeId>>>,
) -> String {
    let id = node.id;
    let adj = if refs || deps {
        Some(g.adjacency())
    } else {
        None
    };
    let incident = adj.as_ref().and_then(|a| a.get(&id));
    let refs_json: Vec<String> = match incident {
        Some(list) if refs => list
            .iter()
            .filter(|a| !a.outgoing)
            .filter_map(|a| g.node(a.far).map(|n| neighbor_json(a, n)))
            .collect(),
        _ => Vec::new(),
    };
    let deps_json: Vec<String> = match incident {
        Some(list) if deps => list
            .iter()
            .filter(|a| a.outgoing)
            .filter_map(|a| g.node(a.far).map(|n| neighbor_json(a, n)))
            .collect(),
        _ => Vec::new(),
    };
    let path_json = match &path {
        None => ", \"path\": null".to_string(),
        Some(None) => ", \"path\": null".to_string(),
        Some(Some(p)) => {
            let items: Vec<String> = p
                .iter()
                .filter_map(|nid| g.node(*nid))
                .map(|n| {
                    format!(
                        "{{\"id\": {}, \"label\": \"{}\"}}",
                        n.id.0,
                        json_escape(&n.label)
                    )
                })
                .collect();
            format!(", \"path\": [{}]", items.join(", "))
        }
    };
    format!(
        "{{\"node\": {}, \"refs\": [{}], \"deps\": [{}]{}}}",
        node_json(node),
        refs_json.join(", "),
        deps_json.join(", "),
        path_json
    )
}

// ---------------------------------------------------------------------------
// scan
// ---------------------------------------------------------------------------

/// Count `*.MIX` files under `dir`, printing `scanning... {n} archives`
/// to stderr every 100 archives. Mirrors `cnc_deps::scan_root` collection
/// (recursive, symlink-cycle guarded, case-insensitive extension) and runs
/// while `scan_root` runs on a worker thread, since `scan_root` exposes no
/// progress callback. Stderr only; stdout/JSON unchanged.
fn report_scan_progress(
    dir: &std::path::Path,
    visited: &mut HashSet<std::path::PathBuf>,
    n: &mut usize,
) {
    let key = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    if !visited.insert(key) {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut dirs = Vec::new();
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            dirs.push(p);
        } else if p
            .extension()
            .and_then(|x| x.to_str())
            .is_some_and(|x| x.eq_ignore_ascii_case("MIX"))
        {
            *n += 1;
            if *n % 100 == 0 {
                eprintln!("scanning... {n} archives");
            }
        }
    }
    dirs.sort();
    for d in dirs {
        report_scan_progress(&d, visited, n);
    }
}

fn cmd_scan(args: &[String]) -> CliResult<ExitCode> {
    let mut root: Option<String> = None;
    let mut opts = ScanOptions::default();
    let mut out: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--loose" => opts.loose = true,
            "--no-ini" => opts.parse_ini = false,
            "--max-entries" => {
                let v = flag_value(args, &mut i, "--max-entries")?;
                opts.max_entries = v
                    .parse()
                    .map_err(|_| CliError::usage("--max-entries needs a number"))?;
            }
            "--out" => {
                out = Some(flag_value(args, &mut i, "--out")?);
            }
            other if other.starts_with("--") => return Err(unknown_flag(other)),
            other if root.is_none() => root = Some(other.to_string()),
            other => return Err(unexpected_arg(other)),
        }
        i += 1;
    }
    let root = root.ok_or_else(|| CliError::usage("scan needs <root>"))?;
    let start = std::time::Instant::now();
    let root_path = std::path::PathBuf::from(&root);
    let worker_root = root_path.clone();
    let worker_opts = opts.clone();
    let worker = std::thread::spawn(move || cnc_deps::scan_root(&worker_root, &worker_opts));
    let mut visited = HashSet::new();
    let mut seen_archives = 0usize;
    report_scan_progress(&root_path, &mut visited, &mut seen_archives);
    let graph = worker
        .join()
        .map_err(|_| "scan thread panicked".to_string())?
        .map_err(|e| e.to_string())?;
    let stats = graph.stats();
    let elapsed = start.elapsed();
    println!("scanned {} in {:.2?}", root, elapsed);
    println!("nodes: {} ({} kinds)", stats.nodes, stats.by_kind.len());
    for (k, n) in &stats.by_kind {
        println!("  {:?}: {n}", k);
    }
    println!("edges: {}", stats.edges);
    for (k, n) in &stats.edges_by_kind {
        println!("  {:?}: {n}", k);
    }
    if let Some(p) = out {
        std::fs::write(&p, cnc_deps::to_json(&graph)).map_err(|e| format!("{p}: {e}"))?;
        println!("wrote {p}");
    }
    Ok(ExitCode::SUCCESS)
}

// ---------------------------------------------------------------------------
// stats
// ---------------------------------------------------------------------------

fn cmd_stats(args: &[String]) -> CliResult<ExitCode> {
    let (json, args) = take_json_flag(args);
    if let Some(f) = args.iter().find(|a| a.starts_with("--")) {
        return Err(unknown_flag(f));
    }
    if args.len() > 1 {
        return Err(unexpected_arg(&args[1]));
    }
    let path = args
        .first()
        .ok_or_else(|| CliError::usage("stats needs <graph.json>"))?;
    let g = load_graph(path)?;
    let s = g.stats();
    if json {
        println!("{}", stats_json(&s));
        return Ok(ExitCode::SUCCESS);
    }
    println!("nodes: {}", s.nodes);
    for (k, n) in &s.by_kind {
        println!("  {:?}: {n}", k);
    }
    println!("edges: {}", s.edges);
    for (k, n) in &s.edges_by_kind {
        println!("  {:?}: {n}", k);
    }
    Ok(ExitCode::SUCCESS)
}

// ---------------------------------------------------------------------------
// diff
// ---------------------------------------------------------------------------

fn diff_node_json(n: &cnc_deps::DiffNode) -> String {
    format!(
        "{{\"label\": \"{}\", \"kind\": \"{:?}\", \"detail\": \"{}\"}}",
        json_escape(&n.label),
        n.kind,
        json_escape(&n.detail)
    )
}

fn diff_edge_json(e: &cnc_deps::DiffEdge) -> String {
    format!(
        "{{\"from\": \"{}\", \"to\": \"{}\", \"kind\": \"{}\", \"label\": \"{}\"}}",
        json_escape(&e.from),
        json_escape(&e.to),
        edge_name(e.kind),
        json_escape(&e.label)
    )
}

/// One JSON object for `diff --json`; keys mirror the text report fields.
fn diff_json(d: &cnc_deps::GraphDiff) -> String {
    let added_nodes: Vec<String> = d.added_nodes.iter().map(diff_node_json).collect();
    let removed_nodes: Vec<String> = d.removed_nodes.iter().map(diff_node_json).collect();
    let changed_nodes: Vec<String> = d
        .changed_nodes
        .iter()
        .map(|c| {
            format!(
                "{{\"label\": \"{}\", \"kind\": \"{:?}\", \"before_detail\": \"{}\", \"after_detail\": \"{}\"}}",
                json_escape(&c.label),
                c.kind,
                json_escape(&c.before_detail),
                json_escape(&c.after_detail)
            )
        })
        .collect();
    let added_edges: Vec<String> = d.added_edges.iter().map(diff_edge_json).collect();
    let removed_edges: Vec<String> = d.removed_edges.iter().map(diff_edge_json).collect();
    let edge_deltas: Vec<String> = d
        .edge_deltas
        .iter()
        .map(|x| {
            format!(
                "{{\"kind\": \"{}\", \"before\": {}, \"after\": {}, \"delta\": {}}}",
                edge_name(x.kind),
                x.before,
                x.after,
                x.delta
            )
        })
        .collect();
    format!(
        "{{\"identical\": {}, \"added_nodes\": [{}], \"removed_nodes\": [{}], \"changed_nodes\": [{}], \"added_edges\": [{}], \"removed_edges\": [{}], \"edge_deltas\": [{}], \"unresolved_before\": {}, \"unresolved_after\": {}}}",
        d.is_identical(),
        added_nodes.join(", "),
        removed_nodes.join(", "),
        changed_nodes.join(", "),
        added_edges.join(", "),
        removed_edges.join(", "),
        edge_deltas.join(", "),
        d.unresolved_before,
        d.unresolved_after
    )
}

fn print_diff_text(d: &cnc_deps::GraphDiff) {
    println!("added nodes: {}", d.added_nodes.len());
    for n in &d.added_nodes {
        println!("  + {} [{:?}] {}", n.label, n.kind, n.detail);
    }
    println!("removed nodes: {}", d.removed_nodes.len());
    for n in &d.removed_nodes {
        println!("  - {} [{:?}] {}", n.label, n.kind, n.detail);
    }
    println!("changed nodes: {}", d.changed_nodes.len());
    for c in &d.changed_nodes {
        println!("  ~ {} [{:?}]", c.label, c.kind);
        println!("    before: {}", c.before_detail);
        println!("    after: {}", c.after_detail);
    }
    println!("added edges: {}", d.added_edges.len());
    for e in &d.added_edges {
        println!(
            "  + {} -> {} [{}] {}",
            e.from,
            e.to,
            edge_name(e.kind),
            e.label
        );
    }
    println!("removed edges: {}", d.removed_edges.len());
    for e in &d.removed_edges {
        println!(
            "  - {} -> {} [{}] {}",
            e.from,
            e.to,
            edge_name(e.kind),
            e.label
        );
    }
    println!("edge counts:");
    let mut any_delta = false;
    for x in &d.edge_deltas {
        if x.delta != 0 {
            any_delta = true;
            println!(
                "  {}: {} -> {} ({:+})",
                edge_name(x.kind),
                x.before,
                x.after,
                x.delta
            );
        }
    }
    if !any_delta {
        println!("  (no edge count changes)");
    }
    if d.unresolved_before > 0 || d.unresolved_after > 0 {
        println!(
            "unresolved edges: {} -> {} ({:+})",
            d.unresolved_before,
            d.unresolved_after,
            d.unresolved_after as i64 - d.unresolved_before as i64
        );
    }
    if d.is_identical() {
        println!("no differences");
    } else {
        println!("differences found");
    }
}

/// Exit 0 when identical, 1 when differences found (report on stdout);
/// load errors also exit 1 via `error: ...` on stderr. Usage errors: 2.
fn cmd_diff(args: &[String]) -> CliResult<ExitCode> {
    let (json, args) = take_json_flag(args);
    if let Some(f) = args.iter().find(|a| a.starts_with("--")) {
        return Err(unknown_flag(f));
    }
    if args.len() < 2 {
        return Err(CliError::usage("diff needs <a.json> <b.json>"));
    }
    if args.len() > 2 {
        return Err(unexpected_arg(&args[2]));
    }
    let a = load_graph(&args[0])?;
    let b = load_graph(&args[1])?;
    let d = cnc_deps::diff_graphs(&a, &b);
    if json {
        println!("{}", diff_json(&d));
    } else {
        print_diff_text(&d);
    }
    Ok(if d.is_identical() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}

// ---------------------------------------------------------------------------
// query
// ---------------------------------------------------------------------------

fn cmd_query(args: &[String]) -> CliResult<ExitCode> {
    let mut pos: Vec<String> = Vec::new();
    let mut refs = false;
    let mut json = false;
    let mut path_target: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--refs" => refs = true,
            "--deps" => {}
            "--json" => json = true,
            "--path" => {
                path_target = Some(flag_value(args, &mut i, "--path")?);
            }
            other if other.starts_with("--") => return Err(unknown_flag(other)),
            other => pos.push(other.to_string()),
        }
        i += 1;
    }
    let deps = args.iter().any(|a| a == "--deps");
    if pos.len() > 2 {
        return Err(unexpected_arg(&pos[2]));
    }
    if pos.len() < 2 {
        return Err(CliError::usage(
            "query needs <graph.json> <node-label-or-id>",
        ));
    }
    let g = load_graph(&pos[0])?;
    let node = find_node(&g, &pos[1])
        .ok_or_else(|| CliError::runtime(format!("no node matching '{}'", pos[1])))?;
    let id = node.id;

    // Resolve path up front so --json and text share the same errors.
    let path_result: Option<Option<Vec<NodeId>>> = match &path_target {
        None => None,
        Some(target) => {
            let Some(target_id) = node_id(&g, target) else {
                return Err(CliError::runtime(format!("no node matching '{target}'")));
            };
            Some(shortest_path(&g, id, target_id))
        }
    };

    if json {
        println!("{}", query_json(&g, node, refs, deps, path_result));
        return Ok(ExitCode::SUCCESS);
    }
    print_node(node);

    let adj = if refs || deps {
        Some(g.adjacency())
    } else {
        None
    };
    if let Some(list) = adj.as_ref().and_then(|a| a.get(&id)) {
        if refs {
            for a in list.iter().filter(|a| !a.outgoing) {
                if let Some(n) = g.node(a.far) {
                    println!("  <- [refs] {} ({})", n.label, a.label);
                }
            }
        }
        if deps {
            for a in list.iter().filter(|a| a.outgoing) {
                if let Some(n) = g.node(a.far) {
                    println!("  -> [{}] {} ({})", edge_name(a.kind), n.label, a.label);
                }
            }
        }
    }
    if let Some(p) = &path_result {
        match p {
            Some(p) => {
                println!("path ({} hops):", p.len() - 1);
                for nid in p {
                    if let Some(n) = g.node(*nid) {
                        println!("  {}: {}", n.id.0, n.label);
                    }
                }
            }
            None => println!("no path found"),
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn edge_name(k: EdgeKind) -> &'static str {
    match k {
        EdgeKind::Contains => "contains",
        EdgeKind::References => "refs",
        EdgeKind::Palette => "palette",
        EdgeKind::Audio => "audio",
        EdgeKind::Video => "video",
        EdgeKind::Remap => "remap",
    }
}

fn shortest_path(g: &Graph, from: NodeId, to: NodeId) -> Option<Vec<NodeId>> {
    let adj = g.adjacency();
    let mut prev: std::collections::HashMap<NodeId, NodeId> = std::collections::HashMap::new();
    let mut q = VecDeque::new();
    q.push_back(from);
    let mut seen = std::collections::HashSet::new();
    seen.insert(from);
    while let Some(id) = q.pop_front() {
        if id == to {
            let mut p = vec![to];
            let mut cur = to;
            while let Some(&p2) = prev.get(&cur) {
                p.push(p2);
                cur = p2;
            }
            p.reverse();
            return Some(p);
        }
        if let Some(list) = adj.get(&id) {
            for a in list {
                if seen.insert(a.far) {
                    prev.insert(a.far, id);
                    q.push_back(a.far);
                }
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// tree
// ---------------------------------------------------------------------------

fn cmd_tree(args: &[String]) -> CliResult<ExitCode> {
    let mut pos = Vec::new();
    let mut depth = 5usize;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--depth" => {
                let v = flag_value(args, &mut i, "--depth")?;
                depth = v
                    .parse()
                    .map_err(|_| CliError::usage("--depth needs a number"))?;
            }
            other if other.starts_with("--") => return Err(unknown_flag(other)),
            other => pos.push(other.to_string()),
        }
        i += 1;
    }
    if pos.len() > 2 {
        return Err(unexpected_arg(&pos[2]));
    }
    if pos.len() < 2 {
        return Err(CliError::usage("tree needs <graph.json> <root>"));
    }
    let g = load_graph(&pos[0])?;
    let root = node_id(&g, &pos[1])
        .ok_or_else(|| CliError::runtime(format!("no node matching '{}'", pos[1])))?;
    print!("{}", cnc_deps::to_tree(&g, root, depth));
    Ok(ExitCode::SUCCESS)
}

// ---------------------------------------------------------------------------
// dot / mermaid
// ---------------------------------------------------------------------------

fn cmd_dot(args: &[String]) -> CliResult<ExitCode> {
    export_cmd(args, false)
}

fn cmd_mermaid(args: &[String]) -> CliResult<ExitCode> {
    export_cmd(args, true)
}

fn export_cmd(args: &[String], mermaid: bool) -> CliResult<ExitCode> {
    let mut pos = Vec::new();
    let mut kind: Option<EdgeKind> = None;
    let mut out: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--edge" => {
                let v = flag_value(args, &mut i, "--edge")?;
                kind = Some(parse_edge_kind(&v)?);
            }
            "--out" => {
                out = Some(flag_value(args, &mut i, "--out")?);
            }
            other if other.starts_with("--") => return Err(unknown_flag(other)),
            other => pos.push(other.to_string()),
        }
        i += 1;
    }
    if pos.len() > 1 {
        return Err(unexpected_arg(&pos[1]));
    }
    let Some(path) = pos.first() else {
        return Err(CliError::usage(format!(
            "{} needs <graph.json>",
            if mermaid { "mermaid" } else { "dot" }
        )));
    };
    let g = load_graph(path)?;
    let text = if mermaid {
        cnc_deps::to_mermaid(&g, kind)
    } else {
        cnc_deps::to_dot(&g, kind)
    };
    write_out(out.as_ref(), &text)?;
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn strict_parsing_errors_name_flag() {
        let e = cmd_scan(&args(&["--bogus"])).unwrap_err();
        assert_eq!(e.code, 2);
        assert!(e.msg.contains("--bogus"), "{}", e.msg);
        let e = cmd_scan(&args(&[".", "--out"])).unwrap_err();
        assert_eq!(e.code, 2);
        assert!(e.msg.contains("--out"), "{}", e.msg);
        let e = cmd_stats(&args(&["g.json", "extra"])).unwrap_err();
        assert_eq!(e.code, 2);
        assert!(e.msg.contains("extra"), "{}", e.msg);
        let e = cmd_stats(&args(&["--bogus"])).unwrap_err();
        assert!(e.msg.contains("--bogus"), "{}", e.msg);
        let e = cmd_query(&args(&["g.json", "n", "extra"])).unwrap_err();
        assert!(e.msg.contains("extra"), "{}", e.msg);
        let e = cmd_query(&args(&["g.json", "n", "--path"])).unwrap_err();
        assert!(e.msg.contains("--path"), "{}", e.msg);
        let e = cmd_dot(&args(&["g.json", "--bogus"])).unwrap_err();
        assert!(e.msg.contains("--bogus"), "{}", e.msg);
        let e = cmd_dot(&args(&["g.json", "extra"])).unwrap_err();
        assert!(e.msg.contains("extra"), "{}", e.msg);
        let e = cmd_mermaid(&args(&["g.json", "--edge"])).unwrap_err();
        assert!(e.msg.contains("--edge"), "{}", e.msg);
        assert_eq!(run(&args(&["stats", "--help"])).unwrap(), ExitCode::SUCCESS);
        let e = run(&args(&[])).unwrap_err();
        assert_eq!(e.code, 2);
        let e = run(&args(&["boguscmd"])).unwrap_err();
        assert_eq!(e.code, 2);
        assert!(e.msg.contains("unknown command 'boguscmd'"), "{}", e.msg);
    }

    #[test]
    fn json_builders_have_expected_keys() {
        let mut g = Graph::default();
        let a = g.add_node("a.mix", cnc_deps::NodeKind::Archive, "d");
        let b = g.add_node("b.txt", cnc_deps::NodeKind::Other, "d2");
        g.add_edge(a, b, EdgeKind::Contains, "contains");
        let s = g.stats();
        let j = stats_json(&s);
        assert!(j.contains("\"nodes\": 2"), "{j}");
        assert!(j.contains("\"edges\": 1"), "{j}");
        assert!(j.contains("\"Archive\": 1"), "{j}");
        assert!(j.contains("\"Contains\": 1"), "{j}");
        let node = g.node(a).unwrap();
        let q = query_json(&g, node, false, true, Some(Some(vec![a, b])));
        assert!(q.contains("\"label\": \"a.mix\""), "{q}");
        assert!(q.contains("\"deps\": ["), "{q}");
        assert!(q.contains("\"edge\": \"contains\""), "{q}");
        assert!(q.contains("\"path\": ["), "{q}");
    }

    struct TempFile(std::path::PathBuf);

    impl TempFile {
        fn new(tag: &str, content: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("cncdeps-test-{}-{tag}", std::process::id()));
            std::fs::write(&path, content).expect("write temp fixture");
            Self(path)
        }
        fn as_str(&self) -> &str {
            self.0.to_str().expect("temp path is utf8")
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    fn synthetic_graph_json() -> String {
        let mut g = Graph::default();
        let a = g.add_node("a.mix", cnc_deps::NodeKind::Archive, "d");
        let b = g.add_node("b.txt", cnc_deps::NodeKind::Other, "d2");
        g.add_edge(a, b, EdgeKind::Contains, "contains");
        cnc_deps::to_json(&g)
    }

    #[test]
    fn smoke_stats_query_tree_dot_over_synthetic_graph_json() {
        let graph = TempFile::new("smoke-graph.json", &synthetic_graph_json());
        let p = graph.as_str();

        assert_eq!(cmd_stats(&args(&["--json", p])).unwrap(), ExitCode::SUCCESS);
        assert_eq!(cmd_stats(&args(&[p])).unwrap(), ExitCode::SUCCESS);
        assert_eq!(
            cmd_query(&args(&[p, "a.mix", "--deps"])).unwrap(),
            ExitCode::SUCCESS
        );
        assert_eq!(
            cmd_query(&args(&["--json", p, "a.mix", "--path", "b.txt"])).unwrap(),
            ExitCode::SUCCESS
        );
        assert_eq!(
            cmd_tree(&args(&[p, "a.mix", "--depth", "2"])).unwrap(),
            ExitCode::SUCCESS
        );

        let dot_out = TempFile::new("smoke-out.dot", "");
        assert_eq!(
            cmd_dot(&args(&[p, "--out", dot_out.as_str()])).unwrap(),
            ExitCode::SUCCESS
        );
        let dot = std::fs::read_to_string(&dot_out.0).expect("read dot output");
        assert!(dot.contains("a.mix"), "{dot}");
        assert!(dot.contains("b.txt"), "{dot}");

        let mmd_out = TempFile::new("smoke-out.mmd", "");
        assert_eq!(
            cmd_mermaid(&args(&[p, "--out", mmd_out.as_str()])).unwrap(),
            ExitCode::SUCCESS
        );
        let mmd = std::fs::read_to_string(&mmd_out.0).expect("read mermaid output");
        assert!(mmd.contains("a.mix"), "{mmd}");
    }

    #[test]
    fn smoke_missing_node_and_bad_json_are_errors() {
        let graph = TempFile::new("smoke-missing.json", &synthetic_graph_json());
        let e = cmd_query(&args(&[graph.as_str(), "nope.txt"])).unwrap_err();
        assert_eq!(e.code, 1);
        assert!(e.msg.contains("nope.txt"), "{}", e.msg);
        let e = cmd_tree(&args(&[graph.as_str(), "nope.txt"])).unwrap_err();
        assert_eq!(e.code, 1);

        let bad = TempFile::new("smoke-bad.json", "not json");
        let e = cmd_stats(&args(&[bad.as_str()])).unwrap_err();
        assert_eq!(e.code, 1);
    }
    fn synthetic_graph_json_b() -> String {
        let mut g = Graph::default();
        let a = g.add_node("a.mix", cnc_deps::NodeKind::Archive, "d");
        let b = g.add_node("b.txt", cnc_deps::NodeKind::Other, "d-changed");
        let c = g.add_node("c.txt", cnc_deps::NodeKind::Other, "d3");
        g.add_edge(a, b, EdgeKind::Contains, "contains");
        g.add_edge(a, c, EdgeKind::Contains, "contains");
        cnc_deps::to_json(&g)
    }

    #[test]
    fn diff_identical_exit0_and_different_exit1() {
        let ga = TempFile::new("diff-a.json", &synthetic_graph_json());
        let gb = TempFile::new("diff-b.json", &synthetic_graph_json_b());
        assert_eq!(
            cmd_diff(&args(&[ga.as_str(), ga.as_str()])).unwrap(),
            ExitCode::SUCCESS
        );
        assert_eq!(
            cmd_diff(&args(&["--json", ga.as_str(), ga.as_str()])).unwrap(),
            ExitCode::SUCCESS
        );
        assert_eq!(
            cmd_diff(&args(&[ga.as_str(), gb.as_str()])).unwrap(),
            ExitCode::from(1)
        );
        assert_eq!(
            cmd_diff(&args(&["--json", ga.as_str(), gb.as_str()])).unwrap(),
            ExitCode::from(1)
        );
    }

    #[test]
    fn diff_usage_and_load_errors() {
        let ga = TempFile::new("diff-err-a.json", &synthetic_graph_json());
        let e = cmd_diff(&args(&[ga.as_str()])).unwrap_err();
        assert_eq!(e.code, 2);
        let e = cmd_diff(&args(&[ga.as_str(), ga.as_str(), "extra"])).unwrap_err();
        assert_eq!(e.code, 2);
        assert!(e.msg.contains("extra"), "{}", e.msg);
        let e = cmd_diff(&args(&["--bogus", ga.as_str(), ga.as_str()])).unwrap_err();
        assert_eq!(e.code, 2);
        assert!(e.msg.contains("--bogus"), "{}", e.msg);
        let e = cmd_diff(&args(&["/nonexistent-cncdeps-diff.json", ga.as_str()])).unwrap_err();
        assert_eq!(e.code, 1);
        assert!(
            e.msg.contains("/nonexistent-cncdeps-diff.json"),
            "{}",
            e.msg
        );
        assert_eq!(run(&args(&["diff", "--help"])).unwrap(), ExitCode::SUCCESS);
    }

    #[test]
    fn diff_json_builder_keys() {
        let ga = cnc_deps::from_json(&synthetic_graph_json()).unwrap();
        let gb = cnc_deps::from_json(&synthetic_graph_json_b()).unwrap();
        let d = cnc_deps::diff_graphs(&ga, &gb);
        let j = diff_json(&d);
        assert!(j.contains("\"identical\": false"), "{j}");
        assert!(j.contains("\"added_nodes\": ["), "{j}");
        assert!(j.contains("\"label\": \"c.txt\""), "{j}");
        assert!(j.contains("\"changed_nodes\": ["), "{j}");
        assert!(j.contains("\"before_detail\": \"d2\""), "{j}");
        assert!(j.contains("\"after_detail\": \"d-changed\""), "{j}");
        assert!(j.contains("\"edge_deltas\": ["), "{j}");
        assert!(
            j.contains("\"kind\": \"contains\", \"before\": 1, \"after\": 2, \"delta\": 1"),
            "{j}"
        );
        assert!(j.contains("\"unresolved_before\": 0"), "{j}");
        let same = diff_json(&cnc_deps::diff_graphs(&ga, &ga));
        assert!(same.contains("\"identical\": true"), "{same}");
    }

    #[test]
    fn completions_contain_every_command_and_reject_unknown_shell() {
        for shell in ["bash", "zsh", "fish"] {
            let out = completions(shell).unwrap();
            for c in COMMANDS {
                assert!(out.contains(c), "{shell} completions missing {c}:\n{out}");
                assert!(
                    usage_text().contains(c) || *c == "help",
                    "usage missing {c}"
                );
            }
            assert_eq!(
                run(&args(&["--completions", shell])).unwrap(),
                ExitCode::SUCCESS
            );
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
        assert_eq!(run(&args(&["--man"])).unwrap(), ExitCode::SUCCESS);
    }
}
