//! Smoke tests: run the `cncdeps` binary over a synthetic graph JSON.

use std::process::Command;

fn graph_path() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join("cnc-depcli-smoke-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("graph.json");
    let json = r#"{
  "nodes": [
    {"id": 0, "label": "TEST.MIX", "kind": "Archive", "detail": "test.mix"},
    {"id": 1, "label": "TANK.SHP", "kind": "Shape", "detail": "TEST.MIX:0x1"},
    {"id": 2, "label": "UNIT.PAL", "kind": "Palette", "detail": "TEST.MIX:0x2"}
  ],
  "edges": [
    {"from": 0, "to": 1, "kind": "Contains", "label": "offset:0x1"},
    {"from": 0, "to": 2, "kind": "Contains", "label": "offset:0x2"},
    {"from": 2, "to": 1, "kind": "Palette", "label": "palette"}
  ]
}"#;
    std::fs::write(&path, json).unwrap();
    path
}

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_cncdeps"))
        .args(args)
        .output()
        .expect("run cncdeps")
}

#[test]
fn stats_query_tree_dot_mermaid_succeed() {
    let path = graph_path();
    let p = path.to_str().unwrap();

    let out = run(&["stats", p]);
    assert!(
        out.status.success(),
        "stats: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let s = String::from_utf8_lossy(&out.stdout);
    assert!(s.contains("nodes: 3"), "stats output: {s}");
    assert!(s.contains("edges: 3"), "stats output: {s}");

    let out = run(&["query", p, "TANK.SHP"]);
    assert!(
        out.status.success(),
        "query: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("TANK.SHP"));

    let out = run(&["tree", p, "TEST.MIX"]);
    assert!(
        out.status.success(),
        "tree: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("TANK.SHP"));

    let out = run(&["dot", p]);
    assert!(
        out.status.success(),
        "dot: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("digraph"));

    let out = run(&["mermaid", p]);
    assert!(
        out.status.success(),
        "mermaid: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("flowchart"));
}

#[test]
fn bogus_edge_kind_is_usage_error() {
    let path = graph_path();
    let out = run(&["dot", path.to_str().unwrap(), "--edge", "bogus"]);
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("unknown edge kind 'bogus'"), "stderr: {err}");
}
