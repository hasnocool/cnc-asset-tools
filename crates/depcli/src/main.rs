//! cncdeps — scan C&C asset dependencies, export trees/DOT/Mermaid/JSON,
//! query the graph.
//!
//! Usage:
//! ```text
//! cncdeps scan <root> [--no-ini] [--max-entries N] [--out graph.json]
//! cncdeps stats <graph.json>
//! cncdeps query <graph.json> <node-label-or-id> [--refs] [--deps] [--path <target>]
//! cncdeps tree <graph.json> <root> [--depth N]
//! cncdeps dot <graph.json> [--edge contains|references|palette|audio|video|remap] [--out file]
//! cncdeps mermaid <graph.json> [--edge K] [--out file]
//! ```
//! Exit 0 on success, 1 on error.

use std::collections::VecDeque;
use std::process::ExitCode;

use cnc_deps::{EdgeKind, Graph, NodeId, ScanOptions};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(1)
        }
    }
}

fn run(args: &[String]) -> Result<ExitCode, String> {
    let Some(cmd) = args.first() else {
        print_usage();
        return Ok(ExitCode::from(2));
    };
    // Consistent choice: subcommand `--help`/`-h` anywhere prints usage, exit 0.
    if args[1..].iter().any(|a| a == "--help" || a == "-h") {
        print_usage();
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
        other => Err(format!("unknown command `{other}` (try --help)")),
    }
}

fn print_usage() {
    println!(
        "usage:\n  cncdeps scan <root> [--no-ini] [--max-entries N] [--out graph.json]\n  cncdeps stats <graph.json>\n  cncdeps query <graph.json> <node-label-or-id> [--refs] [--deps] [--path <target>]\n  cncdeps tree <graph.json> <root> [--depth N]\n  cncdeps dot <graph.json> [--edge KIND] [--out file]\n  cncdeps mermaid <graph.json> [--edge KIND] [--out file]"
    );
}

// ---------------------------------------------------------------------------
// helpers
// ---------------------------------------------------------------------------

fn parse_edge_kind(s: &str) -> Result<EdgeKind, String> {
    match s {
        "contains" => Ok(EdgeKind::Contains),
        "references" => Ok(EdgeKind::References),
        "palette" => Ok(EdgeKind::Palette),
        "audio" => Ok(EdgeKind::Audio),
        "video" => Ok(EdgeKind::Video),
        "remap" => Ok(EdgeKind::Remap),
        other => Err(format!("unknown edge kind `{other}` (contains|references|palette|audio|video|remap)")),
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
fn flag_value(args: &[String], i: &mut usize, flag: &str) -> Result<String, String> {
    *i += 1;
    args.get(*i)
        .filter(|v| !v.starts_with("--"))
        .ok_or_else(|| format!("{flag} needs a value"))
        .map(|s| s.clone())
}

fn unknown_flag(a: &str) -> String {
    format!("unknown flag `{a}`")
}

// ---------------------------------------------------------------------------
// scan
// ---------------------------------------------------------------------------

fn cmd_scan(args: &[String]) -> Result<ExitCode, String> {
    let mut root: Option<String> = None;
    let mut opts = ScanOptions::default();
    let mut out: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--no-ini" => opts.parse_ini = false,
            "--max-entries" => {
                let v = flag_value(args, &mut i, "--max-entries")?;
                opts.max_entries = v.parse().map_err(|_| "--max-entries needs a number".to_string())?;
            }
            "--out" => {
                out = Some(flag_value(args, &mut i, "--out")?);
            }
            other if other.starts_with("--") => return Err(unknown_flag(other)),
            other if root.is_none() => root = Some(other.to_string()),
            other => return Err(format!("unexpected argument `{other}`")),
        }
        i += 1;
    }
    let root = root.ok_or("scan needs <root>")?;
    let start = std::time::Instant::now();
    let graph = cnc_deps::scan_root(std::path::Path::new(&root), &opts)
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

fn cmd_stats(args: &[String]) -> Result<ExitCode, String> {
    if let Some(f) = args.iter().find(|a| a.starts_with("--")) {
        return Err(unknown_flag(f));
    }
    if args.len() > 1 {
        return Err(format!("unexpected argument `{}`", args[1]));
    }
    let path = args.first().ok_or("stats needs <graph.json>")?;
    let g = load_graph(path)?;
    let s = g.stats();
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

fn cmd_query(args: &[String]) -> Result<ExitCode, String> {
    let mut pos: Vec<String> = Vec::new();
    let mut refs = false;
    let mut path_target: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--refs" => refs = true,
            "--deps" => {}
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
        return Err(format!("unexpected argument `{}`", pos[2]));
    }
    if pos.len() < 2 {
        return Err("query needs <graph.json> <node-label-or-id>".into());
    }
    let g = load_graph(&pos[0])?;
    let node = find_node(&g, &pos[1]).ok_or_else(|| format!("no node matching `{}`", pos[1]))?;
    let id = node.id;
    print_node(node);

    if refs {
        for (e, n) in g.neighbors(id) {
            if e.to == id {
                println!("  <- [refs] {} ({})", n.label, e.label);
            }
        }
    }
    if deps {
        for (e, n) in g.neighbors(id) {
            if e.from == id {
                println!("  -> [{}] {} ({})", edge_name(e.kind), n.label, e.label);
            }
        }
    }
    if let Some(target) = path_target {
        let Some(target_id) = node_id(&g, &target) else {
            return Err(format!("no node matching `{target}`"));
        };
        match shortest_path(&g, id, target_id) {
            Some(p) => {
                println!("path ({} hops):", p.len() - 1);
                for nid in &p {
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
        for (e, n) in g.neighbors(id) {
            let _ = e;
            if seen.insert(n.id) {
                prev.insert(n.id, id);
                q.push_back(n.id);
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// tree
// ---------------------------------------------------------------------------

fn cmd_tree(args: &[String]) -> Result<ExitCode, String> {
    let mut pos = Vec::new();
    let mut depth = 5usize;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--depth" => {
                let v = flag_value(args, &mut i, "--depth")?;
                depth = v.parse().map_err(|_| "--depth needs a number".to_string())?;
            }
            other if other.starts_with("--") => return Err(unknown_flag(other)),
            other => pos.push(other.to_string()),
        }
        i += 1;
    }
    if pos.len() > 2 {
        return Err(format!("unexpected argument `{}`", pos[2]));
    }
    if pos.len() < 2 {
        return Err("tree needs <graph.json> <root>".into());
    }
    let g = load_graph(&pos[0])?;
    let root = node_id(&g, &pos[1]).ok_or_else(|| format!("no node matching `{}`", pos[1]))?;
    print!("{}", cnc_deps::to_tree(&g, root, depth));
    Ok(ExitCode::SUCCESS)
}

// ---------------------------------------------------------------------------
// dot / mermaid
// ---------------------------------------------------------------------------

fn cmd_dot(args: &[String]) -> Result<ExitCode, String> {
    export_cmd(args, false)
}

fn cmd_mermaid(args: &[String]) -> Result<ExitCode, String> {
    export_cmd(args, true)
}

fn export_cmd(args: &[String], mermaid: bool) -> Result<ExitCode, String> {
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
        return Err(format!("unexpected argument `{}`", pos[1]));
    }
    let Some(path) = pos.first() else {
        return Err(format!("{} needs <graph.json>", if mermaid { "mermaid" } else { "dot" }));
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
        assert!(e.contains("--bogus"), "{e}");
        let e = cmd_scan(&args(&[".", "--out"])).unwrap_err();
        assert!(e.contains("--out"), "{e}");
        let e = cmd_stats(&args(&["g.json", "extra"])).unwrap_err();
        assert!(e.contains("extra"), "{e}");
        let e = cmd_stats(&args(&["--bogus"])).unwrap_err();
        assert!(e.contains("--bogus"), "{e}");
        let e = cmd_query(&args(&["g.json", "n", "extra"])).unwrap_err();
        assert!(e.contains("extra"), "{e}");
        let e = cmd_query(&args(&["g.json", "n", "--path"])).unwrap_err();
        assert!(e.contains("--path"), "{e}");
        let e = cmd_dot(&args(&["g.json", "--bogus"])).unwrap_err();
        assert!(e.contains("--bogus"), "{e}");
        let e = cmd_dot(&args(&["g.json", "extra"])).unwrap_err();
        assert!(e.contains("extra"), "{e}");
        let e = cmd_mermaid(&args(&["g.json", "--edge"])).unwrap_err();
        assert!(e.contains("--edge"), "{e}");
        assert_eq!(run(&args(&["stats", "--help"])).unwrap(), ExitCode::SUCCESS);
    }
}
