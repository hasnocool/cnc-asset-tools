//! Graph-to-graph diff (`cncdeps diff`).
//!
//! Node identity is `(label, kind)`, deliberately NOT `NodeId`: ids are
//! positional indices into one graph, so the same logical node carries
//! different ids across scans. Duplicate `(label, kind)` nodes are
//! matched as a multiset: identical details pair off first, remaining
//! details pair in sorted order as changed, excess is added/removed.
//! `detail` carries the size/offset text (`size=...`), so a size change
//! surfaces as a changed detail.
//!
//! Edge identity is `(from, to, kind, label)` with endpoints rendered
//! `label|Kind`, or `#missing:<id>` when the endpoint node is absent.
//! Unresolved (dangling-endpoint) edge counts are reported when present;
//! graphs loaded via `from_json` cannot contain them (load rejects
//! edges to missing nodes), so for JSON inputs this is always zero.

use std::collections::{BTreeMap, HashMap};

use crate::{EdgeKind, Graph, Node, NodeKind};

/// A node as reported by a diff (no `NodeId`: ids are graph-local).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffNode {
    pub label: String,
    pub kind: NodeKind,
    pub detail: String,
}

impl From<&Node> for DiffNode {
    fn from(n: &Node) -> Self {
        Self {
            label: n.label.clone(),
            kind: n.kind,
            detail: n.detail.clone(),
        }
    }
}

/// Same `(label, kind)` in both graphs, different `detail`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedNode {
    pub label: String,
    pub kind: NodeKind,
    pub before_detail: String,
    pub after_detail: String,
}

/// An edge as reported by a diff, endpoints by identity (see module doc).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffEdge {
    pub from: String,
    pub to: String,
    pub kind: EdgeKind,
    pub label: String,
}

/// Per-`EdgeKind` count change (`after - before`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EdgeKindDelta {
    pub kind: EdgeKind,
    pub before: usize,
    pub after: usize,
    pub delta: i64,
}

/// Result of [`diff_graphs`]. All lists are in deterministic sorted order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GraphDiff {
    pub added_nodes: Vec<DiffNode>,
    pub removed_nodes: Vec<DiffNode>,
    pub changed_nodes: Vec<ChangedNode>,
    pub added_edges: Vec<DiffEdge>,
    pub removed_edges: Vec<DiffEdge>,
    /// One entry per `EdgeKind`, in enum declaration order.
    pub edge_deltas: Vec<EdgeKindDelta>,
    /// Edges with a missing endpoint in the first graph.
    pub unresolved_before: usize,
    /// Edges with a missing endpoint in the second graph.
    pub unresolved_after: usize,
}

impl GraphDiff {
    /// True when nothing differs: no added/removed/changed nodes or
    /// edges, no edge-count delta, no unresolved-count change.
    pub fn is_identical(&self) -> bool {
        self.added_nodes.is_empty()
            && self.removed_nodes.is_empty()
            && self.changed_nodes.is_empty()
            && self.added_edges.is_empty()
            && self.removed_edges.is_empty()
            && self.edge_deltas.iter().all(|d| d.delta == 0)
            && self.unresolved_before == self.unresolved_after
    }
}

const EDGE_KINDS: [EdgeKind; 6] = [
    EdgeKind::Contains,
    EdgeKind::References,
    EdgeKind::Palette,
    EdgeKind::Audio,
    EdgeKind::Video,
    EdgeKind::Remap,
];

fn endpoint(g: &Graph, id: crate::NodeId) -> String {
    match g.node(id) {
        Some(n) => format!("{}|{:?}", n.label, n.kind),
        None => format!("#missing:{}", id.0),
    }
}

fn diff_edge(g: &Graph, e: &crate::Edge) -> DiffEdge {
    DiffEdge {
        from: endpoint(g, e.from),
        to: endpoint(g, e.to),
        kind: e.kind,
        label: e.label.clone(),
    }
}

fn unresolved_count(g: &Graph) -> usize {
    g.edges
        .iter()
        .filter(|e| g.node(e.from).is_none() || g.node(e.to).is_none())
        .count()
}

/// Diff `a` (before) against `b` (after). See module docs for identity.
pub fn diff_graphs(a: &Graph, b: &Graph) -> GraphDiff {
    let mut diff = GraphDiff {
        unresolved_before: unresolved_count(a),
        unresolved_after: unresolved_count(b),
        ..Default::default()
    };

    // Nodes, grouped by identity, details sorted for determinism.
    let group = |g: &Graph| {
        let mut m: BTreeMap<(String, NodeKind), Vec<String>> = BTreeMap::new();
        for n in &g.nodes {
            m.entry((n.label.clone(), n.kind))
                .or_default()
                .push(n.detail.clone());
        }
        for v in m.values_mut() {
            v.sort();
        }
        m
    };
    let ga = group(a);
    let gb = group(b);
    let identities: std::collections::BTreeSet<&(String, NodeKind)> =
        ga.keys().chain(gb.keys()).collect();
    for id in identities {
        let (label, kind) = (id.0.clone(), id.1);
        let mut da: Vec<String> = ga.get(id).cloned().unwrap_or_default();
        let mut db: Vec<String> = gb.get(id).cloned().unwrap_or_default();
        // Pair off identical details first (multiset intersection).
        let mut i = 0;
        while i < da.len() {
            if let Some(pos) = db.iter().position(|d| *d == da[i]) {
                db.remove(pos);
                da.remove(i);
            } else {
                i += 1;
            }
        }
        let common = da.len().min(db.len());
        for k in 0..common {
            diff.changed_nodes.push(ChangedNode {
                label: label.clone(),
                kind,
                before_detail: da[k].clone(),
                after_detail: db[k].clone(),
            });
        }
        for d in &da[common..] {
            diff.removed_nodes.push(DiffNode {
                label: label.clone(),
                kind,
                detail: d.clone(),
            });
        }
        for d in &db[common..] {
            diff.added_nodes.push(DiffNode {
                label: label.clone(),
                kind,
                detail: d.clone(),
            });
        }
    }

    // Edges as a multiset over edge identity.
    let count_edges = |g: &Graph| {
        let mut m: BTreeMap<(String, String, EdgeKind, String), usize> = BTreeMap::new();
        for e in &g.edges {
            let d = diff_edge(g, e);
            *m.entry((d.from, d.to, d.kind, d.label)).or_default() += 1;
        }
        m
    };
    let ea = count_edges(a);
    let eb = count_edges(b);
    let ekeys: std::collections::BTreeSet<&(String, String, EdgeKind, String)> =
        ea.keys().chain(eb.keys()).collect();
    for k in ekeys {
        let (from, to, kind, label) = (k.0.clone(), k.1.clone(), k.2, k.3.clone());
        let (ca, cb) = (
            ea.get(k).copied().unwrap_or(0),
            eb.get(k).copied().unwrap_or(0),
        );
        for _ in 0..ca.saturating_sub(cb) {
            diff.removed_edges.push(DiffEdge {
                from: from.clone(),
                to: to.clone(),
                kind,
                label: label.clone(),
            });
        }
        for _ in 0..cb.saturating_sub(ca) {
            diff.added_edges.push(DiffEdge {
                from: from.clone(),
                to: to.clone(),
                kind,
                label: label.clone(),
            });
        }
    }

    // Per-kind count deltas over raw edges (dangling included).
    let counts = |g: &Graph| {
        let mut m: HashMap<EdgeKind, usize> = HashMap::new();
        for e in &g.edges {
            *m.entry(e.kind).or_default() += 1;
        }
        m
    };
    let (ca, cb) = (counts(a), counts(b));
    diff.edge_deltas = EDGE_KINDS
        .iter()
        .map(|&kind| {
            let (before, after) = (
                ca.get(&kind).copied().unwrap_or(0),
                cb.get(&kind).copied().unwrap_or(0),
            );
            EdgeKindDelta {
                kind,
                before,
                after,
                delta: after as i64 - before as i64,
            }
        })
        .collect();

    diff
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EdgeKind as EK, NodeKind as NK};

    fn base() -> Graph {
        let mut g = Graph::default();
        let a = g.add_node("a.mix", NK::Archive, "a.mix size=10");
        let b = g.add_node("b.txt", NK::Other, "b.txt size=3");
        g.add_edge(a, b, EK::Contains, "contains");
        g
    }

    #[test]
    fn identical_despite_node_id_permutation() {
        // Same logical graph, nodes inserted in reverse order: ids differ,
        // identity (label, kind) does not. Must report no differences.
        let mut g = Graph::default();
        let b = g.add_node("b.txt", NK::Other, "b.txt size=3");
        let a = g.add_node("a.mix", NK::Archive, "a.mix size=10");
        g.add_edge(a, b, EK::Contains, "contains");
        let d = diff_graphs(&base(), &g);
        assert!(d.is_identical(), "{d:?}");
        // Round-trip through JSON (renumbers) stays identical too.
        let rt = crate::from_json(&crate::to_json(&base())).unwrap();
        assert!(diff_graphs(&base(), &rt).is_identical());
    }

    #[test]
    fn added_removed_and_changed_nodes() {
        let mut g = base();
        // Change b.txt detail (size), drop nothing, add c.txt.
        g.nodes[1].detail = "b.txt size=4".into();
        let c = g.add_node("c.txt", NK::Other, "c.txt size=1");
        let a = crate::NodeId(0);
        g.add_edge(a, c, EK::Contains, "contains");

        let d = diff_graphs(&base(), &g);
        assert!(!d.is_identical());
        assert_eq!(d.added_nodes.len(), 1);
        assert_eq!(d.added_nodes[0].label, "c.txt");
        assert!(d.removed_nodes.is_empty(), "{:?}", d.removed_nodes);
        assert_eq!(d.changed_nodes.len(), 1);
        assert_eq!(d.changed_nodes[0].label, "b.txt");
        assert_eq!(d.changed_nodes[0].before_detail, "b.txt size=3");
        assert_eq!(d.changed_nodes[0].after_detail, "b.txt size=4");
        assert_eq!(d.added_edges.len(), 1);
        let contains = d
            .edge_deltas
            .iter()
            .find(|x| x.kind == EK::Contains)
            .unwrap();
        assert_eq!((contains.before, contains.after, contains.delta), (1, 2, 1));

        // Reverse direction: added becomes removed.
        let r = diff_graphs(&g, &base());
        assert_eq!(r.removed_nodes.len(), 1);
        assert_eq!(r.removed_nodes[0].label, "c.txt");
        assert!(r.added_nodes.is_empty());
        assert_eq!(r.changed_nodes[0].before_detail, "b.txt size=4");
    }

    #[test]
    fn rewired_edge_same_counts_is_not_identical() {
        let mut g = base();
        let c = g.add_node("c.txt", NK::Other, "c.txt size=1");
        g.edges[0].to = c;
        let d = diff_graphs(&base(), &g);
        assert!(!d.is_identical(), "{d:?}");
        assert_eq!(d.added_nodes.len(), 1);
        assert_eq!(d.removed_edges.len(), 1);
        assert_eq!(d.added_edges.len(), 1);
        assert!(d.edge_deltas.iter().all(|x| x.delta == 0));
    }

    #[test]
    fn dangling_edge_counts_as_unresolved() {
        let mut g = base();
        g.add_edge(crate::NodeId(0), crate::NodeId(99), EK::References, "ref");
        let d = diff_graphs(&base(), &g);
        assert_eq!(d.unresolved_before, 0);
        assert_eq!(d.unresolved_after, 1);
        assert!(!d.is_identical());
        assert!(
            d.added_edges.iter().any(|e| e.to == "#missing:99"),
            "{:?}",
            d.added_edges
        );
    }

    #[test]
    fn duplicate_identity_matched_as_multiset() {
        let mut g = Graph::default();
        g.add_node("X", NK::Entry, "d1");
        g.add_node("X", NK::Entry, "d2");
        let mut h = Graph::default();
        h.add_node("X", NK::Entry, "d2");
        h.add_node("X", NK::Entry, "d1");
        h.add_node("X", NK::Entry, "d3");
        let d = diff_graphs(&g, &h);
        assert!(d.changed_nodes.is_empty(), "{:?}", d.changed_nodes);
        assert_eq!(d.added_nodes.len(), 1);
        assert_eq!(d.added_nodes[0].detail, "d3");
    }
}
