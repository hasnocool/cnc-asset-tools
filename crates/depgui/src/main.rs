//! `cncdepview` — interactive asset dependency graph viewer.
//!
//! Loads a `cncdeps` graph JSON (or scans an asset directory), lays it out
//! (BFS layers or a seeded spring relaxation), and renders it with
//! winit + softbuffer. Keyboard: arrows/WASD pan, +/- zoom, click select,
//! `f` focus one-hop neighbourhood, `t` layered, `g` spring, `k`/`K` cycle
//! edge filter (forward/reverse), `j` cycle node-kind filter, `/` search,
//! `h` legend, `q` quit, `r` reset view. Letter bindings are
//! case-insensitive except `K` (Shift+K reverse). Esc clears
//! search/preview/log first, then quits.
mod logging;
mod preview;

use std::collections::{HashSet, VecDeque};
use std::num::NonZeroU32;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;

use cnc_deps::{EdgeKind, Graph, NodeKind, ScanOptions};
use logging::{Level, Log};
use preview::{Media, Preview};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

const MAX_SPRING_NODES: usize = 1200;
const MAX_VIEW_NODES: usize = 2000;

/// Whether spring layout must be skipped for `n` visible nodes.
fn spring_over_cap(n: usize) -> bool {
    n > MAX_SPRING_NODES
}
/// Categories with at least this many children collapse into one group node.
const GROUP_THRESHOLD: usize = 10;
/// Members shown when a group is expanded (keeps layout bounded).
const GROUP_EXPAND_CAP: usize = 300;
const NODE_W: f32 = 130.0;
const NODE_H: f32 = 18.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum LayoutKind {
    Layered,
    Spring,
}

struct Group {
    /// Synthetic graph node index labelled `Kind ×N`.
    node: usize,
    members: Vec<usize>,
    expanded: bool,
}

struct View {
    graph: Graph,
    /// World positions aligned with `graph.nodes`.
    pos: Vec<(f32, f32)>,
    /// Visible node indices (indices into graph.nodes).
    visible: Vec<usize>,
    selected: Option<usize>,
    hovered: Option<usize>,
    focus: bool,
    layout: LayoutKind,
    filter: Option<EdgeKind>,
    kind_filter: Option<NodeKind>,
    query: String,
    searching: bool,
    show_legend: bool,
    status: String,
    pan: (f32, f32),
    zoom: f32,
    /// Last window size in physical pixels.
    viewport: (f32, f32),
    dragging: bool,
    drag_from: (f32, f32),
    drag_moved: bool,
    /// Decoded asset for the selected node (metadata + view/playback).
    preview: Option<Preview>,
    /// Preview panel hidden (`v` toggles); preview data kept.
    preview_collapsed: bool,
    groups: Vec<Group>,
    /// Member graph index -> group index.
    member_group: std::collections::HashMap<usize, usize>,
    /// Session log (errors/debug, mirrored to stderr and a file).
    log: Log,
}

fn arg_path() -> Option<String> {
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--render"
            || a == "--preview"
            || a == "--preview-frame"
            || a == "--select"
            || a == "--log"
            || a == "--audio-position"
        {
            args.next();
            continue;
        }
        if a == "--overview" || a == "--expand" {
            continue;
        }
        if !a.starts_with('-') {
            return Some(a);
        }
    }
    None
}

/// Save the canvas as an RGBA PNG (headless `--render` output).
fn save_png(path: &str, canvas: &Canvas) -> Result<(), String> {
    let mut rgba = Vec::with_capacity(canvas.w * canvas.h * 4);
    for &c in &canvas.buf {
        rgba.push(((c >> 16) & 0xFF) as u8);
        rgba.push(((c >> 8) & 0xFF) as u8);
        rgba.push((c & 0xFF) as u8);
        rgba.push(255);
    }
    let img = cnc_imaging::Image::from_rgba(canvas.w as u32, canvas.h as u32, rgba)
        .map_err(|e| format!("{e:?}"))?;
    img.save(std::path::Path::new(path))
        .map_err(|e| format!("{path}: {e}"))
}

fn load_graph(path: &str) -> Result<Graph, String> {
    let p = std::path::Path::new(path);
    if p.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("json"))
        .unwrap_or(false)
    {
        let text = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
        cnc_deps::from_json(&text).map_err(|e| format!("{}: {e}", p.display()))
    } else {
        eprintln!("scanning {} ...", p.display());
        cnc_deps::scan_root(p, &ScanOptions::default()).map_err(|e| format!("{}: {e}", p.display()))
    }
}

const EMPTY_GRAPH_STATUS: &str = "empty graph - drop a graph.json";

fn empty_graph_status(node_count: usize) -> Option<&'static str> {
    (node_count == 0).then_some(EMPTY_GRAPH_STATUS)
}

fn drop_failed_status(e: &str) -> String {
    format!("drop failed: {e}")
}

impl View {
    fn new(graph: Graph) -> Self {
        let n = graph.nodes.len();
        let pos = (0..n)
            .map(|i| {
                (
                    (i % 10) as f32 * (NODE_W + 30.0),
                    (i / 10) as f32 * (NODE_H + 14.0),
                )
            })
            .collect();
        let mut v = View {
            graph,
            pos,
            visible: Vec::new(),
            selected: None,
            hovered: None,
            focus: false,
            layout: LayoutKind::Layered,
            filter: None,
            kind_filter: None,
            query: String::new(),
            searching: false,
            show_legend: true,
            status: String::new(),
            pan: (40.0, 60.0),
            zoom: 0.8,
            viewport: (1200.0, 800.0),
            dragging: false,
            drag_from: (0.0, 0.0),
            drag_moved: false,
            preview: None,
            preview_collapsed: false,
            groups: Vec::new(),
            member_group: std::collections::HashMap::new(),
            log: Log::new(false, None),
        };
        v.build_groups();
        if n > 200 {
            v.focus = true;
            v.selected = v
                .graph
                .nodes
                .iter()
                .position(|node| node.kind == NodeKind::Archive)
                .or(Some(0));
        }
        v.rebuild_view();
        v
    }

    /// Focus the next archive in file order (wraps).
    fn next_archive(&mut self) {
        let archives: Vec<usize> = self
            .graph
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.kind == NodeKind::Archive)
            .map(|(i, _)| i)
            .collect();
        if archives.is_empty() {
            return;
        }
        let cur = self
            .selected
            .and_then(|s| archives.iter().position(|&a| a == s))
            .unwrap_or(usize::MAX);
        let next = if cur == usize::MAX {
            archives[0]
        } else {
            archives[(cur + 1) % archives.len()]
        };
        self.selected = Some(next);
        self.set_selection(Some(next));
        self.focus = true;
        self.rebuild_view();
    }

    fn set_selection(&mut self, hit: Option<usize>) {
        self.selected = hit;
        self.preview = hit.map(|i| {
            if self.groups.iter().any(|g| g.node == i) {
                let label = self.graph.nodes[i].label.clone();
                let kind = self.graph.nodes[i].kind;
                let members = self
                    .groups
                    .iter()
                    .find(|g| g.node == i)
                    .map(|g| g.members.clone())
                    .unwrap_or_default();
                let samples: Vec<String> = members
                    .iter()
                    .take(6)
                    .map(|&m| self.graph.nodes[m].label.clone())
                    .collect();
                Preview::group_summary(&label, kind, members.len(), &samples)
            } else {
                Preview::load(&self.graph, i)
            }
        });
        if hit.is_none() {
            self.log.info("selection cleared");
        }
        self.log_preview_state();
        if self.preview.is_some() {
            self.fit_view();
        }
    }

    fn log_preview_state(&mut self) {
        let Some(p) = &self.preview else { return };
        let title = p.title.clone();
        let summary = p.summary();
        let diags: Vec<(Level, String)> = p
            .diagnostics
            .iter()
            .map(|d| (d.level, d.msg.clone()))
            .collect();
        self.log.info(format!("select: {title}"));
        self.log.info(format!("preview: {summary}"));
        for (level, msg) in diags {
            self.log.log(level, msg);
        }
    }

    /// Collapse large categories under each archive into synthetic
    /// `Kind ×N` group nodes so one archive does not flatten into hundreds
    /// of nodes (and an unreadably wide layout).
    fn build_groups(&mut self) {
        let archives: Vec<usize> = self
            .graph
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.kind == NodeKind::Archive)
            .map(|(i, _)| i)
            .collect();
        for a in archives {
            let mut by_kind: std::collections::HashMap<NodeKind, Vec<usize>> =
                std::collections::HashMap::new();
            for e in &self.graph.edges {
                if e.kind != EdgeKind::Contains || e.from != cnc_deps::NodeId(a as u32) {
                    continue;
                }
                let fi = e.to.0 as usize;
                if fi == a || self.member_group.contains_key(&fi) {
                    continue;
                }
                let kind = self.graph.nodes[fi].kind;
                by_kind.entry(kind).or_default().push(fi);
            }
            for (kind, members) in by_kind {
                if members.len() < GROUP_THRESHOLD {
                    continue;
                }
                let label = format!("{kind:?} x{}", members.len());
                let detail = format!("group of {} {:?} entries", members.len(), kind);
                let node = self.graph.add_node(&label, kind, detail);
                self.pos.push((0.0, 0.0));
                self.graph.add_edge(
                    cnc_deps::NodeId(a as u32),
                    node,
                    EdgeKind::Contains,
                    "group".to_string(),
                );
                for &m in &members {
                    self.graph.add_edge(
                        node,
                        cnc_deps::NodeId(m as u32),
                        EdgeKind::Contains,
                        "member".to_string(),
                    );
                }
                let set: HashSet<usize> = members.iter().copied().collect();
                self.graph.edges.retain(|e| {
                    !(e.kind == EdgeKind::Contains
                        && e.from == cnc_deps::NodeId(a as u32)
                        && set.contains(&(e.to.0 as usize)))
                });
                let gi = self.groups.len();
                for &m in &members {
                    self.member_group.insert(m, gi);
                }
                self.groups.push(Group {
                    node: node.0 as usize,
                    members,
                    expanded: false,
                });
            }
        }
    }

    fn display_children(&self, node: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for e in &self.graph.edges {
            if e.kind != EdgeKind::Contains || e.from != cnc_deps::NodeId(node as u32) {
                continue;
            }
            let fi = e.to.0 as usize;
            let disp = self
                .member_group
                .get(&fi)
                .map(|&g| self.groups[g].node)
                .unwrap_or(fi);
            if seen.insert(disp) {
                out.push(disp);
            }
        }
        out
    }

    fn toggle_group(&mut self, node: usize) -> bool {
        if let Some(gi) = self.groups.iter().position(|g| g.node == node) {
            self.groups[gi].expanded = !self.groups[gi].expanded;
            true
        } else {
            false
        }
    }

    fn preview_panel_width(&self) -> usize {
        ((self.viewport.0 * 0.4) as usize).clamp(220, 560)
    }

    fn preview_panel_visible(&self) -> bool {
        self.preview.is_some() && !self.preview_collapsed
    }

    fn toggle_preview_panel(&mut self) {
        self.preview_collapsed = !self.preview_collapsed;
        self.fit_view();
    }

    /// Click hit-test: clicks inside a visible preview panel keep the
    /// current selection; when collapsed, the former panel area
    /// hit-tests nodes normally.
    fn click_hit(&self, sx: f32, sy: f32) -> Option<usize> {
        let panel = self.preview_panel_width() as f32;
        if self.preview_panel_visible() && sx > self.viewport.0 - panel {
            self.selected
        } else {
            self.hit_test(sx, sy)
        }
    }

    fn roots(&self) -> Vec<usize> {
        let archives: Vec<usize> = self
            .visible
            .iter()
            .copied()
            .filter(|&i| self.graph.nodes[i].kind == NodeKind::Archive)
            .collect();
        if !archives.is_empty() {
            archives
        } else if let Some(sel) = self.selected.filter(|s| self.visible.contains(s)) {
            vec![sel]
        } else {
            self.visible.iter().copied().take(1).collect()
        }
    }

    fn rebuild_view(&mut self) {
        self.visible.clear();
        let mut seen = HashSet::new();
        if self.focus {
            if let Some(sel) = self.selected {
                self.visible.push(sel);
                seen.insert(sel);
                if let Some(gi) = self.groups.iter().position(|g| g.node == sel) {
                    let g = &self.groups[gi];
                    if g.expanded {
                        for &m in g.members.iter().take(GROUP_EXPAND_CAP) {
                            if seen.insert(m) {
                                self.visible.push(m);
                            }
                        }
                    }
                } else if self
                    .graph
                    .nodes
                    .get(sel)
                    .map(|n| n.kind == NodeKind::Archive)
                    .unwrap_or(false)
                {
                    for c in self.display_children(sel) {
                        if seen.insert(c) {
                            self.visible.push(c);
                        }
                    }
                } else {
                    for (_e, far) in self.graph.neighbors(cnc_deps::NodeId(sel as u32)) {
                        let fi = far.id.0 as usize;
                        let disp = self
                            .member_group
                            .get(&fi)
                            .map(|&g| self.groups[g].node)
                            .unwrap_or(fi);
                        if seen.insert(disp) {
                            self.visible.push(disp);
                        }
                    }
                }
                self.visible.sort_unstable();
            } else {
                self.visible
                    .extend(0..self.graph.nodes.len().min(MAX_VIEW_NODES));
            }
        } else if self.graph.nodes.len() <= 400 && self.groups.is_empty() {
            self.visible.extend(0..self.graph.nodes.len());
        } else {
            let archives: Vec<usize> = self
                .graph
                .nodes
                .iter()
                .enumerate()
                .filter(|(_, n)| n.kind == NodeKind::Archive)
                .map(|(i, _)| i)
                .collect();
            for &a in &archives {
                if seen.insert(a) {
                    self.visible.push(a);
                }
            }
            'outer: for &a in &archives {
                for c in self.display_children(a) {
                    if self.visible.len() >= MAX_VIEW_NODES {
                        break 'outer;
                    }
                    if seen.insert(c) {
                        self.visible.push(c);
                    }
                }
            }
            self.visible.sort_unstable();
        }
        if self.focus {
            if let Some(sel) = self.selected {
                if let Some(g) = self.groups.iter().find(|g| g.node == sel) {
                    self.status = if g.expanded {
                        format!(
                            "group {}: showing {}/{} members (click to collapse, Esc closes)",
                            self.graph.nodes[sel].label,
                            g.members.len().min(GROUP_EXPAND_CAP),
                            g.members.len()
                        )
                    } else {
                        format!(
                            "group {}: {} members (click to expand)",
                            self.graph.nodes[sel].label,
                            g.members.len()
                        )
                    };
                } else {
                    let label = self.graph.nodes[sel].label.clone();
                    self.status = format!(
                        "focus: {label} ({} groups) - f unfocus, n next archive",
                        self.display_children(sel).len()
                    );
                }
            }
        } else {
            self.status = format!(
                "grouped overview: archives + categories ({} nodes) - click a KIND xN group to expand",
                self.visible.len()
            );
        }
        if let Some(s) = empty_graph_status(self.graph.nodes.len()) {
            self.status = s.to_string();
        }
        self.layout();
    }

    fn layout(&mut self) {
        match self.layout {
            LayoutKind::Layered => self.layout_layered(),
            LayoutKind::Spring => self.layout_spring(),
        }
        self.fit_view();
    }

    fn layout_layered(&mut self) {
        if self.visible.is_empty() {
            return;
        }
        let vis: HashSet<usize> = self.visible.iter().copied().collect();
        let mut depth = vec![usize::MAX; self.graph.nodes.len()];
        let mut q = VecDeque::new();
        for r in self.roots() {
            depth[r] = 0;
            q.push_back(r);
        }
        while let Some(id) = q.pop_front() {
            let d = depth[id];
            for (_e, far) in self.graph.neighbors(cnc_deps::NodeId(id as u32)) {
                let fi = far.id.0 as usize;
                if vis.contains(&fi) && depth[fi] == usize::MAX {
                    depth[fi] = d + 1;
                    q.push_back(fi);
                }
            }
        }
        let mut layers: Vec<Vec<usize>> = Vec::new();
        for &i in &self.visible {
            let d = if depth[i] == usize::MAX { 0 } else { depth[i] };
            if layers.len() <= d {
                layers.resize(d + 1, Vec::new());
            }
            layers[d].push(i);
        }
        // Wrap each layer into a grid of columns instead of one endless
        // vertical row; keeps the graph bounded and readable.
        let rows_cap = 12usize;
        let col_w = NODE_W + 36.0;
        let row_h = NODE_H + 9.0;
        let mut x0 = 0.0f32;
        for layer in layers {
            let n = layer.len();
            if n == 0 {
                continue;
            }
            let rows = rows_cap.min(n).max(1);
            let cols = n.div_ceil(rows);
            for (k, &i) in layer.iter().enumerate() {
                let col = k / rows;
                let row = k % rows;
                self.pos[i] = (x0 + col as f32 * col_w, row as f32 * row_h);
            }
            x0 += cols as f32 * col_w + 70.0;
        }
    }

    fn layout_spring(&mut self) {
        let n = self.visible.len();
        if n == 0 {
            return;
        }
        if spring_over_cap(n) {
            self.status = format!("spring layout capped at {MAX_SPRING_NODES} nodes (showing {n})");
            return;
        }
        // Deterministic seeded start.
        let mut seed = 0x1234_5678u32;
        for &i in &self.visible {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let a = (seed % 1000) as f32 / 1000.0;
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let b = (seed % 1000) as f32 / 1000.0;
            self.pos[i] = (a * 900.0 + 50.0, b * 700.0 + 50.0);
        }
        let visible_set: HashSet<usize> = self.visible.iter().copied().collect();
        let iterations = if n > 600 { 40 } else { 160 };
        let mut disp: Vec<(f32, f32)> = vec![(0.0, 0.0); self.graph.nodes.len()];
        for _ in 0..iterations {
            for &i in &self.visible {
                disp[i] = (0.0, 0.0);
            }
            // Repulsion (O(n^2), capped).
            for (ai, &a) in self.visible.iter().enumerate() {
                for &b in &self.visible[ai + 1..] {
                    let dx = self.pos[a].0 - self.pos[b].0;
                    let dy = self.pos[a].1 - self.pos[b].1;
                    let d2 = (dx * dx + dy * dy).max(1.0);
                    let f = 4000.0 / d2;
                    let d = d2.sqrt();
                    let fx = dx / d * f;
                    let fy = dy / d * f;
                    disp[a].0 += fx;
                    disp[a].1 += fy;
                    disp[b].0 -= fx;
                    disp[b].1 -= fy;
                }
            }
            // Attraction along visible edges.
            for e in &self.graph.edges {
                let a = e.from.0 as usize;
                let b = e.to.0 as usize;
                if !visible_set.contains(&a) || !visible_set.contains(&b) {
                    continue;
                }
                let dx = self.pos[b].0 - self.pos[a].0;
                let dy = self.pos[b].1 - self.pos[a].1;
                let d = (dx * dx + dy * dy).sqrt().max(1.0);
                let f = (d - 180.0) * 0.02;
                let fx = dx / d * f;
                let fy = dy / d * f;
                disp[a].0 += fx;
                disp[a].1 += fy;
                disp[b].0 -= fx;
                disp[b].1 -= fy;
            }
            for &i in &self.visible {
                self.pos[i].0 = (self.pos[i].0 + disp[i].0 * 0.1).clamp(0.0, 4000.0);
                self.pos[i].1 = (self.pos[i].1 + disp[i].1 * 0.1).clamp(0.0, 4000.0);
            }
        }
        // Separation pass: spring relaxation can leave node rects
        // overlapping; push pairs apart along the smaller penetration.
        let passes = if n > 600 { 4 } else { 24 };
        for _ in 0..passes {
            for (ai, &a) in self.visible.iter().enumerate() {
                for &b in &self.visible[ai + 1..] {
                    let dx = self.pos[b].0 - self.pos[a].0;
                    let dy = self.pos[b].1 - self.pos[a].1;
                    let ox = (NODE_W + 10.0) - dx.abs();
                    let oy = (NODE_H + 10.0) - dy.abs();
                    if ox > 0.0 && oy > 0.0 {
                        if ox < oy {
                            let push = ox * 0.5 * if dx >= 0.0 { 1.0 } else { -1.0 };
                            self.pos[a].0 -= push;
                            self.pos[b].0 += push;
                        } else {
                            let push = oy * 0.5 * if dy >= 0.0 { 1.0 } else { -1.0 };
                            self.pos[a].1 -= push;
                            self.pos[b].1 += push;
                        }
                    }
                }
            }
        }
    }

    fn fit_view(&mut self) {
        if self.visible.is_empty() {
            return;
        }
        let mut min = (f32::MAX, f32::MAX);
        let mut max = (f32::MIN, f32::MIN);
        for &i in &self.visible {
            min.0 = min.0.min(self.pos[i].0);
            min.1 = min.1.min(self.pos[i].1);
            max.0 = max.0.max(self.pos[i].0 + NODE_W);
            max.1 = max.1.max(self.pos[i].1 + NODE_H);
        }
        let (mut w, h) = self.viewport;
        if self.preview_panel_visible() {
            w = (w - self.preview_panel_width() as f32).max(240.0);
        }
        if legend_visible(self, self.viewport.0) {
            w = (w - 156.0).max(240.0);
        }
        let avail_w = (w - 80.0).max(1.0);
        let avail_h = (h - 140.0).max(1.0);
        let cw = max.0 - min.0 + 1.0;
        let ch = max.1 - min.1 + 1.0;
        let fit_zoom = (avail_w / cw).min(avail_h / ch).clamp(0.02, 1.6);
        let mut zoom = fit_zoom;
        // Focus neighbourhoods are tiny: refitting would zoom in far past
        // the overview zoom. Cap at previous zoom; centre the bbox when it
        // fits at the capped zoom, else centre on the selection (clamped
        // into the avail rect so neighbours stay clear of panels/footer).
        if self.focus {
            if let Some(sel) = self.selected {
                if self.visible.contains(&sel) {
                    zoom = zoom.min((self.zoom * 1.5).max(0.9));
                    if zoom < fit_zoom - 1e-6 {
                        let nw = NODE_W * zoom;
                        let nh = NODE_H * zoom;
                        let mut pan = (
                            w * 0.5 - (self.pos[sel].0 + NODE_W * 0.5) * zoom,
                            80.0 + avail_h * 0.5 - (self.pos[sel].1 + NODE_H * 0.5) * zoom,
                        );
                        let sx = self.pos[sel].0 * zoom + pan.0;
                        if nw <= w - 16.0 {
                            pan.0 += sx.clamp(8.0, (w - 8.0 - nw).max(8.0)) - sx;
                        }
                        let sy = self.pos[sel].1 * zoom + pan.1;
                        if nh <= h - 116.0 {
                            pan.1 += sy.clamp(64.0, (h - 52.0 - nh).max(64.0)) - sy;
                        }
                        self.zoom = zoom;
                        self.pan = pan;
                        return;
                    }
                }
            }
        }
        self.zoom = zoom;
        self.pan = (
            40.0 + (avail_w - cw * zoom) * 0.5 - min.0 * zoom,
            80.0 + (avail_h - ch * zoom) * 0.5 - min.1 * zoom,
        );
    }

    fn screen_pos(&self, i: usize) -> (f32, f32) {
        (
            self.pos[i].0 * self.zoom + self.pan.0,
            self.pos[i].1 * self.zoom + self.pan.1,
        )
    }

    fn hit_test(&self, sx: f32, sy: f32) -> Option<usize> {
        for &i in self.visible.iter().rev() {
            let (x, y) = self.screen_pos(i);
            let w = NODE_W * self.zoom;
            let h = NODE_H * self.zoom;
            if sx >= x && sx <= x + w && sy >= y && sy <= y + h {
                return Some(i);
            }
        }
        None
    }

    fn kind_matches(&self, i: usize) -> bool {
        self.kind_filter
            .map(|k| self.graph.nodes[i].kind == k)
            .unwrap_or(true)
    }

    /// Single Esc handling site (DEP-07): clear search, then preview,
    /// then log panel; only when nothing is left to clear, quit.
    /// Returns true when the caller should quit.
    fn handle_escape(&mut self) -> bool {
        if self.searching {
            self.searching = false;
            self.query.clear();
            false
        } else if self.preview.is_some() {
            self.preview = None;
            self.log.info("preview cleared (Esc)");
            false
        } else if self.log.visible {
            self.log.visible = false;
            false
        } else {
            true
        }
    }

    fn search_next(&mut self) {
        if self.query.is_empty() {
            return;
        }
        let q = self.query.to_ascii_lowercase();
        let matches = Vec::from_iter(
            (0..self.graph.nodes.len())
                .filter(|i| self.graph.nodes[*i].label.to_ascii_lowercase().contains(&q)),
        );
        if matches.is_empty() {
            self.status = format!("no match for '{}'", self.query);
            self.log.info(self.status.clone());
            return;
        }
        let start = self.selected.map(|s| s + 1).unwrap_or(0);
        let hit = (0..self.graph.nodes.len())
            .map(|k| (start + k) % self.graph.nodes.len())
            .find(|i| matches.contains(i))
            .unwrap();
        let k = matches.iter().position(|m| *m == hit).unwrap() + 1;
        if self.groups.iter().any(|g| g.node == hit) {
            self.toggle_group(hit);
        }
        self.set_selection(Some(hit));
        self.rebuild_view();
        let (x, y) = self.screen_pos(hit);
        self.pan.0 -= x - 400.0;
        self.pan.1 -= y - 300.0;
        self.status = format!("{k}/{} matches", matches.len());
        self.log
            .info(format!("search hit: {}", self.graph.nodes[hit].label));
    }
}
fn node_color(kind: NodeKind) -> u32 {
    match kind {
        NodeKind::Archive => 0x0089_7BFF,
        NodeKind::Entry => 0x007E_889C,
        NodeKind::IniSection => 0x009C_8CFF,
        NodeKind::IniKey => 0x00B0_7CFF,
        NodeKind::Image => 0x00_2E_CC_71,
        NodeKind::Shape => 0x005D_ADE2,
        NodeKind::Audio => 0x00_FF_B8_6C,
        NodeKind::Video => 0x00_E0_6C_CC,
        NodeKind::Palette => 0x00_FF_E0_6C,
        NodeKind::Other => 0x00_88_88_88,
    }
}

fn edge_color(kind: EdgeKind) -> u32 {
    match kind {
        EdgeKind::Contains => 0x009A_9AB8,
        EdgeKind::References => 0x008A_8AA0,
        EdgeKind::Palette => 0x00_FF_E0_6C,
        EdgeKind::Audio => 0x00_FF_B8_6C,
        EdgeKind::Video => 0x00_E0_6C_CC,
        EdgeKind::Remap => 0x00_66_DD_88,
    }
}

fn edge_name(kind: EdgeKind) -> &'static str {
    match kind {
        EdgeKind::Contains => "contains",
        EdgeKind::References => "references",
        EdgeKind::Palette => "palette",
        EdgeKind::Audio => "audio",
        EdgeKind::Video => "video",
        EdgeKind::Remap => "remap",
    }
}

const NODE_KINDS: [NodeKind; 10] = [
    NodeKind::Archive,
    NodeKind::Entry,
    NodeKind::IniSection,
    NodeKind::IniKey,
    NodeKind::Image,
    NodeKind::Shape,
    NodeKind::Audio,
    NodeKind::Video,
    NodeKind::Palette,
    NodeKind::Other,
];

const EDGE_KINDS: [EdgeKind; 6] = [
    EdgeKind::Contains,
    EdgeKind::References,
    EdgeKind::Palette,
    EdgeKind::Audio,
    EdgeKind::Video,
    EdgeKind::Remap,
];

/// Background colour (`Canvas::new` fill), for contrast checks.
const BG_COLOR: u32 = 0x0010_1018;

fn srgb_luminance(c: u32) -> f64 {
    let lin = |v: u32| {
        let s = v as f64 / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin((c >> 16) & 0xFF) + 0.7152 * lin((c >> 8) & 0xFF) + 0.0722 * lin(c & 0xFF)
}

/// WCAG contrast ratio between two colours (1.0..=21.0).
fn contrast_ratio(a: u32, b: u32) -> f64 {
    let (la, lb) = (srgb_luminance(a), srgb_luminance(b));
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Black or white, whichever contrasts more against `bg`.
fn label_color_for(bg: u32) -> u32 {
    if contrast_ratio(0x0000_0000, bg) >= contrast_ratio(0x00FF_FFFF, bg) {
        0x0000_0000
    } else {
        0x00FF_FFFF
    }
}

/// Blend a node colour 70% toward the background (kind-filtered-out nodes).
fn dimmed_color(c: u32) -> u32 {
    let mix = |f: u32, b: u32| (f * 30 + b * 70) / 100;
    (mix((c >> 16) & 0xFF, (BG_COLOR >> 16) & 0xFF) << 16)
        | (mix((c >> 8) & 0xFF, (BG_COLOR >> 8) & 0xFF) << 8)
        | mix(c & 0xFF, BG_COLOR & 0xFF)
}

/// Dash pattern per edge kind: is step `step` along the line drawn?
/// Non-colour encoding so edge kinds stay separable without colour.
fn edge_on(kind: EdgeKind, step: usize) -> bool {
    match kind {
        EdgeKind::Contains => true,
        EdgeKind::References => step % 10 < 6,
        EdgeKind::Palette => step % 6 < 3,
        EdgeKind::Audio => step % 12 < 7 || step % 12 == 9,
        EdgeKind::Video => step % 8 < 4,
        EdgeKind::Remap => step % 14 < 10,
    }
}

fn cycle_edge_filter(cur: Option<EdgeKind>, reverse: bool) -> Option<EdgeKind> {
    let idx = cur.map(|k| {
        EDGE_KINDS
            .iter()
            .position(|&e| e == k)
            .unwrap_or(usize::MAX)
    });
    match (idx, reverse) {
        (None, false) => Some(EDGE_KINDS[0]),
        (None, true) => Some(EDGE_KINDS[EDGE_KINDS.len() - 1]),
        (Some(i), false) => {
            if i + 1 >= EDGE_KINDS.len() {
                None
            } else {
                Some(EDGE_KINDS[i + 1])
            }
        }
        (Some(i), true) => {
            if i == 0 {
                None
            } else {
                Some(EDGE_KINDS[i - 1])
            }
        }
    }
}

fn cycle_kind_filter(cur: Option<NodeKind>) -> Option<NodeKind> {
    match cur {
        None => Some(NODE_KINDS[0]),
        Some(k) => {
            let i = NODE_KINDS
                .iter()
                .position(|&n| n == k)
                .unwrap_or(usize::MAX);
            if i == usize::MAX || i + 1 >= NODE_KINDS.len() {
                None
            } else {
                Some(NODE_KINDS[i + 1])
            }
        }
    }
}

fn kind_filter_name(k: Option<NodeKind>) -> &'static str {
    match k {
        None => "all",
        Some(NodeKind::Archive) => "Archive",
        Some(NodeKind::Entry) => "Entry",
        Some(NodeKind::IniSection) => "IniSection",
        Some(NodeKind::IniKey) => "IniKey",
        Some(NodeKind::Image) => "Image",
        Some(NodeKind::Shape) => "Shape",
        Some(NodeKind::Audio) => "Audio",
        Some(NodeKind::Video) => "Video",
        Some(NodeKind::Palette) => "Palette",
        Some(NodeKind::Other) => "Other",
    }
}

/// Normalise a letter key for binding match (DEP-08): case-insensitive.
/// Exception: uppercase `K` is matched before normalisation (Shift+K =
/// reverse edge-filter cycle), so it never reaches this helper.
fn normalize_key(c: char) -> char {
    c.to_ascii_lowercase()
}

struct Canvas {
    w: usize,
    h: usize,
    buf: Vec<u32>,
}

impl Canvas {
    fn new(w: usize, h: usize) -> Self {
        Canvas {
            w,
            h,
            buf: vec![0x00_10_10_18; w * h],
        }
    }

    fn px(&mut self, x: i64, y: i64, c: u32) {
        if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h {
            self.buf[y as usize * self.w + x as usize] = c;
        }
    }

    fn rect(&mut self, x: i64, y: i64, w: i64, h: i64, c: u32) {
        for yy in y..y + h {
            for xx in x..x + w {
                self.px(xx, yy, c);
            }
        }
    }

    fn outline(&mut self, x: i64, y: i64, w: i64, h: i64, c: u32) {
        for xx in x..x + w {
            self.px(xx, y, c);
            self.px(xx, y + h - 1, c);
        }
        for yy in y..y + h {
            self.px(x, yy, c);
            self.px(x + w - 1, yy, c);
        }
    }

    fn line(&mut self, x0: i64, y0: i64, x1: i64, y1: i64, c: u32) {
        let dx = (x1 - x0).abs();
        let dy = -(y1 - y0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        let (mut x, mut y) = (x0, y0);
        loop {
            self.px(x, y, c);
            if x == x1 && y == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
        }
    }

    fn line_dashed(&mut self, x0: i64, y0: i64, x1: i64, y1: i64, c: u32, kind: EdgeKind) {
        let dx = (x1 - x0).abs();
        let dy = -(y1 - y0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        let (mut x, mut y) = (x0, y0);
        let mut step = 0usize;
        loop {
            if edge_on(kind, step) {
                self.px(x, y, c);
            }
            if x == x1 && y == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
            step += 1;
        }
    }

    fn text(&mut self, x: i64, y: i64, s: &str, c: u32) {
        let mut cx = x;
        for ch in s.chars().map(|c| match c {
            '\u{2014}' | '\u{2013}' => '-',
            '\u{2026}' => '.',
            c if c.is_ascii() => c,
            _ => '?',
        }) {
            let g = cnc_imaging::font::glyph(ch as u8);
            for (row, bits) in g.iter().enumerate() {
                for col in 0..8 {
                    if bits & (1 << col) != 0 {
                        self.px(cx + col as i64, y + row as i64, c);
                    }
                }
            }
            cx += 8;
        }
    }
}

fn fit_into(iw: usize, ih: usize, aw: i64, ah: i64) -> (i64, i64, i64, i64) {
    if iw == 0 || ih == 0 || aw <= 0 || ah <= 0 {
        return (0, 0, 1, 1);
    }
    let scale = (aw as f64 / iw as f64).min(ah as f64 / ih as f64);
    let dw = ((iw as f64 * scale) as i64).max(1);
    let dh = ((ih as f64 * scale) as i64).max(1);
    (dw, dh, (aw - dw) / 2, (ah - dh) / 2)
}

fn wrap_text(s: &str, cols: usize) -> Vec<String> {
    let cols = cols.max(8);
    let mut out = Vec::new();
    let mut line = String::new();
    for word in s.split_whitespace() {
        if line.is_empty() {
            line.push_str(word);
        } else if line.chars().count() + 1 + word.chars().count() <= cols {
            line.push(' ');
            line.push_str(word);
        } else {
            out.push(std::mem::take(&mut line));
            line.push_str(word);
        }
        while line.chars().count() > cols {
            let mut cut = String::new();
            for c in line.chars().take(cols) {
                cut.push(c);
            }
            out.push(cut);
            line = line.chars().skip(cols).collect();
        }
    }
    if !line.is_empty() {
        out.push(line);
    }
    out
}

impl Canvas {
    // Internal rendering helper: grouping the rect/coordinate args into a
    // struct would churn every call site for no behavior gain.
    #[allow(clippy::too_many_arguments)]
    fn blit_image(
        &mut self,
        rgba: &[u8],
        iw: usize,
        ih: usize,
        dx: i64,
        dy: i64,
        dw: i64,
        dh: i64,
    ) {
        if iw == 0 || ih == 0 || dw <= 0 || dh <= 0 {
            return;
        }
        for yy in 0..dh {
            let sy = ((yy * ih as i64) / dh) as usize;
            for xx in 0..dw {
                let sx = ((xx * iw as i64) / dw) as usize;
                let o = (sy * iw + sx) * 4;
                if o + 3 >= rgba.len() {
                    continue;
                }
                let (r, g, b, a) = (
                    rgba[o] as u32,
                    rgba[o + 1] as u32,
                    rgba[o + 2] as u32,
                    rgba[o + 3] as u32,
                );
                let bg = if (((dx + xx) / 8 + (dy + yy) / 8) & 1) == 0 {
                    0x00_20_20_28
                } else {
                    0x00_2A_2A_34
                };
                let c = if a == 0 {
                    bg
                } else if a == 255 {
                    (r << 16) | (g << 8) | b
                } else {
                    let br = (bg >> 16) & 0xFF;
                    let bgc = (bg >> 8) & 0xFF;
                    let bb = bg & 0xFF;
                    let mix = |f: u32, b0: u32| ((f * a + b0 * (255 - a)) / 255) & 0xFF;
                    (mix(r, br) << 16) | (mix(g, bgc) << 8) | mix(b, bb)
                };
                self.px(dx + xx, dy + yy, c);
            }
        }
    }

    fn waveform(&mut self, samples: &[i16], dx: i64, dy: i64, dw: i64, dh: i64, color: u32) {
        if samples.is_empty() || dw <= 0 || dh <= 0 {
            return;
        }
        let step = (samples.len() as f64 / dw as f64).max(1.0);
        let mid = dy + dh / 2;
        for xx in 0..dw {
            let start = (xx as f64 * step) as usize;
            let end = (((xx + 1) as f64 * step) as usize)
                .min(samples.len())
                .max(start + 1);
            let mut lo = i32::MAX;
            let mut hi = i32::MIN;
            for &s in &samples[start..end.min(samples.len())] {
                lo = lo.min(s as i32);
                hi = hi.max(s as i32);
            }
            if lo == i32::MAX {
                continue;
            }
            let y1 = mid - (hi as i64 * (dh / 2)) / 32768;
            let y2 = mid - (lo as i64 * (dh / 2)) / 32768;
            self.line(dx + xx, y1, dx + xx, y2.max(y1 + 1), color);
        }
    }
}

static EXPORT_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Unique PNG export filename: epoch milliseconds plus a monotonic
/// counter, so repeated exports never overwrite earlier stills.
fn unique_export_name(epoch_millis: u128, counter: u64) -> String {
    format!("cncdepview_preview_{epoch_millis}_{counter}.png")
}
fn export_preview(v: &mut View) {
    let epoch_millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let counter = EXPORT_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path = unique_export_name(epoch_millis, counter);
    let res: Result<(), String> = match v.preview.as_ref() {
        Some(p) => match &p.media {
            Media::Image(img) => img
                .save(std::path::Path::new(&path))
                .map_err(|e| e.to_string()),
            Media::Anim {
                width,
                height,
                frames,
                frame,
                ..
            } => {
                if frames.is_empty() {
                    Err("no frames".into())
                } else {
                    let pal = p
                        .palette_for(*frame)
                        .unwrap_or_else(cnc_imaging::grayscale_palette);
                    let f = &frames[*frame % frames.len()];
                    cnc_imaging::Image::from_indices(*width, *height, f, &pal, None)
                        .save(std::path::Path::new(&path))
                        .map_err(|e| e.to_string())
                }
            }
            Media::Palette(pal) => {
                let mut rgba = Vec::with_capacity(256 * 4);
                for i in 0..256 {
                    rgba.push(pal[i * 3]);
                    rgba.push(pal[i * 3 + 1]);
                    rgba.push(pal[i * 3 + 2]);
                    rgba.push(255);
                }
                cnc_imaging::Image::from_rgba(256, 1, rgba)
                    .map_err(|e| format!("{e:?}"))
                    .and_then(|img| {
                        img.save(std::path::Path::new(&path))
                            .map_err(|e| e.to_string())
                    })
            }
            _ => Err("selected node has no still image to export".into()),
        },
        None => Err("nothing selected".into()),
    };
    v.status = match res {
        Ok(()) => format!("wrote {path}"),
        Err(e) => format!("export failed: {e}"),
    };
}

fn fmt_clock(d: std::time::Duration) -> String {
    let secs = d.as_secs_f64();
    let m = (secs / 60.0) as u64;
    let s = secs - (m as f64) * 60.0;
    format!("{m}:{s:04.1}")
}

fn draw_preview(canvas: &mut Canvas, v: &View) {
    if !v.preview_panel_visible() {
        return;
    }
    let Some(p) = &v.preview else { return };
    let pw = v.preview_panel_width();
    let x0 = canvas.w.saturating_sub(pw);
    canvas.rect(x0 as i64, 0, pw as i64, canvas.h as i64, 0x00_14_14_1C);
    canvas.outline(x0 as i64, 0, pw as i64, canvas.h as i64, 0x00_33_33_46);
    let cols = (pw.saturating_sub(16)) / 8;
    let mut y = 8i64;
    canvas.text(
        x0 as i64 + 8,
        y,
        &truncate_chars(&p.title, cols),
        0x00_FF_FF_FF,
    );
    y += 14;
    for line in &p.meta {
        for chunk in wrap_text(line, cols) {
            if y > canvas.h as i64 - 50 {
                break;
            }
            canvas.text(x0 as i64 + 8, y, &chunk, 0x00_AA_AA_C6);
            y += 10;
        }
    }
    let ax = x0 as i64 + 8;
    let ay = y + 6;
    let aw = pw as i64 - 16;
    let ah = canvas.h as i64 - ay - 26;
    if aw <= 8 || ah <= 8 {
        return;
    }
    canvas.outline(ax, ay, aw, ah, 0x00_2E_2E_40);
    match &p.media {
        Media::Image(img) => {
            let (dw, dh, ox, oy) =
                fit_into(img.width as usize, img.height as usize, aw - 4, ah - 4);
            canvas.blit_image(
                &img.rgba,
                img.width as usize,
                img.height as usize,
                ax + 2 + ox,
                ay + 2 + oy,
                dw,
                dh,
            );
        }
        Media::Anim {
            width,
            height,
            frames,
            frame,
            fps,
            playing,
            audio,
            ..
        } => {
            if !frames.is_empty() {
                let reserve = if audio.is_some() { 44 } else { 22 };
                let pal = p
                    .palette_for(*frame)
                    .unwrap_or_else(cnc_imaging::grayscale_palette);
                let img = cnc_imaging::Image::from_indices(
                    *width,
                    *height,
                    &frames[*frame % frames.len()],
                    &pal,
                    None,
                );
                let (dw, dh, ox, oy) =
                    fit_into(*width as usize, *height as usize, aw - 4, ah - reserve);
                canvas.blit_image(
                    &img.rgba,
                    img.width as usize,
                    img.height as usize,
                    ax + 2 + ox,
                    ay + 2 + oy,
                    dw,
                    dh,
                );
                let line = format!(
                    "frame {}/{}  {:.1} fps  {}",
                    *frame + 1,
                    frames.len(),
                    fps,
                    if *playing {
                        "playing (p pause)"
                    } else {
                        "paused (p play)"
                    }
                );
                canvas.text(ax + 2, ay + ah - 18, &line, 0x00_CC_CC_DD);
                if let Some(track) = audio {
                    let (pos, dur) = (track.position(Instant::now()), track.duration());
                    let frac = if dur.is_zero() {
                        0.0
                    } else {
                        (pos.as_secs_f64() / dur.as_secs_f64()).clamp(0.0, 1.0)
                    };
                    let bar_y = ay + ah - 30;
                    canvas.rect(ax + 2, bar_y, aw - 4, 2, 0x00_33_33_46);
                    canvas.rect(
                        ax + 2,
                        bar_y,
                        ((aw - 4) as f64 * frac) as i64,
                        2,
                        0x00_FF_E0_6C,
                    );
                    let tline = format!("audio {} / {}", fmt_clock(pos), fmt_clock(dur));
                    canvas.text(ax + 2, ay + ah - 42, &tline, 0x00_99_CC_BB);
                }
            }
        }
        Media::Audio(track) => {
            let wave_y = ay + 8;
            let wave_h = (ah - 34).max(10);
            canvas.waveform(
                &track.samples,
                ax + 4,
                wave_y,
                aw - 8,
                wave_h,
                0x00_66_DD_88,
            );
            let now = Instant::now();
            let pos = track.position(now);
            let dur = track.duration();
            let frac = if dur.is_zero() {
                0.0
            } else {
                (pos.as_secs_f64() / dur.as_secs_f64()).clamp(0.0, 1.0)
            };
            let px = ax + 4 + ((aw - 8) as f64 * frac) as i64;
            canvas.rect(px, wave_y, 2, wave_h, 0x00_FF_E0_6C);
            let line = format!(
                "{} / {}  {}  {} Hz  {} ch",
                fmt_clock(pos),
                fmt_clock(dur),
                if track.playing {
                    "playing (p pause)"
                } else {
                    "paused (p play)"
                },
                track.sample_rate,
                track.channels
            );
            canvas.text(ax + 4, ay + ah - 16, &line, 0x00_CC_DD_CC);
        }
        Media::Palette(pal) => {
            let cell = ((aw - 8) / 16).min((ah - 8) / 16).clamp(2, 16);
            for i in 0..256usize {
                let cx = ax + 4 + (i as i64 % 16) * cell;
                let cy = ay + 4 + (i as i64 / 16) * cell;
                let c = ((pal[i * 3] as u32) << 16)
                    | ((pal[i * 3 + 1] as u32) << 8)
                    | pal[i * 3 + 2] as u32;
                canvas.rect(cx, cy, cell - 1, cell - 1, c);
            }
        }
        Media::Archive { entries } => {
            canvas.text(
                ax + 6,
                ay + 6,
                &format!("MIX archive: {entries} entries"),
                0x00_CC_CC_DD,
            );
            canvas.text(
                ax + 6,
                ay + 20,
                "click an entry node to preview it",
                0x00_88_88_AA,
            );
        }
        Media::Text { lines } => {
            if lines.is_empty() {
                canvas.text(
                    ax + 6,
                    ay + 6,
                    "no visual media (metadata above)",
                    0x00_AA_AA_CC,
                );
            } else {
                let max_lines = ((ah - 8) / 10).max(1) as usize;
                let cols = (aw / 8).max(8) as usize;
                let mut yy = ay + 4;
                for line in lines.iter().take(max_lines) {
                    let text = truncate_chars(line, cols);
                    canvas.text(ax + 4, yy, &text, 0x00_CC_DD_CC);
                    yy += 10;
                }
            }
        }
        Media::Error(e) => {
            let mut yy = ay + 6;
            for chunk in wrap_text(e, (aw / 8).max(8) as usize).into_iter().take(8) {
                canvas.text(ax + 6, yy, &chunk, 0x00_FF_88_88);
                yy += 10;
            }
        }
    }
}

fn draw_log(canvas: &mut Canvas, v: &View) {
    if !v.log.visible {
        return;
    }
    let area_w = if v.preview_panel_visible() {
        v.preview_panel_width()
    } else {
        canvas.w
    };
    let h = (canvas.h / 3).clamp(150, 360) as i64;
    let y0 = canvas.h.saturating_sub(h as usize) as i64;
    canvas.rect(0, y0, area_w as i64, h, 0x00_0C_0C_12);
    canvas.outline(0, y0, area_w as i64, h, 0x00_33_33_44);
    canvas.text(
        8,
        y0 + 6,
        "LOG  l: close  --debug for verbose  file: cncdepview.log",
        0x00_FF_E0_6C,
    );
    let max_lines = ((h - 24) / 10).max(1) as usize;
    let show = &v.log.lines[..];
    let start = show.len().saturating_sub(max_lines);
    for (n, line) in show[start..].iter().enumerate() {
        let color = match line.level {
            Level::Debug => 0x00_77_77_88,
            Level::Info => 0x00_AA_AA_CC,
            Level::Warn => 0x00_FF_E0_6C,
            Level::Error => 0x00_FF_6C_6C,
        };
        let text = truncate_chars(&line.text, (area_w.saturating_sub(16) / 8).max(1));
        canvas.text(8, y0 + 20 + n as i64 * 10, &text, color);
    }
}

fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    if max <= 3 {
        return s.chars().take(max).collect();
    }
    let mut out: String = s.chars().take(max - 3).collect();
    out.push_str("...");
    out
}

/// Legend is drawn only when the window is wide enough that the fixed
/// 140px panel stays proportional; narrower windows hide it (toggle `h`
/// still flips the preference, applied again once wide enough).
fn legend_visible(v: &View, full_w: f32) -> bool {
    v.show_legend && !v.graph.nodes.is_empty() && full_w >= 640.0
}

fn draw_legend(canvas: &mut Canvas, v: &View) {
    if !legend_visible(v, canvas.w as f32) {
        return;
    }
    let pw = 140i64;
    let ph = 216i64;
    if pw + 24 > canvas.w as i64 || ph + 24 > canvas.h as i64 {
        return;
    }
    let preview_w = if v.preview_panel_visible() {
        v.preview_panel_width() as i64
    } else {
        0
    };
    let x0 = canvas.w as i64 - preview_w - pw - 8;
    let y0 = 8i64;
    canvas.rect(x0, y0, pw, ph, 0x00_14_14_1C);
    canvas.outline(x0, y0, pw, ph, 0x00_33_33_46);
    canvas.text(x0 + 8, y0 + 6, "legend (h)", 0x00_FF_E0_6C);
    let mut y = y0 + 22;
    for kind in NODE_KINDS {
        canvas.rect(x0 + 8, y + 1, 12, 8, node_color(kind));
        canvas.text(x0 + 24, y, &format!("{kind:?}"), 0x00_CC_CC_DD);
        y += 11;
    }
    y += 4;
    for kind in EDGE_KINDS {
        canvas.line_dashed(x0 + 8, y + 4, x0 + 20, y + 4, edge_color(kind), kind);
        canvas.text(x0 + 24, y, edge_name(kind), 0x00_CC_CC_DD);
        y += 11;
    }
}
fn draw_tooltip(canvas: &mut Canvas, v: &View) {
    let Some(i) = v.hovered else { return };
    let Some(n) = v.graph.nodes.get(i) else {
        return;
    };
    let mut lines: Vec<String> = vec![format!("{:?}  {}", n.kind, n.label)];
    if !n.detail.is_empty() {
        lines.extend(wrap_text(&n.detail, 48).into_iter().take(2));
    }
    let max_chars = ((canvas.w.saturating_sub(24)) / 8).max(8);
    let lines: Vec<String> = lines.iter().map(|l| truncate_chars(l, max_chars)).collect();
    let text_w = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0) as i64 * 8;
    let bw = text_w + 16;
    let bh = 12 + lines.len() as i64 * 10;
    let (x, y) = v.screen_pos(i);
    let ww = (NODE_W * v.zoom) as i64;
    let hh = (NODE_H * v.zoom) as i64;
    let mut bx = x as i64 + ww + 6;
    let mut by = y as i64 + hh + 4;
    if bx + bw > canvas.w as i64 {
        bx = (x as i64 - bw - 6).max(4);
    }
    if by + bh > canvas.h as i64 {
        by = (y as i64 - bh - 4).max(4);
    }
    canvas.rect(bx, by, bw, bh, 0x00_14_14_1C);
    canvas.outline(bx, by, bw, bh, 0x00_77_77_99);
    for (k, line) in lines.iter().enumerate() {
        let c = if k == 0 { 0x00FF_FFFF } else { 0x00_CC_CC_DD };
        canvas.text(bx + 8, by + 6 + k as i64 * 10, line, c);
    }
}

fn draw_view(canvas: &mut Canvas, v: &View) {
    let visible: HashSet<usize> = v.visible.iter().copied().collect();
    // Edges first.
    for e in &v.graph.edges {
        if let Some(f) = v.filter {
            if e.kind != f {
                continue;
            }
        }
        let a = e.from.0 as usize;
        let b = e.to.0 as usize;
        if !visible.contains(&a) || !visible.contains(&b) {
            continue;
        }
        if !v.kind_matches(a) || !v.kind_matches(b) {
            continue;
        }
        let (x0, y0) = v.screen_pos(a);
        let (x1, y1) = v.screen_pos(b);
        canvas.line_dashed(
            (x0 + NODE_W * v.zoom * 0.5) as i64,
            (y0 + NODE_H * v.zoom * 0.5) as i64,
            (x1 + NODE_W * v.zoom * 0.5) as i64,
            (y1 + NODE_H * v.zoom * 0.5) as i64,
            edge_color(e.kind),
            e.kind,
        );
    }
    // Nodes.
    for &i in &v.visible {
        let (x, y) = v.screen_pos(i);
        let ww = (NODE_W * v.zoom) as i64;
        let hh = (NODE_H * v.zoom) as i64;
        if ww < 1 || hh < 1 {
            continue;
        }
        let base = node_color(v.graph.nodes[i].kind);
        let dimmed = !v.kind_matches(i);
        canvas.rect(
            x as i64,
            y as i64,
            ww,
            hh,
            if dimmed { dimmed_color(base) } else { base },
        );
        if v.selected == Some(i) {
            canvas.outline(x as i64 - 1, y as i64 - 1, ww + 2, hh + 2, 0x00_FF_FF_FF);
        }
        let show_label = !dimmed
            && ((v.zoom > 0.35 && v.graph.nodes[i].kind == NodeKind::Archive)
                || (v.selected == Some(i) || v.hovered == Some(i))
                || (v.zoom > 0.5 && v.visible.len() <= 600));
        if show_label {
            let max_chars = (((ww - 4).max(0)) / 8) as usize;
            let full = &v.graph.nodes[i].label;
            let highlighted = v.selected == Some(i) || v.hovered == Some(i);
            // Ellipsis below ~10 chars is noise; skip label unless highlighted.
            if highlighted || full.chars().count() <= max_chars || max_chars >= 10 {
                let label = truncate_chars(full, max_chars.min(32));
                canvas.text(x as i64 + 2, y as i64 + 2, &label, label_color_for(base));
            }
        }
    }
    // Header / help.
    let stats = v.graph.stats();
    let filter = v.filter.map(edge_name).unwrap_or("all");
    let header = format!(
        "{} nodes / {} edges   filter: {filter}   kind: {}   layout: {}   {}",
        stats.nodes,
        stats.edges,
        kind_filter_name(v.kind_filter),
        if v.layout == LayoutKind::Layered {
            "layered"
        } else {
            "spring"
        },
        v.status
    );
    let reserved_r = (if v.preview_panel_visible() {
        v.preview_panel_width() as i64
    } else {
        0
    }) + (if legend_visible(v, canvas.w as f32) {
        156
    } else {
        0
    });
    let header_cols = (((canvas.w as i64 - reserved_r - 16).max(8)) / 8) as usize;
    canvas.text(8, 8, &truncate_chars(&header, header_cols), 0x00_CC_CC_DD);
    if let Some(sel) = v.selected {
        let n = &v.graph.nodes[sel];
        let line = truncate_chars(&format!("{:?}  {}", n.kind, n.label), header_cols);
        canvas.text(8, 24, &line, 0x00_FF_FF_FF);
        let cols = header_cols.clamp(8, 160);
        for (k, dl) in wrap_text(&n.detail, cols).into_iter().take(2).enumerate() {
            canvas.text(8, 40 + k as i64 * 12, &dl, 0x00_99_99_AA);
        }
    }
    let foot_reserved = if v.preview_panel_visible() {
        v.preview_panel_width()
    } else {
        0
    };
    let foot_cols = ((canvas.w.saturating_sub(16 + foot_reserved)) / 8).max(8);
    let (foot_a, foot_b) = if foot_cols < 80 {
        (
            "q quit  arrows/WASD pan  +/- zoom  click select  t layered  g spring  f focus",
            "n next-arch  p play  x export  k/K edge  j kind  / search  r reset  l log  h legend  v preview  Esc clear/quit",
        )
    } else {
        (
            "q quit  arrows/WASD pan  +/- zoom  drag pan  wheel zoom  click select  t layered  g spring  f focus  n next-arch  p play",
            "x export  k/K edge-filter  j kind-filter  / search (Enter next, Bksp del, Esc cancel)  r reset  l log  h legend  v preview  Esc clear/quit",
        )
    };
    let mut foot_lines = wrap_text(foot_a, foot_cols);
    foot_lines.extend(wrap_text(foot_b, foot_cols));
    let foot_skip = foot_lines.len().saturating_sub(4);
    let foot_lines: Vec<String> = foot_lines.into_iter().skip(foot_skip).collect();
    if v.searching {
        let q = truncate_chars(&format!("search: {}", v.query), foot_cols);
        canvas.text(
            8,
            canvas.h as i64 - 20 - foot_lines.len() as i64 * 16,
            &q,
            0x00_FF_E0_6C,
        );
    }
    let foot_n = foot_lines.len() as i64;
    for (k, line) in foot_lines.iter().enumerate() {
        canvas.text(
            8,
            canvas.h as i64 - 20 - (foot_n - 1 - k as i64) * 16,
            line,
            0x00_77_77_88,
        );
    }
    draw_legend(canvas, v);
    draw_preview(canvas, v);
    draw_log(canvas, v);
    draw_tooltip(canvas, v);
}

struct App {
    view: Option<View>,
    window: Option<Arc<Window>>,
    surface: Option<softbuffer::Surface<Arc<Window>, Arc<Window>>>,
    cursor: (f32, f32),
    debug: bool,
    logfile: Option<String>,
    show_logs: bool,
    last_audio_log: Option<Instant>,
}

impl App {
    fn redraw(&mut self) {
        let Some(window) = self.window.clone() else {
            return;
        };
        let Some(surface) = self.surface.as_mut() else {
            return;
        };
        let size = window.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        let (w, h) = (size.width as usize, size.height as usize);
        let Some(v) = self.view.as_mut() else { return };
        v.viewport = (w as f32, h as f32);
        let mut canvas = Canvas::new(w, h);

        draw_view(&mut canvas, v);

        // Blit.
        if surface
            .resize(
                NonZeroU32::new(w as u32).unwrap(),
                NonZeroU32::new(h as u32).unwrap(),
            )
            .is_err()
        {
            return;
        }
        if let Ok(mut buffer) = surface.buffer_mut() {
            let n = buffer.len().min(canvas.buf.len());
            buffer[..n].copy_from_slice(&canvas.buf[..n]);
            let _ = buffer.present();
        }
    }

    /// Returns true when the caller should quit (`q`, or Esc with
    /// nothing left to clear). Single Esc site: `View::handle_escape`.
    fn handle_key(&mut self, key: &Key, state: ElementState) -> bool {
        if state != ElementState::Pressed {
            return false;
        }
        let Some(v) = self.view.as_mut() else {
            return false;
        };
        if v.searching {
            match key {
                Key::Character(s) => {
                    for c in s.chars() {
                        if !c.is_control() {
                            v.query.push(c);
                        }
                    }
                }
                Key::Named(NamedKey::Backspace) => {
                    v.query.pop();
                }
                Key::Named(NamedKey::Enter) => {
                    v.search_next();
                }
                Key::Named(NamedKey::Escape) => {
                    v.handle_escape();
                }
                _ => {}
            }
            return false;
        }
        match key {
            Key::Character(s) => {
                for c in s.chars() {
                    // Shift+K (uppercase) = reverse edge-filter cycle.
                    // Checked before normalisation; every other letter
                    // binding is case-insensitive via `normalize_key`.
                    if c == 'K' {
                        v.filter = cycle_edge_filter(v.filter, true);
                        v.log.info(format!(
                            "edge filter: {}",
                            v.filter.map(edge_name).unwrap_or("all")
                        ));
                        continue;
                    }
                    match normalize_key(c) {
                        'q' => return true,
                        'f' => {
                            v.focus = !v.focus;
                            v.rebuild_view();
                            v.log
                                .info(format!("focus: {}", if v.focus { "on" } else { "off" }));
                        }
                        't' => {
                            v.layout = LayoutKind::Layered;
                            v.layout();
                            v.log.info("layout: layered");
                        }
                        'g' => {
                            v.layout = LayoutKind::Spring;
                            v.layout();
                            v.log.info("layout: spring");
                        }
                        'k' => {
                            v.filter = cycle_edge_filter(v.filter, false);
                            v.log.info(format!(
                                "edge filter: {}",
                                v.filter.map(edge_name).unwrap_or("all")
                            ));
                        }
                        'j' => {
                            v.kind_filter = cycle_kind_filter(v.kind_filter);
                            v.log
                                .info(format!("kind filter: {}", kind_filter_name(v.kind_filter)));
                        }
                        '/' => {
                            v.searching = true;
                            v.query.clear();
                        }
                        'r' => {
                            v.focus = false;
                            v.selected = None;
                            v.preview = None;
                            v.preview_collapsed = false;
                            v.rebuild_view();
                            v.log.info("view reset");
                        }
                        '+' | '=' => v.zoom = (v.zoom * 1.15).min(4.0),
                        '-' => v.zoom = (v.zoom / 1.15).max(0.1),
                        'n' => {
                            v.next_archive();
                            v.log.info(v.status.clone());
                        }
                        'p' => {
                            if let Some(pr) = &mut v.preview {
                                pr.toggle_play();
                                if let Some((pos, dur)) = pr.audio_progress(Instant::now()) {
                                    v.log.info(format!(
                                        "playback: {} / {}",
                                        fmt_clock(pos),
                                        fmt_clock(dur)
                                    ));
                                } else {
                                    v.log.info("playback toggled");
                                }
                            }
                        }
                        'x' => {
                            export_preview(v);
                            v.log.info(v.status.clone());
                        }
                        'l' => {
                            v.log.visible = !v.log.visible;
                        }
                        'h' => {
                            v.show_legend = !v.show_legend;
                        }
                        'v' => {
                            v.toggle_preview_panel();
                        }
                        'a' => v.pan.0 += 40.0,
                        'd' => v.pan.0 -= 40.0,
                        'w' => v.pan.1 += 40.0,
                        's' => v.pan.1 -= 40.0,
                        _ => {}
                    }
                }
            }
            Key::Named(NamedKey::ArrowLeft) => v.pan.0 += 40.0,
            Key::Named(NamedKey::ArrowRight) => v.pan.0 -= 40.0,
            Key::Named(NamedKey::ArrowUp) => v.pan.1 += 40.0,
            Key::Named(NamedKey::ArrowDown) => v.pan.1 -= 40.0,
            Key::Named(NamedKey::Escape) => return v.handle_escape(),
            _ => {}
        }
        false
    }
}

impl ApplicationHandler for App {
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        let mut redraw = false;
        let mut audio_line: Option<String> = None;
        if let Some(v) = self.view.as_mut() {
            if let Some(p) = v.preview.as_mut() {
                redraw |= p.tick(now);
                if redraw {
                    if let Some((pos, dur)) = p.audio_progress(now) {
                        audio_line =
                            Some(format!("playhead: {} / {}", fmt_clock(pos), fmt_clock(dur)));
                    }
                }
                match p.next_tick() {
                    Some(t) => event_loop.set_control_flow(ControlFlow::WaitUntil(t)),
                    None => event_loop.set_control_flow(ControlFlow::Wait),
                }
            }
        }
        if let Some(line) = audio_line {
            let due = self
                .last_audio_log
                .map(|t| now.saturating_duration_since(t) >= std::time::Duration::from_millis(500))
                .unwrap_or(true);
            if due {
                if let Some(v) = self.view.as_mut() {
                    v.log.debug(line);
                }
                self.last_audio_log = Some(now);
            }
        }
        if redraw {
            if let Some(w) = &self.window {
                w.request_redraw();
            }
        }
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let title = format!(
            "cncdepview - {}",
            arg_path().expect("path checked in main before event loop")
        );
        let window = Arc::new(
            event_loop
                .create_window(
                    Window::default_attributes()
                        .with_title(title)
                        .with_inner_size(LogicalSize::new(1200.0, 800.0)),
                )
                .expect("create window"),
        );
        let context: &'static softbuffer::Context<Arc<Window>> = Box::leak(Box::new(
            softbuffer::Context::new(window.clone()).expect("create softbuffer context"),
        ));
        let surface =
            softbuffer::Surface::new(context, window.clone()).expect("create softbuffer surface");
        if self.view.is_none() {
            // Best effort: show a scanning status in-window before the
            // synchronous scan below blocks. The window may not paint
            // before the scan starts; the stderr line in `load_graph`
            // remains the reliable signal.
            if let Some(path) = arg_path() {
                let is_json = std::path::Path::new(&path)
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("json"));
                if !is_json {
                    let mut v = View::new(Graph::default());
                    v.status = format!("scanning {path} ...");
                    self.view = Some(v);
                    window.request_redraw();
                }
            }
            match arg_path() {
                Some(path) => match load_graph(&path) {
                    Ok(g) => {
                        let mut v = View::new(g);
                        v.log = Log::new(
                            self.debug,
                            Some(self.logfile.as_deref().unwrap_or("cncdepview.log")),
                        );
                        v.log.visible = self.show_logs;
                        v.log.info(format!(
                            "loaded graph: {} nodes, {} edges from {path}",
                            v.graph.nodes.len(),
                            v.graph.edges.len()
                        ));
                        v.log.info(format!(
                            "category groups: {} (threshold 10, expand cap 300)",
                            v.groups.len()
                        ));
                        if self.debug {
                            v.log.debug("debug logging enabled");
                        }
                        self.view = Some(v);
                    }
                    Err(e) => {
                        eprintln!("cncdepview: {e}");
                        event_loop.exit();
                        return;
                    }
                },
                None => {
                    eprintln!("cncdepview: give a graph JSON or asset root");
                    event_loop.exit();
                    return;
                }
            }
        }
        window.request_redraw();
        self.window = Some(window);
        self.surface = Some(surface);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested => self.redraw(),
            WindowEvent::Resized(new_size) => {
                if let Some(v) = self.view.as_mut() {
                    v.viewport = (new_size.width as f32, new_size.height as f32);
                    v.fit_view();
                }
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (position.x as f32, position.y as f32);
                if let Some(v) = self.view.as_mut() {
                    if v.dragging {
                        let dx = position.x as f32 - v.drag_from.0;
                        let dy = position.y as f32 - v.drag_from.1;
                        if dx.abs() + dy.abs() > 3.0 {
                            v.drag_moved = true;
                        }
                        v.pan.0 += dx;
                        v.pan.1 += dy;
                        v.drag_from = (position.x as f32, position.y as f32);
                    }
                    v.hovered = v.hit_test(position.x as f32, position.y as f32);
                }
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                if let Some(v) = self.view.as_mut() {
                    v.log.debug(format!(
                        "mouse Left {state:?} at ({:.0},{:.0})",
                        self.cursor.0, self.cursor.1
                    ));
                    match state {
                        ElementState::Pressed => {
                            v.dragging = true;
                            v.drag_moved = false;
                            v.drag_from = self.cursor;
                        }
                        ElementState::Released => {
                            v.dragging = false;
                            if !v.drag_moved {
                                let hit = v.click_hit(self.cursor.0, self.cursor.1);
                                let is_group = hit
                                    .map(|i| v.groups.iter().any(|g| g.node == i))
                                    .unwrap_or(false);
                                if let (true, Some(i)) = (is_group, hit) {
                                    v.toggle_group(i);
                                    v.focus = true;
                                } else if let Some(i) = hit {
                                    if v.graph.nodes[i].kind == NodeKind::Archive {
                                        v.focus = true;
                                    }
                                }
                                v.set_selection(hit);
                                if v.focus {
                                    v.rebuild_view();
                                }
                            }
                        }
                    }
                }
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if let Some(v) = self.view.as_mut() {
                    let amount = match delta {
                        MouseScrollDelta::LineDelta(_, y) => y,
                        MouseScrollDelta::PixelDelta(p) => p.y as f32 / 50.0,
                    };
                    let factor = if amount > 0.0 { 1.1 } else { 1.0 / 1.1 };
                    v.zoom = (v.zoom * factor).clamp(0.1, 4.0);
                }
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let Some(v) = self.view.as_mut() {
                    v.log
                        .debug(format!("key {:?} {:?}", event.logical_key, event.state));
                }
                if self.handle_key(&event.logical_key, event.state) {
                    event_loop.exit();
                    return;
                }
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::DroppedFile(path) => {
                if let Some(v) = self.view.as_mut() {
                    v.log.info(format!("dropped file: {}", path.display()));
                }
                match load_graph(&path.to_string_lossy()) {
                    Ok(g) => {
                        self.view = Some(View::new(g));
                        if let Some(w) = &self.window {
                            w.request_redraw();
                        }
                    }
                    Err(e) => {
                        eprintln!("cncdepview: {e}");
                        if let Some(v) = self.view.as_mut() {
                            v.status = drop_failed_status(&e);
                            v.log.error(v.status.clone());
                        }
                        if let Some(w) = &self.window {
                            w.request_redraw();
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

/// One failed/untyped audit entry, reduced to the fields clustering needs.
#[derive(Clone, Debug, PartialEq, Eq)]
struct AuditClusterInput {
    label: String,
    head_hex: String,
    len: usize,
    reason: String,
}

/// Cluster of failed entries sharing a header signature and length bucket.
#[derive(Clone, Debug, PartialEq, Eq)]
struct AuditCluster {
    signature: String,
    len_bucket: String,
    count: usize,
    examples: Vec<String>,
    head: String,
    /// (reason, count), sorted count desc then reason asc.
    reasons: Vec<(String, usize)>,
}

/// Coarse length bucket for a cluster key, e.g. `64-255`, `1K-4K`, `1M+`.
fn audit_len_bucket(len: usize) -> String {
    match len {
        0 => "0".to_string(),
        1..=15 => "1-15".to_string(),
        16..=63 => "16-63".to_string(),
        64..=255 => "64-255".to_string(),
        256..=1023 => "256-1023".to_string(),
        1024..=4095 => "1K-4K".to_string(),
        4096..=16383 => "4K-16K".to_string(),
        16384..=65535 => "16K-64K".to_string(),
        65536..=262143 => "64K-256K".to_string(),
        262144..=1048575 => "256K-1M".to_string(),
        _ => "1M+".to_string(),
    }
}

/// Header signature: first 4 bytes of `head_hex` as uppercase hex.
/// Short heads are dot-padded to 8 chars; no head bytes gives `(none)`.
fn audit_header_signature(head_hex: &str) -> String {
    let hex: String = head_hex
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .flat_map(|c| c.to_uppercase())
        .collect();
    if hex.is_empty() {
        return "(none)".to_string();
    }
    let mut sig: String = hex.chars().take(8).collect();
    while sig.len() < 8 {
        sig.push('.');
    }
    sig
}

fn audit_normalized_head(head_hex: &str) -> String {
    head_hex
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .flat_map(|c| c.to_uppercase())
        .collect()
}

/// Group failed entries by (header signature, length bucket).
/// Deterministic order: count desc, then signature asc, then bucket asc.
/// Examples keep encounter order (capped at 3); head is the first seen.
fn cluster_audit_failures(inputs: &[AuditClusterInput]) -> Vec<AuditCluster> {
    struct Acc {
        signature: String,
        len_bucket: String,
        count: usize,
        examples: Vec<String>,
        head: String,
        reasons: std::collections::BTreeMap<String, usize>,
    }
    let mut by_key: std::collections::BTreeMap<(String, String), Acc> =
        std::collections::BTreeMap::new();
    for input in inputs {
        let signature = audit_header_signature(&input.head_hex);
        let len_bucket = audit_len_bucket(input.len);
        let acc = by_key
            .entry((signature.clone(), len_bucket.clone()))
            .or_insert_with(|| Acc {
                signature,
                len_bucket,
                count: 0,
                examples: Vec::new(),
                head: String::new(),
                reasons: std::collections::BTreeMap::new(),
            });
        acc.count += 1;
        if acc.examples.len() < 3 {
            acc.examples.push(input.label.clone());
        }
        if acc.head.is_empty() {
            acc.head = audit_normalized_head(&input.head_hex);
        }
        *acc.reasons.entry(input.reason.clone()).or_insert(0) += 1;
    }
    let mut clusters: Vec<AuditCluster> = by_key
        .into_values()
        .map(|acc| {
            let mut reasons: Vec<(String, usize)> = acc.reasons.into_iter().collect();
            reasons.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            AuditCluster {
                signature: acc.signature,
                len_bucket: acc.len_bucket,
                count: acc.count,
                examples: acc.examples,
                head: acc.head,
                reasons,
            }
        })
        .collect();
    clusters.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| a.signature.cmp(&b.signature))
            .then_with(|| a.len_bucket.cmp(&b.len_bucket))
    });
    clusters
}

/// Rendered audit cluster summary: header line plus one line per cluster.
fn format_audit_clusters(clusters: &[AuditCluster]) -> Vec<String> {
    let total: usize = clusters.iter().map(|c| c.count).sum();
    let mut lines = vec![format!(
        "  untyped/failed clusters: {} cluster(s), {} entries",
        clusters.len(),
        total
    )];
    for c in clusters {
        let head = if c.head.is_empty() { "(none)" } else { &c.head };
        let examples = if c.examples.is_empty() {
            "-".to_string()
        } else {
            c.examples.join(", ")
        };
        let reasons = c
            .reasons
            .iter()
            .take(3)
            .map(|(r, n)| format!("{n}x {r}"))
            .collect::<Vec<_>>()
            .join("; ");
        lines.push(format!(
            "   {:5}  sig={} len={} head={} examples={} reasons={}",
            c.count, c.signature, c.len_bucket, head, examples, reasons
        ));
    }
    lines
}

/// Reduce a failed `Preview` to a cluster input: length from `bytes:` meta
/// (falling back to the graph `size=`), head from the `first:` diagnostic
/// (16 bytes) or the `head:` meta (32 bytes).
fn audit_failure_input(
    label: &str,
    preview: &Preview,
    fallback_size: usize,
    reason: &str,
) -> AuditClusterInput {
    let len = preview
        .meta
        .iter()
        .find_map(|m| m.strip_prefix("bytes: "))
        .and_then(|s| s.trim().parse::<usize>().ok())
        .unwrap_or(fallback_size);
    let head_hex = preview
        .diagnostics
        .iter()
        .find_map(|d| d.msg.split_once("first: "))
        .map(|(_, s)| s.split_whitespace().next().unwrap_or("").to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            preview
                .meta
                .iter()
                .find_map(|m| m.strip_prefix("head:"))
                .map(|s| s.trim().to_string())
        })
        .unwrap_or_default();
    AuditClusterInput {
        label: label.to_string(),
        head_hex,
        len,
        reason: reason.to_string(),
    }
}

fn run_audit(path: &str, debug: bool, logfile: Option<String>) -> ExitCode {
    match load_graph(path) {
        Ok(graph) => {
            let mut v = View::new(graph);
            v.log = Log::new(debug, Some(logfile.as_deref().unwrap_or("cncdepview.log")));
            v.log.info(format!("audit start: {path}"));
            let skip: HashSet<usize> = v.groups.iter().map(|g| g.node).collect();
            let total = v.graph.nodes.len();
            let mut decoded = 0usize;
            let mut failed = 0usize;
            let mut ini_skipped = 0usize;
            let mut archives_skipped = 0usize;
            let mut duplicate_skipped = 0usize;
            let mut seen_assets: std::collections::HashSet<(String, usize)> =
                std::collections::HashSet::new();
            let mut by: std::collections::BTreeMap<String, usize> =
                std::collections::BTreeMap::new();
            let mut reasons: std::collections::BTreeMap<String, usize> =
                std::collections::BTreeMap::new();
            let mut samples: Vec<(String, String)> = Vec::new();
            let mut failures: Vec<AuditClusterInput> = Vec::new();
            for idx in 0..total {
                if skip.contains(&idx) {
                    continue;
                }
                let kind = v.graph.nodes[idx].kind;
                if matches!(kind, NodeKind::IniKey | NodeKind::IniSection) {
                    ini_skipped += 1;
                    continue;
                }
                if kind == NodeKind::Archive {
                    archives_skipped += 1;
                    continue;
                }
                let label = v.graph.nodes[idx].label.clone();
                let size = v.graph.nodes[idx]
                    .detail
                    .rsplit_once("size=")
                    .and_then(|(_, s)| s.trim().parse::<usize>().ok())
                    .unwrap_or(0);
                if !seen_assets.insert((label.clone(), size)) {
                    duplicate_skipped += 1;
                    continue;
                }
                let p = Preview::load_with(&v.graph, idx, false);
                let label_dbg = format!("{:?} {}", kind, label);
                for d in &p.diagnostics {
                    v.log.log(d.level, format!("{label_dbg}: {}", d.msg));
                }
                match &p.media {
                    Media::Error(e) => {
                        failed += 1;
                        *reasons.entry(e.clone()).or_insert(0) += 1;
                        failures.push(audit_failure_input(&label, &p, size, e));
                        if samples.len() < 25 {
                            let head = p
                                .meta
                                .iter()
                                .find(|m| m.starts_with("head:"))
                                .cloned()
                                .unwrap_or_default();
                            samples.push((format!("{:?} {} {}", kind, label, head), e.clone()));
                        }
                        v.log
                            .error(format!("audit fail {:?} {}: {}", kind, label, e));
                    }
                    _ => {
                        decoded += 1;
                        v.log.info(format!("decoded {label_dbg}: {}", p.summary()));
                        let key = p
                            .summary()
                            .split([' ', ':'])
                            .next()
                            .unwrap_or("other")
                            .to_string();
                        *by.entry(key).or_insert(0) += 1;
                    }
                }
            }
            println!(
                "audit: {} unique assets, decoded {}, failed {} (duplicates={}, IniKey/IniSection={}, archives={})",
                decoded + failed,
                decoded,
                failed,
                duplicate_skipped,
                ini_skipped,
                archives_skipped
            );
            for (k, n) in &by {
                println!("  decoded {k}: {n}");
            }
            println!("  failure reasons:");
            for (r, n) in &reasons {
                println!("   {n:5}  {r}");
            }
            for (who, e) in &samples {
                println!("  fail {who}: {e}");
            }
            for line in format_audit_clusters(&cluster_audit_failures(&failures)) {
                println!("{line}");
            }
            v.log
                .info(format!("audit: decoded {decoded}, failed {failed}"));
            if let Some(f) = v.log.file_path() {
                eprintln!("audit log: {f}");
            }
        }
        Err(e) => {
            eprintln!("cncdepview: {e}");
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}
const USAGE: &str = "usage: cncdepview PATH [flags]\n\
  PATH graph JSON or asset root\n\
  --render OUT.png  headless render to PNG\n\
  --preview LABEL  preview node LABEL in render\n\
  --preview-frame N  frame N for --preview\n\
  --select LABEL  select node LABEL in render\n\
  --overview  render fit-all overview (no focus/selection)\n\
  --expand  expand selected group in render\n\
  --audit  headless audit\n\
  --debug  verbose logging\n\
  --logs  show log panel\n\
  --log FILE  log file\n\
  --audio-position SECS  audio offset for --preview\n\
  --help, -h  this help\n";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut render: Option<String> = None;
    let mut preview_arg: Option<String> = None;
    let mut preview_frame: Option<usize> = None;
    let mut select_arg: Option<String> = None;
    let mut overview = false;
    let mut expand = false;
    let mut debug = false;
    let mut logs = false;
    let mut audit = false;
    let mut logfile: Option<String> = None;
    let mut audio_position: Option<f64> = None;
    let mut path: Option<String> = None;
    let mut i = 0;
    while i != args.len() {
        if args[i] == "--help" || args[i] == "-h" {
            print!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        if args[i] == "--render" {
            let Some(v) = args.get(i + 1).filter(|s| !s.starts_with('-')) else {
                eprintln!("cncdepview: {} requires a value\n{USAGE}", args[i]);
                return ExitCode::from(2);
            };
            render = Some(v.clone());
            i += 2;
            continue;
        }
        if args[i] == "--preview" {
            let Some(v) = args.get(i + 1).filter(|s| !s.starts_with('-')) else {
                eprintln!("cncdepview: {} requires a value\n{USAGE}", args[i]);
                return ExitCode::from(2);
            };
            preview_arg = Some(v.clone());
            i += 2;
            continue;
        }
        if args[i] == "--preview-frame" {
            let Some(v) = args.get(i + 1) else {
                eprintln!("cncdepview: {} requires a value\n{USAGE}", args[i]);
                return ExitCode::from(2);
            };
            match v.parse() {
                Ok(n) => preview_frame = Some(n),
                Err(_) => {
                    eprintln!("cncdepview: invalid value for {}: {v:?}\n{USAGE}", args[i]);
                    return ExitCode::from(2);
                }
            }
            i += 2;
            continue;
        }
        if args[i] == "--select" {
            let Some(v) = args.get(i + 1).filter(|s| !s.starts_with('-')) else {
                eprintln!("cncdepview: {} requires a value\n{USAGE}", args[i]);
                return ExitCode::from(2);
            };
            select_arg = Some(v.clone());
            i += 2;
            continue;
        }
        if args[i] == "--overview" {
            overview = true;
            i += 1;
            continue;
        }
        if args[i] == "--expand" {
            expand = true;
            i += 1;
            continue;
        }
        if args[i] == "--debug" {
            debug = true;
            i += 1;
            continue;
        }
        if args[i] == "--logs" {
            logs = true;
            i += 1;
            continue;
        }
        if args[i] == "--audit" {
            audit = true;
            i += 1;
            continue;
        }
        if args[i] == "--log" {
            let Some(v) = args.get(i + 1).filter(|s| !s.starts_with('-')) else {
                eprintln!("cncdepview: {} requires a value\n{USAGE}", args[i]);
                return ExitCode::from(2);
            };
            logfile = Some(v.clone());
            i += 2;
            continue;
        }
        if args[i] == "--audio-position" {
            let Some(v) = args.get(i + 1) else {
                eprintln!("cncdepview: {} requires a value\n{USAGE}", args[i]);
                return ExitCode::from(2);
            };
            match v.parse() {
                Ok(n) => audio_position = Some(n),
                Err(_) => {
                    eprintln!("cncdepview: invalid value for {}: {v:?}\n{USAGE}", args[i]);
                    return ExitCode::from(2);
                }
            }
            i += 2;
            continue;
        }
        if args[i].starts_with('-') && args[i].len() > 1 {
            eprintln!("cncdepview: unknown flag {}\n{USAGE}", args[i]);
            return ExitCode::from(2);
        }
        if path.is_some() {
            eprintln!("cncdepview: unexpected argument {}", args[i]);
            return ExitCode::from(2);
        }
        path = Some(args[i].clone());
        i += 1;
    }
    if audit {
        let Some(path) = path else {
            eprintln!("{USAGE}");
            return ExitCode::FAILURE;
        };
        return run_audit(&path, debug, logfile);
    }
    if let Some(out) = render {
        let Some(path) = path else {
            eprintln!("{USAGE}");
            return ExitCode::FAILURE;
        };
        let mut failed = false;
        match load_graph(&path) {
            Ok(graph) => {
                let mut v = View::new(graph);
                v.log = Log::new(debug, Some(logfile.as_deref().unwrap_or("cncdepview.log")));
                v.log.visible = logs;
                v.log.info(format!(
                    "loaded graph: {} nodes, {} edges from {path}",
                    v.graph.nodes.len(),
                    v.graph.edges.len()
                ));
                v.log.info(format!("category groups: {}", v.groups.len()));
                v.viewport = (1600.0, 1000.0);
                v.layout();
                if overview {
                    v.focus = false;
                    v.selected = None;
                    v.preview = None;
                    for g in &mut v.groups {
                        g.expanded = false;
                    }
                    v.rebuild_view();
                    v.status = format!(
                        "overview: fit-all, no focus/selection ({} nodes)",
                        v.visible.len()
                    );
                }
                if let Some(label) = &select_arg {
                    if let Some(i) = v
                        .graph
                        .nodes
                        .iter()
                        .position(|n| n.label.eq_ignore_ascii_case(label) || n.label == *label)
                    {
                        v.focus = true;
                        if expand {
                            v.toggle_group(i);
                        }
                        v.set_selection(Some(i));
                        v.rebuild_view();
                    } else {
                        eprintln!("no node labeled {label:?}");
                        failed = true;
                    }
                }
                if let Some(label) = &preview_arg {
                    match v
                        .graph
                        .nodes
                        .iter()
                        .position(|n| n.label.eq_ignore_ascii_case(label) || n.label == *label)
                    {
                        Some(i) => {
                            v.selected = Some(i);
                            let mut p = Preview::load_with(&v.graph, i, false);
                            if let Some(n) = preview_frame {
                                if let Media::Anim {
                                    frame,
                                    playing,
                                    next,
                                    ..
                                } = &mut p.media
                                {
                                    *frame = n;
                                    *playing = false;
                                    *next = Instant::now();
                                }
                            }
                            v.preview = Some(p);
                            if let Some(secs) = audio_position {
                                if let Some(Preview {
                                    media: Media::Audio(track),
                                    ..
                                }) = &mut v.preview
                                {
                                    track.offset =
                                        std::time::Duration::from_secs_f64(secs.max(0.0));
                                    track.started_at = None;
                                    track.playing = false;
                                }
                            }
                            v.log_preview_state();
                            v.fit_view();
                        }
                        None => {
                            eprintln!("no node labeled {label:?}");
                            failed = true;
                        }
                    }
                }
                let mut canvas = Canvas::new(1600, 1000);
                draw_view(&mut canvas, &v);
                match save_png(&out, &canvas) {
                    Ok(()) => println!("wrote {out}"),
                    Err(e) => {
                        eprintln!("{e}");
                        failed = true;
                    }
                }
            }
            Err(e) => {
                eprintln!("{e}");
                return ExitCode::FAILURE;
            }
        }
        return if failed {
            ExitCode::FAILURE
        } else {
            ExitCode::SUCCESS
        };
    }
    if path.is_none() {
        eprint!("{USAGE}");
        return ExitCode::from(2);
    }
    let event_loop = EventLoop::new().expect("event loop");
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut app = App {
        view: None,
        window: None,
        surface: None,
        cursor: (0.0, 0.0),
        debug,
        logfile,
        show_logs: logs,
        last_audio_log: None,
    };
    event_loop.run_app(&mut app).expect("run app");
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_view() -> View {
        let mut g = Graph::default();
        let a = g.add_node("A.MIX", NodeKind::Archive, "");
        let b = g.add_node("B.SHP", NodeKind::Shape, "");
        let c = g.add_node("C.PAL", NodeKind::Palette, "");
        g.add_edge(a, b, EdgeKind::Contains, "");
        g.add_edge(b, c, EdgeKind::Palette, "");
        View::new(g)
    }

    #[test]
    fn nested_detail_chain_loads_inner_entry() {
        let dir =
            std::env::temp_dir().join(format!("cncdepview-nested-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let inner_path = dir.join("INNER.MIX");
        let outer_path = dir.join("OUTER.MIX");
        cnc_mix::create(&inner_path, &[("A.TXT".to_string(), b"abc".to_vec())]).unwrap();
        let inner_bytes = std::fs::read(&inner_path).unwrap();
        cnc_mix::create(&outer_path, &[("INNER.MIX".to_string(), inner_bytes)]).unwrap();

        let mut g = Graph::default();
        let chain = format!(
            "{}:{}!{} offset=0 size=3",
            outer_path.display(),
            cnc_mix::crc_name("INNER.MIX"),
            cnc_mix::crc_name("A.TXT")
        );
        let node = g.add_node("A.TXT".to_string(), NodeKind::Entry, chain);
        let bytes = preview::load_bytes(&g, node.0 as usize).unwrap();
        assert_eq!(bytes, b"abc");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn layered_layout_orders_by_depth() {
        let mut v = sample_view();
        v.layout_layered();
        let b = 1;
        let c = 2;
        assert!(v.pos[b].0 > v.pos[0].0);
        assert!(v.pos[c].0 > v.pos[b].0);
    }

    #[test]
    fn spring_cap_is_checked_before_layout() {
        assert!(!spring_over_cap(MAX_SPRING_NODES));
        assert!(spring_over_cap(MAX_SPRING_NODES + 1));
        let mut v = sample_view();
        let before = v.pos.clone();
        v.visible = (0..MAX_SPRING_NODES + 1).collect();
        v.layout_spring();
        assert_eq!(v.pos, before);
        assert_eq!(
            v.status,
            format!(
                "spring layout capped at {MAX_SPRING_NODES} nodes (showing {})",
                MAX_SPRING_NODES + 1
            )
        );
    }

    #[test]
    fn hit_test_finds_node() {
        let mut v = sample_view();
        v.layout_layered();
        let (x, y) = v.screen_pos(0);
        assert_eq!(v.hit_test(x + 2.0, y + 2.0), Some(0));
        assert_eq!(v.hit_test(-100.0, -100.0), None);
    }

    #[test]
    fn search_is_case_insensitive_and_wraps() {
        let mut v = sample_view();
        v.query = "c.pal".into();
        v.search_next();
        assert_eq!(
            v.selected.map(|i| v.graph.nodes[i].label.as_str()),
            Some("C.PAL")
        );
    }
    #[test]
    fn search_next_cycles_matches_and_reports_count() {
        let mut v = sample_view();
        v.query = "a".into();
        v.search_next();
        assert_eq!(
            v.selected.map(|i| v.graph.nodes[i].label.as_str()),
            Some("A.MIX")
        );
        assert_eq!(v.status, "1/2 matches");
        assert!(!v.focus);
        v.search_next();
        assert_eq!(
            v.selected.map(|i| v.graph.nodes[i].label.as_str()),
            Some("C.PAL")
        );
        assert_eq!(v.status, "2/2 matches");
        v.search_next();
        assert_eq!(
            v.selected.map(|i| v.graph.nodes[i].label.as_str()),
            Some("A.MIX")
        );
        assert_eq!(v.status, "1/2 matches");
    }

    #[test]
    fn search_next_no_match_reports_query() {
        let mut v = sample_view();
        v.selected = Some(0);
        v.query = "zzz".into();
        v.search_next();
        assert_eq!(v.selected, Some(0));
        assert_eq!(v.status, "no match for 'zzz'");
        assert!(!v.focus);
    }

    #[test]
    fn focus_view_limits_to_one_hop() {
        let mut v = sample_view();
        v.selected = Some(1);
        v.focus = true;
        v.rebuild_view();
        assert_eq!(v.visible.len(), 3);
        v.focus = false;
        v.rebuild_view();
        assert_eq!(v.visible.len(), 3);
    }

    #[test]
    fn node_label_contrast_meets_wcag_aa() {
        for kind in NODE_KINDS {
            let bg = node_color(kind);
            let fg = label_color_for(bg);
            let ratio = contrast_ratio(fg, bg);
            assert!(ratio >= 4.5, "{kind:?}: label contrast {ratio:.2} < 4.5");
        }
    }

    #[test]
    fn edge_colours_visible_on_background() {
        for kind in EDGE_KINDS {
            let ratio = contrast_ratio(edge_color(kind), BG_COLOR);
            assert!(ratio >= 3.0, "{kind:?}: edge contrast {ratio:.2} < 3.0");
        }
        let contains = contrast_ratio(edge_color(EdgeKind::Contains), BG_COLOR);
        assert!(contains >= 4.5, "Contains contrast {contains:.2} < 4.5");
    }

    #[test]
    fn edge_dash_patterns_differ_per_kind() {
        // Contains solid; every other kind has at least one gap.
        assert!(edge_on(EdgeKind::Contains, 1000));
        for kind in EDGE_KINDS {
            if kind != EdgeKind::Contains {
                assert!(
                    (0..28).any(|s| !edge_on(kind, s)),
                    "{kind:?} should have gaps"
                );
                assert!((0..28).any(|s| edge_on(kind, s)), "{kind:?} should draw");
            }
        }
        // Patterns are not identical between any two non-solid kinds.
        for (a, b) in [
            (EdgeKind::References, EdgeKind::Palette),
            (EdgeKind::Audio, EdgeKind::Video),
            (EdgeKind::Palette, EdgeKind::Remap),
        ] {
            assert!(
                (0..28).any(|s| edge_on(a, s) != edge_on(b, s)),
                "{a:?} vs {b:?} patterns identical"
            );
        }
    }

    #[test]
    fn key_normalisation_is_case_insensitive() {
        for c in "qftgkrjnp x lhvasd".chars().filter(|c| !c.is_whitespace()) {
            assert_eq!(normalize_key(c), c.to_ascii_lowercase());
            assert_eq!(
                normalize_key(c.to_ascii_uppercase()),
                c.to_ascii_lowercase()
            );
        }
        assert_eq!(normalize_key('+'), '+');
        assert_eq!(normalize_key('/'), '/');
    }

    #[test]
    fn edge_filter_cycle_forward_and_reverse() {
        let mut cur = None;
        for expected in EDGE_KINDS {
            cur = cycle_edge_filter(cur, false);
            assert_eq!(cur, Some(expected));
        }
        assert_eq!(cycle_edge_filter(cur, false), None);
        // Reverse inverts forward, including wrap from `all`.
        assert_eq!(cycle_edge_filter(None, true), Some(EdgeKind::Remap));
        assert_eq!(cycle_edge_filter(Some(EdgeKind::Contains), true), None);
        for kind in EDGE_KINDS {
            let fwd = cycle_edge_filter(Some(kind), false);
            assert_eq!(
                cycle_edge_filter(fwd, true),
                Some(kind),
                "reverse of forward from {kind:?}"
            );
        }
    }

    #[test]
    fn kind_filter_cycle_wraps_through_all_kinds() {
        let mut cur = None;
        for expected in NODE_KINDS {
            cur = cycle_kind_filter(cur);
            assert_eq!(cur, Some(expected));
        }
        assert_eq!(cycle_kind_filter(cur), None);
        assert_eq!(kind_filter_name(None), "all");
        assert_eq!(kind_filter_name(Some(NodeKind::Archive)), "Archive");
    }

    #[test]
    fn escape_clears_search_preview_log_before_quitting() {
        let mut v = sample_view();
        v.searching = true;
        v.query = "a".into();
        assert!(!v.handle_escape());
        assert!(!v.searching && v.query.is_empty());
        v.preview = Some(Preview::group_summary("G", NodeKind::Other, 0, &[]));
        v.log.visible = true;
        assert!(!v.handle_escape(), "first Esc clears preview only");
        assert!(v.preview.is_none() && v.log.visible);
        assert!(!v.handle_escape(), "second Esc closes log");
        assert!(!v.log.visible);
        assert!(v.handle_escape(), "third Esc quits");
    }

    #[test]
    fn kind_filter_dims_non_matching_nodes() {
        let mut v = sample_view();
        assert!(v.kind_matches(0));
        v.kind_filter = Some(NodeKind::Archive);
        assert!(v.kind_matches(0), "Archive node matches");
        assert!(!v.kind_matches(1), "Shape node filtered out");
        assert_ne!(
            dimmed_color(node_color(NodeKind::Shape)),
            node_color(NodeKind::Shape)
        );
        // Draw path with filter + hovered tooltip must not panic.
        v.hovered = Some(1);
        let mut c = Canvas::new(800, 600);
        draw_view(&mut c, &v);
    }

    #[test]
    fn empty_graph_status_shows_drop_guidance() {
        assert_eq!(
            empty_graph_status(0),
            Some("empty graph - drop a graph.json")
        );
        assert_eq!(empty_graph_status(3), None);
        let v = View::new(Graph::default());
        assert_eq!(v.status, "empty graph - drop a graph.json");
    }

    #[test]
    fn drop_failure_status_is_in_window() {
        assert_eq!(drop_failed_status("boom"), "drop failed: boom");
    }

    #[test]
    fn preview_panel_toggle_collapses_and_restores_clicks() {
        let mut v = sample_view();
        v.preview = Some(Preview::group_summary("G", NodeKind::Other, 0, &[]));
        v.selected = Some(0);
        assert!(v.preview_panel_visible());
        let panel_x = v.viewport.0 - 10.0;
        assert_eq!(
            v.click_hit(panel_x, 10.0),
            Some(0),
            "visible panel keeps selection"
        );
        v.toggle_preview_panel();
        assert!(!v.preview_panel_visible());
        assert_eq!(
            v.click_hit(panel_x, 10.0),
            v.hit_test(panel_x, 10.0),
            "collapsed panel area hit-tests nodes"
        );
        let (x, y) = v.screen_pos(1);
        assert_eq!(v.click_hit(x + 2.0, y + 2.0), Some(1));
        v.toggle_preview_panel();
        assert!(v.preview_panel_visible());
    }
    fn cluster_input(label: &str, head_hex: &str, len: usize, reason: &str) -> AuditClusterInput {
        AuditClusterInput {
            label: label.to_string(),
            head_hex: head_hex.to_string(),
            len,
            reason: reason.to_string(),
        }
    }

    #[test]
    fn audit_len_bucket_boundaries() {
        assert_eq!(audit_len_bucket(0), "0");
        assert_eq!(audit_len_bucket(1), "1-15");
        assert_eq!(audit_len_bucket(15), "1-15");
        assert_eq!(audit_len_bucket(16), "16-63");
        assert_eq!(audit_len_bucket(64), "64-255");
        assert_eq!(audit_len_bucket(255), "64-255");
        assert_eq!(audit_len_bucket(256), "256-1023");
        assert_eq!(audit_len_bucket(1024), "1K-4K");
        assert_eq!(audit_len_bucket(4096), "4K-16K");
        assert_eq!(audit_len_bucket(16384), "16K-64K");
        assert_eq!(audit_len_bucket(65536), "64K-256K");
        assert_eq!(audit_len_bucket(262144), "256K-1M");
        assert_eq!(audit_len_bucket(1048576), "1M+");
    }

    #[test]
    fn audit_header_signature_pads_and_normalizes() {
        assert_eq!(audit_header_signature("deadbeef0011"), "DEADBEEF");
        assert_eq!(audit_header_signature("DE AD BE EF 00"), "DEADBEEF");
        assert_eq!(audit_header_signature("AB"), "AB......");
        assert_eq!(audit_header_signature(""), "(none)");
        assert_eq!(audit_header_signature("zz"), "(none)");
    }

    #[test]
    fn audit_clusters_group_by_signature_and_len_bucket() {
        let inputs = vec![
            cluster_input("A.BIN", "DEADBEEF0011", 100, "untyped binary asset"),
            cluster_input("B.BIN", "deadbeef2222", 200, "untyped binary asset"),
            cluster_input("C.BIN", "DEADBEEF3333", 5000, "SHP: bad"),
            cluster_input("D.BIN", "01020304", 10, "untyped binary asset"),
            cluster_input("E.BIN", "", 0, "no data"),
            cluster_input("F.BIN", "DEADBEEF4444", 120, "image: bad"),
        ];
        let clusters = cluster_audit_failures(&inputs);
        assert_eq!(clusters.len(), 4);
        // Count desc first: DEADBEEF/64-255 has A, B, F.
        assert_eq!(clusters[0].signature, "DEADBEEF");
        assert_eq!(clusters[0].len_bucket, "64-255");
        assert_eq!(clusters[0].count, 3);
        assert_eq!(clusters[0].examples, vec!["A.BIN", "B.BIN", "F.BIN"]);
        assert_eq!(clusters[0].head, "DEADBEEF0011");
        assert_eq!(
            clusters[0].reasons,
            vec![
                ("untyped binary asset".to_string(), 2),
                ("image: bad".to_string(), 1),
            ]
        );
        // Count ties break by signature asc: (none) < 01020304 < DEADBEEF.
        assert_eq!(clusters[1].signature, "(none)");
        assert_eq!(clusters[1].len_bucket, "0");
        assert_eq!(clusters[2].signature, "01020304");
        assert_eq!(clusters[2].len_bucket, "1-15");
        assert_eq!(clusters[3].signature, "DEADBEEF");
        assert_eq!(clusters[3].len_bucket, "4K-16K");
        assert_eq!(clusters[3].count, 1);

        let lines = format_audit_clusters(&clusters);
        assert_eq!(
            lines[0],
            "  untyped/failed clusters: 4 cluster(s), 6 entries"
        );
        assert!(
            lines[1].contains("sig=DEADBEEF len=64-255 head=DEADBEEF0011"),
            "{}",
            lines[1]
        );
        assert!(
            lines[1].contains("examples=A.BIN, B.BIN, F.BIN"),
            "{}",
            lines[1]
        );
        assert!(
            lines[1].contains("2x untyped binary asset; 1x image: bad"),
            "{}",
            lines[1]
        );
        assert!(
            lines[2].contains("sig=(none) len=0 head=(none) examples=E.BIN"),
            "{}",
            lines[2]
        );
    }

    #[test]
    fn audit_clusters_empty_input_formats_zero_summary() {
        let lines = format_audit_clusters(&cluster_audit_failures(&[]));
        assert_eq!(
            lines,
            vec!["  untyped/failed clusters: 0 cluster(s), 0 entries"]
        );
    }

    #[test]
    fn audit_failure_input_reads_len_and_head_from_preview() {
        let p = Preview {
            title: "Entry X.BIN".to_string(),
            meta: vec!["bytes: 42".to_string(), "head: AA BB CC DD EE".to_string()],
            media: Media::Error("untyped binary asset".to_string()),
            diagnostics: vec![],
        };
        let input = audit_failure_input("X.BIN", &p, 7, "untyped binary asset");
        assert_eq!(input.len, 42);
        assert_eq!(input.head_hex, "AA BB CC DD EE");
        assert_eq!(audit_header_signature(&input.head_hex), "AABBCCDD");

        // `first:` diagnostic (16 bytes) wins over `head:` meta; size fallback.
        let p2 = Preview {
            title: "Entry Y.BIN".to_string(),
            meta: vec!["head: 11 22".to_string()],
            media: Media::Error("no decoder matched the bytes".to_string()),
            diagnostics: vec![preview::Diag {
                level: Level::Debug,
                msg: "bytes: 9, first: DEADBEEF00112233".to_string(),
            }],
        };
        let input2 = audit_failure_input("Y.BIN", &p2, 9, "no decoder matched the bytes");
        assert_eq!(input2.len, 9);
        assert_eq!(input2.head_hex, "DEADBEEF00112233");
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;
    use crate::preview::AudioTrack;

    fn fan_graph(n: usize) -> Graph {
        let mut g = Graph::default();
        let root = g.add_node("ROOT.MIX", NodeKind::Archive, "");
        for i in 0..n {
            let child = g.add_node(format!("C{i:04}"), NodeKind::Entry, "");
            g.add_edge(root, child, EdgeKind::Contains, "");
        }
        g
    }

    fn archive_graph(n: usize) -> Graph {
        let mut g = Graph::default();
        for i in 0..n {
            g.add_node(format!("A{i:04}.MIX"), NodeKind::Archive, "");
        }
        g
    }

    #[test]
    fn large_category_fans_collapse_into_groups() {
        let g = fan_graph(300);
        let mut v = View::new(g);
        assert_eq!(v.groups.len(), 1);
        assert_eq!(v.visible.len(), 2, "archive + one group node");
        let group = v.groups[0].node;
        assert!(v.graph.nodes[group].label.contains("x300"));
        v.focus = true;
        v.selected = Some(group);
        v.toggle_group(group);
        v.rebuild_view();
        assert_eq!(v.visible.len(), 301, "expanded group shows its members");
    }

    #[test]
    fn layered_layout_wraps_tall_layers() {
        let g = archive_graph(300);
        let mut v = View::new(g);
        v.focus = false;
        v.rebuild_view();
        let ys: Vec<f32> = v.visible.iter().map(|&i| v.pos[i].1).collect();
        let min_y = ys.iter().cloned().fold(f32::MAX, f32::min);
        let max_y = ys.iter().cloned().fold(f32::MIN, f32::max);
        assert!(
            max_y - min_y <= 12.0 * (NODE_H + 9.0) + 1.0,
            "height {}",
            max_y - min_y
        );
        let xs: Vec<f32> = v.visible.iter().map(|&i| v.pos[i].0).collect();
        let min_x = xs.iter().cloned().fold(f32::MAX, f32::min);
        let max_x = xs.iter().cloned().fold(f32::MIN, f32::max);
        assert!(
            max_x - min_x > NODE_W * 2.0,
            "wrapped into multiple columns"
        );
    }

    #[test]
    fn auto_fit_keeps_every_node_on_screen() {
        let g = archive_graph(300);
        let mut v = View::new(g);
        v.focus = false;
        v.rebuild_view();
        let (w, h) = v.viewport;
        for &i in &v.visible {
            let (x, y) = v.screen_pos(i);
            assert!(x >= -1.0 && x <= w + 1.0, "x {x} outside 0..{w}");
            assert!(y >= -1.0 && y <= h + 1.0, "y {y} outside 0..{h}");
        }
    }

    #[test]
    fn truncate_chars_adds_ellipsis() {
        assert_eq!(truncate_chars("short", 10), "short");
        assert_eq!(truncate_chars("node-0-verylonglabel", 10), "node-0-...");
        assert_eq!(truncate_chars("abcdef", 3), "abc");
        assert_eq!(truncate_chars("abcdef", 0), "");
    }

    #[test]
    fn fit_view_centres_small_graph_vertically() {
        let g = archive_graph(3);
        let mut v = View::new(g);
        v.focus = false;
        v.rebuild_view();
        let (x, y) = v.screen_pos(v.visible[0]);
        let (_, h) = v.viewport;
        assert!(
            y > 80.0 && y < h - 140.0,
            "node y {y} not centred in avail area"
        );
        let _ = x;
    }

    #[test]
    fn focus_fit_does_not_zoom_past_overview() {
        let g = archive_graph(30);
        let mut v = View::new(g);
        v.focus = false;
        v.rebuild_view();
        let overview_zoom = v.zoom;
        v.selected = Some(v.visible[0]);
        v.focus = true;
        v.rebuild_view();
        assert!(
            v.zoom <= (overview_zoom * 1.5).max(0.9) + 1e-6,
            "focus zoom {} > overview {}",
            v.zoom,
            overview_zoom
        );
    }

    #[test]
    fn spring_layout_separates_overlapping_nodes() {
        let g = archive_graph(30);
        let mut v = View::new(g);
        v.focus = false;
        v.rebuild_view();
        v.layout = LayoutKind::Spring;
        v.layout_spring();
        for (ai, &a) in v.visible.iter().enumerate() {
            for &b in &v.visible[ai + 1..] {
                let dx = (v.pos[b].0 - v.pos[a].0).abs();
                let dy = (v.pos[b].1 - v.pos[a].1).abs();
                assert!(
                    dx >= NODE_W + 2.0 || dy >= NODE_H + 2.0,
                    "nodes {a} and {b} overlap (dx {dx:.1}, dy {dy:.1})"
                );
            }
        }
    }

    #[test]
    fn group_toggle_returns_members() {
        let g = fan_graph(120);
        let mut v = View::new(g);
        let group = v.groups[0].node;
        assert!(v.graph.nodes[group].label.contains("x120"));
        v.selected = Some(group);
        v.focus = true;
        assert!(v.toggle_group(group));
        v.rebuild_view();
        assert!(v.visible.len() > 2);
    }

    #[test]
    fn audio_position_tracks_offset_and_elapsed() {
        let mut track = AudioTrack::new_with(vec![0i16; 44_100], 22_050, 1, false);
        assert!((track.duration().as_secs_f64() - 2.0).abs() < 1e-6);
        let now = Instant::now();
        track.offset = std::time::Duration::from_millis(500);
        track.started_at = Some(now - std::time::Duration::from_millis(700));
        let pos = track.position(now);
        assert!((pos.as_secs_f64() - 1.2).abs() < 1e-3);
        track.offset = std::time::Duration::from_secs(5);
        track.started_at = None;
        assert!((track.position(now).as_secs_f64() - 2.0).abs() < 1e-6);
    }

    #[test]
    fn audio_tick_stops_at_end_and_stops_scheduling() {
        let track = AudioTrack::new_with(vec![0i16; 100], 1000, 1, false);
        let mut p = Preview {
            title: "AUD".into(),
            meta: Vec::new(),
            media: Media::Audio(track),
            diagnostics: Vec::new(),
        };
        if let Media::Audio(track) = &mut p.media {
            track.playing = true;
            track.offset = std::time::Duration::ZERO;
            track.started_at = Some(Instant::now() - std::time::Duration::from_secs(1));
        }
        assert!(p.tick(Instant::now()));
        let (pos, dur) = p.audio_progress(Instant::now()).unwrap();
        assert_eq!(pos, dur);
        assert!(p.next_tick().is_none());
    }

    fn playhead_column(c: &Canvas) -> i64 {
        let color = 0x00_FF_E0_6C;
        let mut best = (0i64, 0usize);
        for x in 0..c.w {
            let count = (0..c.h).filter(|&y| c.buf[y * c.w + x] == color).count();
            if count > best.1 {
                best = (x as i64, count);
            }
        }
        best.0
    }

    #[test]
    fn playhead_advances_with_playback_time() {
        let mut v = View::new(Graph::default());
        v.viewport = (1000.0, 700.0);
        let mut track = AudioTrack::new_with(vec![0i16; 44_100], 22_050, 1, false);
        track.playing = true;
        track.started_at = Some(Instant::now() - std::time::Duration::from_millis(200));
        v.preview = Some(Preview {
            title: "AUD".into(),
            meta: Vec::new(),
            media: Media::Audio(track),
            diagnostics: Vec::new(),
        });
        let mut c1 = Canvas::new(1000, 700);
        draw_view(&mut c1, &v);
        let x1 = playhead_column(&c1);
        if let Some(Preview {
            media: Media::Audio(t),
            ..
        }) = &mut v.preview
        {
            t.started_at = Some(Instant::now() - std::time::Duration::from_millis(1200));
        }
        let mut c2 = Canvas::new(1000, 700);
        draw_view(&mut c2, &v);
        let x2 = playhead_column(&c2);
        assert!(x2 > x1 + 2, "playhead should move right: {x1} -> {x2}");
        assert!(v.preview.as_mut().unwrap().tick(Instant::now()));
        assert!(v.preview.as_ref().unwrap().next_tick().is_some());
    }

    #[test]
    fn unique_export_name_no_collision_same_ms() {
        let a = unique_export_name(1700000000000, 0);
        let b = unique_export_name(1700000000000, 1);
        assert_ne!(a, b);
        assert_eq!(a, "cncdepview_preview_1700000000000_0.png");
    }
}
