//! JSON (de)serialization and DOT / Mermaid / tree exports.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::{DepError, EdgeKind, Graph, NodeId, NodeKind};

// ---------------------------------------------------------------------------
// JSON
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize)]
struct JsonNode {
    id: u32,
    label: String,
    kind: NodeKind,
    detail: String,
}

#[derive(Serialize, Deserialize)]
struct JsonEdge {
    from: u32,
    to: u32,
    kind: EdgeKind,
    label: String,
}

#[derive(Serialize, Deserialize)]
struct JsonGraph {
    nodes: Vec<JsonNode>,
    edges: Vec<JsonEdge>,
}

/// Stable, pretty JSON of the graph.
pub fn to_json(graph: &Graph) -> String {
    let jg = JsonGraph {
        nodes: graph
            .nodes
            .iter()
            .map(|n| JsonNode {
                id: n.id.0,
                label: n.label.clone(),
                kind: n.kind,
                detail: n.detail.clone(),
            })
            .collect(),
        edges: graph
            .edges
            .iter()
            .map(|e| JsonEdge {
                from: e.from.0,
                to: e.to.0,
                kind: e.kind,
                label: e.label.clone(),
            })
            .collect(),
    };
    serde_json::to_string_pretty(&jg).unwrap_or_else(|e| format!("{{\"error\":\"{e}\"}}"))
}

/// Rebuild a graph from JSON text.
pub fn from_json(text: &str) -> Result<Graph, DepError> {
    let jg: JsonGraph = serde_json::from_str(text).map_err(|e| DepError::Json(e.to_string()))?;
    let node_count = jg.nodes.len();
    let mut seen = HashSet::with_capacity(node_count);
    for n in &jg.nodes {
        if n.id as usize >= node_count || !seen.insert(n.id) {
            return Err(DepError::BadGraph(format!(
                "node id {} is not a dense 0..{} id",
                n.id, node_count
            )));
        }
    }
    let mut g = Graph::default();
    for n in jg.nodes {
        while g.nodes.len() <= n.id as usize {
            // tolerate gaps by padding (should not occur from to_json)
            g.nodes.push(crate::Node {
                id: NodeId(g.nodes.len() as u32),
                label: String::new(),
                kind: NodeKind::Other,
                detail: String::new(),
            });
        }
        g.nodes[n.id as usize] = crate::Node {
            id: NodeId(n.id),
            label: n.label,
            kind: n.kind,
            detail: n.detail,
        };
    }
    for e in jg.edges {
        let (from, to) = (NodeId(e.from), NodeId(e.to));
        if g.node(from).is_none() || g.node(to).is_none() {
            return Err(DepError::BadGraph(format!(
                "edge {from:?} -> {to:?} references missing node"
            )));
        }
        g.edges.push(crate::Edge {
            from,
            to,
            kind: e.kind,
            label: e.label,
        });
    }
    Ok(g)
}

// ---------------------------------------------------------------------------
// DOT
// ---------------------------------------------------------------------------

/// Graphviz DOT. `kind` filters edges when given.
pub fn to_dot(graph: &Graph, kind: Option<EdgeKind>) -> String {
    let mut s = String::from("digraph deps {\n  rankdir=LR;\n  node [shape=box];\n");
    for n in &graph.nodes {
        let shape = match n.kind {
            NodeKind::Archive => "folder",
            NodeKind::Entry => "ellipse",
            NodeKind::IniSection => "tab",
            NodeKind::IniKey => "note",
            NodeKind::Image | NodeKind::Shape | NodeKind::Palette => "rect",
            NodeKind::Audio | NodeKind::Video => "cds",
            NodeKind::Other => "plaintext",
        };
        let label = dot_escape(&n.label);
        let _ = writeln!(
            s,
            "  n{} [label=\"{label}\\n{}\", shape={shape}];",
            n.id.0,
            node_kind_name(n.kind)
        );
    }
    for e in &graph.edges {
        if let Some(k) = kind {
            if e.kind != k {
                continue;
            }
        }
        let style = match e.kind {
            EdgeKind::Contains => "solid",
            EdgeKind::References => "dashed",
            EdgeKind::Palette => "dotted",
            _ => "bold",
        };
        let color = edge_kind_color(e.kind);
        let _ = writeln!(
            s,
            "  n{} -> n{} [label=\"{}\", style={style}, color={color}];",
            e.from.0,
            e.to.0,
            dot_escape(&e.label)
        );
    }
    s.push_str("}\n");
    s
}

fn dot_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn node_kind_name(k: NodeKind) -> &'static str {
    match k {
        NodeKind::Archive => "archive",
        NodeKind::Entry => "entry",
        NodeKind::IniSection => "ini-section",
        NodeKind::IniKey => "ini-key",
        NodeKind::Image => "image",
        NodeKind::Shape => "shape",
        NodeKind::Audio => "audio",
        NodeKind::Video => "video",
        NodeKind::Palette => "palette",
        NodeKind::Other => "other",
    }
}

fn edge_kind_color(k: EdgeKind) -> &'static str {
    match k {
        EdgeKind::Contains => "black",
        EdgeKind::References => "blue",
        EdgeKind::Palette => "purple",
        EdgeKind::Audio => "green",
        EdgeKind::Video => "red",
        EdgeKind::Remap => "orange",
    }
}

// ---------------------------------------------------------------------------
// Mermaid
// ---------------------------------------------------------------------------

/// Mermaid flowchart. Node ids are `n{id}` — safe identifiers.
pub fn to_mermaid(graph: &Graph, kind: Option<EdgeKind>) -> String {
    let mut s = String::from("flowchart LR\n");
    for n in &graph.nodes {
        let shape_l = match n.kind {
            NodeKind::Archive => "[",
            NodeKind::IniKey => "(/",
            NodeKind::Audio | NodeKind::Video => "((",
            _ => "(",
        };
        let shape_r = match n.kind {
            NodeKind::Archive => "]",
            NodeKind::IniKey => "/)",
            NodeKind::Audio | NodeKind::Video => "))",
            _ => ")",
        };
        let label = mermaid_escape(&n.label);
        let _ = writeln!(s, "  n{}{shape_l}\"{label}\"{shape_r}", n.id.0);
    }
    let arrow = |k: EdgeKind| -> &'static str {
        match k {
            EdgeKind::Contains => "-->",
            EdgeKind::References => "-.->",
            EdgeKind::Palette => "==>",
            _ => "-->",
        }
    };
    for e in &graph.edges {
        if let Some(k) = kind {
            if e.kind != k {
                continue;
            }
        }
        let label = mermaid_escape(&e.label);
        let _ = writeln!(
            s,
            "  n{} {}|\"{label}\"| n{}",
            e.from.0,
            arrow(e.kind),
            e.to.0
        );
    }
    s
}

fn mermaid_escape(s: &str) -> String {
    s.replace('"', "'").replace(['\n', '\r'], " ")
}

// ---------------------------------------------------------------------------
// Tree
// ---------------------------------------------------------------------------

/// ASCII tree from `root`, max `max_depth` levels. Cycle-safe: a node on
/// the current path prints as `(cycle)` and is not descended again.
pub fn to_tree(graph: &Graph, root: NodeId, max_depth: usize) -> String {
    if graph.node(root).is_none() {
        return String::new();
    }
    // Adjacency: from -> [(edge, to)].
    let mut adj: HashMap<NodeId, Vec<(crate::Edge, NodeId)>> = HashMap::new();
    for e in &graph.edges {
        adj.entry(e.from).or_default().push((e.clone(), e.to));
    }
    let mut out = String::new();
    let mut path: HashSet<NodeId> = HashSet::new();
    tree_walk(graph, root, &adj, 0, max_depth, &mut path, &mut out, "");
    out
}

#[allow(clippy::too_many_arguments)]
fn tree_walk(
    graph: &Graph,
    id: NodeId,
    adj: &HashMap<NodeId, Vec<(crate::Edge, NodeId)>>,
    depth: usize,
    max_depth: usize,
    path: &mut HashSet<NodeId>,
    out: &mut String,
    indent: &str,
) {
    let node = match graph.node(id) {
        Some(n) => n,
        None => return,
    };
    let cycle = path.contains(&id);
    let _ = writeln!(
        out,
        "{indent}{} [{}] {}",
        node.label,
        node_kind_name(node.kind),
        node.detail
    );
    if cycle || depth >= max_depth {
        if cycle {
            let _ = writeln!(out, "{indent}  (cycle)");
        }
        return;
    }
    path.insert(id);
    let children = adj.get(&id).cloned().unwrap_or_default();
    let n = children.len();
    for (i, (edge, to)) in children.iter().enumerate() {
        let last = i + 1 == n;
        let branch = if last { "`- " } else { "|- " };
        let _ = write!(out, "{indent}{branch}[{}] ", edge_kind_name(edge.kind));
        let child_indent = format!("{indent}{} ", if last { "   " } else { "|  " });
        tree_walk(
            graph,
            *to,
            adj,
            depth + 1,
            max_depth,
            path,
            out,
            &child_indent,
        );
    }
    path.remove(&id);
}

fn edge_kind_name(k: EdgeKind) -> &'static str {
    match k {
        EdgeKind::Contains => "contains",
        EdgeKind::References => "references",
        EdgeKind::Palette => "palette",
        EdgeKind::Audio => "audio",
        EdgeKind::Video => "video",
        EdgeKind::Remap => "remap",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn huge_node_id_rejected() {
        let text =
            r#"{"nodes":[{"id":4000000000,"label":"x","kind":"Other","detail":""}],"edges":[]}"#;
        assert!(matches!(from_json(text), Err(DepError::BadGraph(_))));
    }
}
