//! `cncdepview` — interactive asset dependency graph viewer.
//!
//! Loads a `cncdeps` graph JSON (or scans an asset directory), lays it out
//! (BFS layers or a seeded spring relaxation), and renders it with
//! winit + softbuffer. Keyboard: arrows/WASD pan, +/- zoom, click select,
//! `f` focus one-hop neighbourhood, `t` layered, `g` spring, `k` cycle edge
//! filter, `/` search, `q` quit, `r` reset view.
mod font;

use std::collections::{HashSet, VecDeque};
use std::num::NonZeroU32;
use std::sync::Arc;

use cnc_deps::{EdgeKind, Graph, NodeKind, ScanOptions};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

const MAX_SPRING_NODES: usize = 1200;
const MAX_VIEW_NODES: usize = 2000;
const NODE_W: f32 = 130.0;
const NODE_H: f32 = 18.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum LayoutKind {
    Layered,
    Spring,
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
    query: String,
    searching: bool,
    status: String,
    pan: (f32, f32),
    zoom: f32,
    /// Last window size in physical pixels.
    viewport: (f32, f32),
    dragging: bool,
    drag_from: (f32, f32),
    drag_moved: bool,
}

fn arg_path() -> Option<String> {
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--render" {
            args.next();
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
        cnc_deps::scan_root(p, &ScanOptions::default())
            .map_err(|e| format!("{}: {e}", p.display()))
    }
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
            query: String::new(),
            searching: false,
            status: String::new(),
            pan: (40.0, 60.0),
            zoom: 0.8,
            viewport: (1200.0, 800.0),
            dragging: false,
            drag_from: (0.0, 0.0),
            drag_moved: false,
        };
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
        self.focus = true;
        self.rebuild_view();
    }

    fn roots(&self) -> Vec<usize> {
        let archives: Vec<usize> = self
            .visible
            .iter()
            .copied()
            .filter(|&i| self.graph.nodes[i].kind == NodeKind::Archive)
            .collect();
        if archives.is_empty() {
            self.visible.iter().copied().take(1).collect()
        } else {
            archives
        }
    }

    fn rebuild_view(&mut self) {
        self.visible.clear();
        if self.focus {
            if let Some(sel) = self.selected {
                let mut seen = HashSet::new();
                seen.insert(sel);
                let mut q = VecDeque::new();
                q.push_back((sel, 0usize));
                while let Some((id, depth)) = q.pop_front() {
                    if self.visible.len() >= MAX_VIEW_NODES {
                        break;
                    }
                    self.visible.push(id);
                    if depth >= 1 {
                        continue;
                    }
                    for (_e, far) in self.graph.neighbors(cnc_deps::NodeId(id as u32)) {
                        let fi = far.id.0 as usize;
                        if seen.insert(fi) {
                            q.push_back((fi, depth + 1));
                        }
                    }
                }
                self.visible.sort_unstable();
            } else {
                self.visible.extend(0..self.graph.nodes.len().min(MAX_VIEW_NODES));
            }
        } else if self.graph.nodes.len() > MAX_VIEW_NODES {
            // Big graph overview: every archive, then their immediate
            // neighbors until the cap, instead of an arbitrary id range.
            for (i, n) in self.graph.nodes.iter().enumerate() {
                if n.kind == NodeKind::Archive && self.visible.len() < MAX_VIEW_NODES {
                    self.visible.push(i);
                }
            }
            let archives = self.visible.clone();
            'fill: for a in archives {
                for (_e, far) in self.graph.neighbors(cnc_deps::NodeId(a as u32)) {
                    let fi = far.id.0 as usize;
                    if !self.visible.contains(&fi) {
                        self.visible.push(fi);
                        if self.visible.len() >= MAX_VIEW_NODES {
                            break 'fill;
                        }
                    }
                }
            }
            self.visible.sort_unstable();
            self.visible.dedup();
        } else {
            self.visible.extend(0..self.graph.nodes.len());
        }
        if self.focus {
            let label = self
                .selected
                .map(|i| self.graph.nodes[i].label.clone())
                .unwrap_or_default();
            self.status = format!(
                "focus: {label} ({} nodes) - f unfocus, a next archive",
                self.visible.len()
            );
        } else if self.graph.nodes.len() > MAX_VIEW_NODES {
            self.status = format!(
                "showing {} of {} nodes: archives + neighbors (select + f to focus)",
                self.visible.len(),
                self.graph.nodes.len()
            );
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
            let cols = (n + rows - 1) / rows;
            for (k, &i) in layer.iter().enumerate() {
                let col = k / rows;
                let row = k % rows;
                self.pos[i] = (
                    x0 + col as f32 * col_w,
                    row as f32 * row_h,
                );
            }
            x0 += cols as f32 * col_w + 70.0;
        }
    }

    fn layout_spring(&mut self) {
        let n = self.visible.len();
        if n == 0 {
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
                if !self.visible.contains(&a) || !self.visible.contains(&b) {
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
        if n > MAX_SPRING_NODES {
            self.status = format!("spring layout capped at {MAX_SPRING_NODES} nodes (showing {n})");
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
        let (w, h) = self.viewport;
        let zoom = ((w - 80.0) / (max.0 - min.0 + 1.0))
            .min((h - 140.0) / (max.1 - min.1 + 1.0))
            .clamp(0.02, 2.5);
        self.zoom = zoom;
        self.pan = (
            40.0 - min.0 * zoom,
            80.0 - min.1 * zoom,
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

    fn search_next(&mut self) {
        if self.query.is_empty() {
            return;
        }
        let q = self.query.to_ascii_lowercase();
        let start = self.selected.map(|s| s + 1).unwrap_or(0);
        let order: Vec<usize> = (0..self.graph.nodes.len())
            .map(|k| (start + k) % self.graph.nodes.len())
            .collect();
        if let Some(&hit) = order
            .iter()
            .find(|&&i| self.graph.nodes[i].label.to_ascii_lowercase().contains(&q))
        {
            self.selected = Some(hit);
            if !self.visible.contains(&hit) {
                self.focus = true;
                self.rebuild_view();
            }
            let (x, y) = self.screen_pos(hit);
            self.pan.0 -= x - 400.0;
            self.pan.1 -= y - 300.0;
        }
    }
}

fn node_color(kind: NodeKind) -> u32 {
    match kind {
        NodeKind::Archive => 0x00_89_7BFF,
        NodeKind::Entry => 0x00_6E_7688,
        NodeKind::IniSection => 0x00_9C_8CFF,
        NodeKind::IniKey => 0x00_B0_7CFF,
        NodeKind::Image => 0x00_2E_CC_71,
        NodeKind::Shape => 0x00_5D_ADE2,
        NodeKind::Audio => 0x00_FF_B8_6C,
        NodeKind::Video => 0x00_E0_6C_CC,
        NodeKind::Palette => 0x00_FF_E0_6C,
        NodeKind::Other => 0x00_88_88_88,
    }
}

fn edge_color(kind: EdgeKind) -> u32 {
    match kind {
        EdgeKind::Contains => 0x00_55_55_66,
        EdgeKind::References => 0x00_8A_8AA0,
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

    fn text(&mut self, x: i64, y: i64, s: &str, c: u32) {
        let mut cx = x;
        for ch in s.bytes() {
            let g = font::glyph(ch);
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
        let (x0, y0) = v.screen_pos(a);
        let (x1, y1) = v.screen_pos(b);
        canvas.line(
            (x0 + NODE_W * v.zoom * 0.5) as i64,
            (y0 + NODE_H * v.zoom * 0.5) as i64,
            (x1 + NODE_W * v.zoom * 0.5) as i64,
            (y1 + NODE_H * v.zoom * 0.5) as i64,
            edge_color(e.kind),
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
        canvas.rect(x as i64, y as i64, ww, hh, node_color(v.graph.nodes[i].kind));
        if v.selected == Some(i) {
            canvas.outline(x as i64 - 1, y as i64 - 1, ww + 2, hh + 2, 0x00_FF_FF_FF);
        }
        let show_label = (v.zoom > 0.35 && v.graph.nodes[i].kind == NodeKind::Archive)
            || (v.selected == Some(i) || v.hovered == Some(i))
            || (v.zoom > 0.5 && v.visible.len() <= 600);
        if show_label {
            let label: String = v.graph.nodes[i].label.chars().take(16).collect();
            canvas.text(x as i64 + 2, y as i64 + 2, &label, 0x00_10_10_10);
        }
    }
    // Header / help.
    let stats = v.graph.stats();
    let filter = v.filter.map(edge_name).unwrap_or("all");
    let header = format!(
        "{} nodes / {} edges   filter: {filter}   layout: {}   {}",
        stats.nodes,
        stats.edges,
        if v.layout == LayoutKind::Layered { "layered" } else { "spring" },
        v.status
    );
    canvas.text(8, 8, &header, 0x00_CC_CC_DD);
    if let Some(sel) = v.selected {
        let n = &v.graph.nodes[sel];
        let line = format!("{:?}  {}", n.kind, n.label);
        canvas.text(8, 24, &line, 0x00_FF_FF_FF);
        let detail: String = n.detail.chars().take(140).collect();
        canvas.text(8, 40, &detail, 0x00_99_99_AA);
    }
    if v.searching {
        let q = format!("search: {}", v.query);
        canvas.text(8, canvas.h as i64 - 40, &q, 0x00_FF_E0_6C);
    }
    canvas.text(
        8,
        canvas.h as i64 - 20,
        "q quit  arrows pan  +/- zoom  t/g layout  f focus  n next archive  k filter  / search  r reset",
        0x00_77_77_88,
    );
}

struct App {
    view: Option<View>,
    window: Option<Arc<Window>>,
    surface: Option<softbuffer::Surface<Arc<Window>, Arc<Window>>>,
    cursor: (f32, f32),
}

impl App {
    fn redraw(&mut self) {
        let Some(window) = self.window.clone() else { return };
        let Some(surface) = self.surface.as_mut() else { return };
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
            .resize(NonZeroU32::new(w as u32).unwrap(), NonZeroU32::new(h as u32).unwrap())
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

    fn handle_key(&mut self, key: &Key, state: ElementState) {
        if state != ElementState::Pressed {
            return;
        }
        let Some(v) = self.view.as_mut() else { return };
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
                    v.searching = false;
                    v.search_next();
                }
                Key::Named(NamedKey::Escape) => {
                    v.searching = false;
                    v.query.clear();
                }
                _ => {}
            }
            return;
        }
        match key {
            Key::Character(s) => {
                for c in s.chars() {
                    match c {
                        'q' => std::process::exit(0),
                        'f' => {
                            v.focus = !v.focus;
                            v.rebuild_view();
                        }
                        't' => {
                            v.layout = LayoutKind::Layered;
                            v.layout();
                        }
                        'g' => {
                            v.layout = LayoutKind::Spring;
                            v.layout();
                        }
                        'k' => {
                            v.filter = match v.filter {
                                None => Some(EdgeKind::Contains),
                                Some(EdgeKind::Contains) => Some(EdgeKind::References),
                                Some(EdgeKind::References) => Some(EdgeKind::Palette),
                                Some(EdgeKind::Palette) => Some(EdgeKind::Audio),
                                Some(EdgeKind::Audio) => Some(EdgeKind::Video),
                                Some(EdgeKind::Video) => Some(EdgeKind::Remap),
                                Some(EdgeKind::Remap) => None,
                            };
                        }
                        '/' => {
                            v.searching = true;
                            v.query.clear();
                        }
                        'r' => {
                            v.focus = false;
                            v.selected = None;
                            v.rebuild_view();
                        }
                        '+' | '=' => v.zoom = (v.zoom * 1.15).min(4.0),
                        '-' => v.zoom = (v.zoom / 1.15).max(0.1),
                        'n' | 'N' => v.next_archive(),
                        'a' | 'A' => v.pan.0 += 40.0,
                        'd' | 'D' => v.pan.0 -= 40.0,
                        'w' | 'W' => v.pan.1 += 40.0,
                        's' | 'S' => v.pan.1 -= 40.0,
                        _ => {}
                    }
                }
            }
            Key::Named(NamedKey::ArrowLeft) => v.pan.0 += 40.0,
            Key::Named(NamedKey::ArrowRight) => v.pan.0 -= 40.0,
            Key::Named(NamedKey::ArrowUp) => v.pan.1 += 40.0,
            Key::Named(NamedKey::ArrowDown) => v.pan.1 -= 40.0,
            Key::Named(NamedKey::Escape) => {
                v.searching = false;
                v.query.clear();
            }
            _ => {}
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let title = match arg_path() {
            Some(p) => format!("cncdepview — {p}"),
            None => "cncdepview — usage: cncdepview <graph.json | asset-root>".into(),
        };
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
        let surface = softbuffer::Surface::new(context, window.clone())
            .expect("create softbuffer surface");
        if self.view.is_none() {
            match arg_path() {
                Some(path) => match load_graph(&path) {
                    Ok(g) => self.view = Some(View::new(g)),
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

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _id: WindowId,
        event: WindowEvent,
    ) {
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
                    match state {
                        ElementState::Pressed => {
                            v.dragging = true;
                            v.drag_moved = false;
                            v.drag_from = self.cursor;
                        }
                        ElementState::Released => {
                            v.dragging = false;
                            if !v.drag_moved {
                                let hit = v.hit_test(self.cursor.0, self.cursor.1);
                                v.selected = hit;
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
                        MouseScrollDelta::PixelDelta(p) => (p.y as f32 / 50.0) as f32,
                    };
                    let factor = if amount > 0.0 { 1.1 } else { 1.0 / 1.1 };
                    v.zoom = (v.zoom * factor).clamp(0.1, 4.0);
                }
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state == ElementState::Pressed {
                    if let Key::Named(NamedKey::Escape) = event.logical_key {
                        if let Some(v) = self.view.as_mut() {
                            if v.searching {
                                self.handle_key(&event.logical_key, ElementState::Pressed);
                                if let Some(w) = &self.window {
                                    w.request_redraw();
                                }
                                return;
                            }
                        }
                        event_loop.exit();
                    }
                }
                self.handle_key(&event.logical_key, event.state);
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::DroppedFile(path) => {
                match load_graph(&path.to_string_lossy()) {
                    Ok(g) => {
                        self.view = Some(View::new(g));
                        if let Some(w) = &self.window {
                            w.request_redraw();
                        }
                    }
                    Err(e) => eprintln!("cncdepview: {e}"),
                }
            }
            _ => {}
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut render: Option<String> = None;
    let mut path: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--render" {
            render = args.get(i + 1).cloned();
            i += 2;
            continue;
        }
        if path.is_none() && !args[i].starts_with('-') {
            path = Some(args[i].clone());
        }
        i += 1;
    }
    if let Some(out) = render {
        let Some(path) = path else {
            eprintln!("usage: cncdepview <graph.json | asset-root> --render <out.png>");
            return;
        };
        match load_graph(&path) {
            Ok(graph) => {
                let mut v = View::new(graph);
                v.viewport = (1600.0, 1000.0);
                v.layout();
                let mut canvas = Canvas::new(1600, 1000);
                draw_view(&mut canvas, &v);
                match save_png(&out, &canvas) {
                    Ok(()) => println!("wrote {out}"),
                    Err(e) => eprintln!("{e}"),
                }
            }
            Err(e) => eprintln!("{e}"),
        }
        return;
    }
    let event_loop = EventLoop::new().expect("event loop");
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut app = App {
        view: None,
        window: None,
        surface: None,
        cursor: (0.0, 0.0),
    };
    event_loop.run_app(&mut app).expect("run app");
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
    fn layered_layout_orders_by_depth() {
        let mut v = sample_view();
        v.layout_layered();
        let b = 1;
        let c = 2;
        assert!(v.pos[b].0 > v.pos[0].0);
        assert!(v.pos[c].0 > v.pos[b].0);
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
        assert_eq!(v.selected.map(|i| v.graph.nodes[i].label.as_str()), Some("C.PAL"));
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
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    fn fan_graph(n: usize) -> Graph {
        let mut g = Graph::default();
        let root = g.add_node("ROOT.MIX", NodeKind::Archive, "");
        for i in 0..n {
            let child = g.add_node(&format!("C{i:04}"), NodeKind::Entry, "");
            g.add_edge(root, child, EdgeKind::Contains, "");
        }
        g
    }

    #[test]
    fn layered_layout_wraps_tall_layers() {
        let g = fan_graph(300);
        let v = View::new(g);
        let ys: Vec<f32> = v.visible.iter().map(|&i| v.pos[i].1).collect();
        let min_y = ys.iter().cloned().fold(f32::MAX, f32::min);
        let max_y = ys.iter().cloned().fold(f32::MIN, f32::max);
        // 32 rows max instead of 300 in one endless column.
        assert!(max_y - min_y <= 32.0 * (NODE_H + 9.0) + 1.0, "height {}", max_y - min_y);
        let xs: Vec<f32> = v.visible.iter().map(|&i| v.pos[i].0).collect();
        let min_x = xs.iter().cloned().fold(f32::MAX, f32::min);
        let max_x = xs.iter().cloned().fold(f32::MIN, f32::max);
        assert!(max_x - min_x > NODE_W * 2.0, "wrapped into multiple columns");
    }

    #[test]
    fn auto_fit_keeps_every_node_on_screen() {
        let g = fan_graph(300);
        let v = View::new(g);
        let (w, h) = v.viewport;
        for &i in &v.visible {
            let (x, y) = v.screen_pos(i);
            assert!(x >= -1.0 && x <= w + 1.0, "x {x} outside 0..{w}");
            assert!(y >= -1.0 && y <= h + 1.0, "y {y} outside 0..{h}");
        }
    }
}
