//! cncdeps — scan C&C asset dependencies, export trees/DOT/Mermaid/JSON,
//! query the graph.
//!
//! Usage:
//! ```text
//! cncdeps scan <root> [--no-ini] [--max-entries N=100000] [--out graph.json]
//! cncdeps stats [--json] <graph.json>
//! cncdeps query [--json] <graph.json> <node-label-or-id> [--refs] [--deps] [--path <target>]
//! cncdeps tree <graph.json> <root> [--depth N=5]
//! cncdeps dot <graph.json> [--edge contains|references|palette|audio|video|remap] [--out file]
//! cncdeps mermaid <graph.json> [--edge K] [--out file]
//! ```
//! Exit 0 success, 1 runtime error, 2 usage error (usage errors on stderr).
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
        "scan" => "usage: cncdeps scan <root> [--no-ini] [--max-entries N=100000] [--out graph.json]\n  example: cncdeps scan /path/to/install --out graph.json\n",
        "stats" => "usage: cncdeps stats [--json] <graph.json>\n  example: cncdeps stats graph.json\n",
        "query" => "usage: cncdeps query [--json] <graph.json> <node-label-or-id> [--refs] [--deps] [--path <target>]\n  example: cncdeps query graph.json conquer.mix --deps\n",
        "tree" => "usage: cncdeps tree <graph.json> <root> [--depth N=5]\n  example: cncdeps tree graph.json conquer.mix --depth 5\n",
        "dot" => "usage: cncdeps dot <graph.json> [--edge contains|references|palette|audio|video|remap] [--out file]\n  example: cncdeps dot graph.json --out graph.dot\n",
        "mermaid" => "usage: cncdeps mermaid <graph.json> [--edge KIND] [--out file]\n  example: cncdeps mermaid graph.json --out graph.mmd\n",
        _ => return usage_text().to_string(),
    };
    format!("{text}exit codes: 0 success, 1 runtime error, 2 usage error.\n")
}

fn usage_text() -> &'static str {
    "usage:\n  cncdeps scan <root> [--no-ini] [--max-entries N=100000] [--out graph.json]\n  cncdeps stats [--json] <graph.json>\n  cncdeps query [--json] <graph.json> <node-label-or-id> [--refs] [--deps] [--path <target>]\n  cncdeps tree <graph.json> <root> [--depth N=5]\n  cncdeps dot <graph.json> [--edge contains|references|palette|audio|video|remap] [--out file]\n  cncdeps mermaid <graph.json> [--edge KIND] [--out file]\n\nnotes:\n  errors: `error: {msg}` on stderr.\n  exit codes: 0 success, 1 runtime error, 2 usage error.\n\nexamples:\n  cncdeps scan /path/to/install --out graph.json\n  cncdeps stats graph.json\n  cncdeps query graph.json conquer.mix --deps\n  cncdeps tree graph.json conquer.mix --depth 5\n  cncdeps dot graph.json --out graph.dot\n  cncdeps mermaid graph.json --out graph.mmd\n"
}

fn print_usage() {
    print!("{}", usage_text());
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
        .map(|s| s.clone())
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
            .map_or(false, |x| x.eq_ignore_ascii_case("MIX"))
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
}
