//! cncviewer — winit asset viewer for C&C assets: MIX browser, SHP frames,
//! VQA/WSA playback, image preview, AUD waveform, PAL swatch grid.
//!
//! Usage: `cncviewer [path] [--palette <file.pal>] [--scale <1|2>]`
//! `path` may be a MIX archive, SHP, VQA, WSA, PCX/TGA/BMP image, AUD, PAL,
//! or a directory (scanned for known assets). Files can also be dropped onto
//! the window at runtime.

mod content;
mod font;
mod render;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use softbuffer::{Context, Surface};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey, PhysicalKey, KeyCode};
use winit::window::{Window, WindowId};

use content::{AssetKind, Content, ListEntry};
use render::{draw_list, draw_preview, draw_status, normalize_font_scale, Canvas, Layout};

const SHAPE_FPS: f64 = 10.0;

struct AppState {
    window: std::sync::Arc<Window>,
    surface: Surface<std::sync::Arc<Window>, std::sync::Arc<Window>>,
    canvas: Canvas,
    layout: Layout,
    /// Reborrowed each frame; owned here so resize re-creates it.
    size: (u32, u32),
}

/// Everything the UI shows, independent of the window system. Also the unit
/// exercised by unit tests.
pub struct Viewer {
    pub entries: Vec<ListEntry>,
    pub selected: usize,
    pub list_offset: usize,
    pub content: Option<Content>,
    pub status: String,
    pub warning: Option<String>,
    /// Path currently open (MIX archive path or the loaded file).
    pub open_path: Option<PathBuf>,
    /// MIX hint names used to label entry rows.
    hint_names: Vec<String>,
    override_pal: Option<PathBuf>,
    /// When `Some`, a playback tick fires at this instant.
    pub next_tick: Option<Instant>,
    /// Type-to-search state: query text and whether search is active.
    pub search_query: String,
    pub searching: bool,
    /// Integer font scale, 1 or 2 (F2 toggles, --scale sets at startup).
    pub font_scale: u32,
    /// Monotonic counter making PNG save names unique within one millisecond.
    save_counter: u64,
}

impl Viewer {
    pub fn new(override_pal: Option<PathBuf>) -> Viewer {
        Viewer {
            entries: Vec::new(),
            selected: 0,
            list_offset: 0,
            content: None,
            status: "Open a file: cncviewer <path>, or drop one on the window".to_string(),
            warning: None,
            open_path: None,
            hint_names: Vec::new(),
            override_pal,
            next_tick: None,
            search_query: String::new(),
            searching: false,
            font_scale: 1,
            save_counter: 0,
        }
    }

    /// Load a path: MIX (list), directory (scan), or single asset (preview).
    pub fn open(&mut self, path: &Path) {
        self.warning = None;
        self.next_tick = None;
        self.searching = false;
        self.search_query.clear();
        if path.is_dir() {
            match content::scan_directory(path) {
                Ok(entries) => {
                    let n = entries.len();
                    self.entries = entries;
                    self.selected = 0;
                    self.list_offset = 0;
                    self.content = None;
                    self.open_path = Some(path.to_path_buf());
                    self.hint_names.clear();
                    self.status = format_open_status(path, n, false);
                }
                Err(e) => {
                    self.status = format!("scan failed: {e}");
                }
            }
            return;
        }
        if !path.exists() {
            self.status = format!("not found: {}", path.display());
            return;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();
        if ext == "mix" {
            match cnc_mix::MixArchive::open(path) {
                Ok(archive) => {
                    let names: Vec<String> = common_names();
                    let rows = content::mix_entries(&archive, &names.iter().map(|s| s.as_str()).collect::<Vec<_>>());
                    let n = rows.len();
                    self.entries = rows;
                    self.selected = 0;
                    self.list_offset = 0;
                    self.content = None;
                    self.open_path = Some(path.to_path_buf());
                    self.hint_names = names;
                    self.status = format_open_status(path, n, true);
                }
                Err(e) => {
                    self.status = format!("MIX open failed: {e}");
                }
            }
            return;
        }
        // Single asset: preview directly; no list rows.
        match content::load(path, self.override_pal.as_deref()) {
            Ok((mut c, warn)) => {
                if let Content::Animation { playing, .. } = &mut c {
                    *playing = true;
                }
                self.entries.clear();
                self.selected = 0;
                self.list_offset = 0;
                self.content = Some(c);
                self.open_path = Some(path.to_path_buf());
                self.hint_names.clear();
                self.warning = warn;
                self.start_playback();
                self.status = self
                    .content
                    .as_ref()
                    .map(|c| c.summary())
                    .unwrap_or_default();
            }
            Err(e) => {
                self.status = format!("load failed: {e}");
            }
        }
    }

    /// Preview the selected list row (MIX entry or directory file).
    pub fn preview_selected(&mut self) {
        let Some(entry) = self.entries.get(self.selected).cloned() else {
            return;
        };
        match content::entry_bytes(&entry) {
            Ok(bytes) => {
                let bytes: &[u8] = &bytes;
                let kind = match entry.mix_id {
                    Some(_) => {
                        // Try by hinted extension first, then sniff.
                        content::detect_kind(Path::new(&entry.label), bytes)
                    }
                    None => content::detect_kind(&entry.path, bytes),
                };
                let kind = if kind == AssetKind::Unknown {
                    sniff_kind(bytes)
                } else {
                    kind
                };
                // Virtual path for palette search: directory of the archive +
                // entry label (so sibling .PAL lookups work for MIX entries).
                let virt = entry.path.with_file_name(&entry.label);
                match content::load_bytes(&virt, bytes, kind, self.override_pal.as_deref()) {
                    Ok((mut c, warn)) => {
                        if let Content::Animation { playing, .. } = &mut c {
                            *playing = true;
                        }
                        self.content = Some(c);
                        self.warning = warn;
                        self.start_playback();
                        self.status = self
                            .content
                            .as_ref()
                            .map(|c| c.summary())
                            .unwrap_or_default();
                    }
                    Err(e) => {
                        self.status = format!("{}: {e}", entry.label);
                    }
                }
            }
            Err(e) => {
                self.status = format!("{}: {e}", entry.label);
            }
        }
    }

    fn start_playback(&mut self) {
        match &self.content {
            Some(Content::Animation { playing, anim, .. }) if *playing && anim.fps > 0.0 => {
                self.next_tick = Some(Instant::now() + Duration::from_secs_f64(1.0 / anim.fps));
            }
            Some(Content::Shape { .. }) => {
                // Shapes start paused; space toggles.
                self.next_tick = None;
            }
            _ => self.next_tick = None,
        }
    }

    pub fn advance_frame(&mut self, dir: i32) {
        match &mut self.content {
            Some(Content::Shape { shape, frame, .. }) => {
                let n = shape.frame_count() as i64;
                if n > 0 {
                    *frame = ((*frame as i64 + dir as i64).rem_euclid(n)) as usize;
                }
            }
            Some(Content::Animation { anim, frame, .. }) => {
                let n = anim.frames.len() as i64;
                if n > 0 {
                    *frame = ((*frame as i64 + dir as i64).rem_euclid(n)) as usize;
                }
            }
            _ => {}
        }
        if let Some(c) = &self.content {
            self.status = c.summary();
        }
    }

    pub fn toggle_play(&mut self) {
        match &mut self.content {
            Some(Content::Animation { playing, anim, .. }) => {
                *playing = !*playing;
                if *playing && anim.fps > 0.0 {
                    self.next_tick = Some(Instant::now() + Duration::from_secs_f64(1.0 / anim.fps));
                } else {
                    self.next_tick = None;
                }
            }
            Some(Content::Shape { .. }) => {
                // Space on a shape starts/stops ~10 fps stepping.
                if self.next_tick.is_some() {
                    self.next_tick = None;
                } else {
                    self.next_tick = Some(Instant::now() + Duration::from_secs_f64(1.0 / SHAPE_FPS));
                }
            }
            _ => {}
        }
        if let Some(c) = &self.content {
            self.status = c.summary();
        }
    }

    /// Called when the playback timer fires. Returns true if a new tick was
    /// scheduled.
    pub fn on_tick(&mut self, now: Instant) -> bool {
        let due = matches!(self.next_tick, Some(t) if now >= t);
        if !due {
            return false;
        }
        self.advance_frame(1);
        let fps = match &self.content {
            Some(Content::Animation { anim, .. }) => anim.fps,
            Some(Content::Shape { .. }) => SHAPE_FPS,
            _ => 0.0,
        };
        self.next_tick = if fps > 0.0 {
            Some(now + Duration::from_secs_f64(1.0 / fps))
        } else {
            None
        };
        self.next_tick.is_some()
    }

    pub fn move_selection(&mut self, delta: i64) {
        if self.entries.is_empty() {
            return;
        }
        let n = self.entries.len() as i64;
        self.selected = ((self.selected as i64 + delta).rem_euclid(n)) as usize;
    }

    pub fn selection_home(&mut self) {
        self.selected = 0;
    }

    pub fn selection_end(&mut self) {
        self.selected = self.entries.len().saturating_sub(1);
    }

    /// Keep the list viewport showing the selected row.
    pub fn clamp_list_offset(&mut self, visible_rows: usize) {
        if self.selected < self.list_offset {
            self.list_offset = self.selected;
        } else if self.selected >= self.list_offset + visible_rows {
            self.list_offset = self.selected + 1 - visible_rows;
        }
        let max_off = self.entries.len().saturating_sub(visible_rows);
        self.list_offset = self.list_offset.min(max_off);
    }

    /// Set the integer font scale (normalized to 1..=2).
    pub fn set_font_scale(&mut self, scale: u32) {
        self.font_scale = normalize_font_scale(scale);
    }

    /// Toggle font scale 1x to 2x and back. Returns the new scale.
    pub fn toggle_font_scale(&mut self) -> u32 {
        self.font_scale = if self.font_scale >= 2 { 1 } else { 2 };
        self.status = format!("font scale: {}x", self.font_scale);
        self.font_scale
    }

    /// Begin type-to-search over entry labels. Clears any previous
    /// query; selection does not move until text is typed.
    pub fn start_search(&mut self) {
        self.searching = true;
        self.search_query.clear();
        self.status = "/: type to search, Enter next, Esc cancel".to_string();
    }

    /// Cancel search: exit search mode and clear the query. Selection
    /// stays where the last jump left it.
    pub fn cancel_search(&mut self) {
        self.searching = false;
        self.search_query.clear();
        self.status = "search cancelled".to_string();
    }

    fn search_matches(&self) -> Vec<usize> {
        let labels: Vec<String> = self.entries.iter().map(|e| e.label.clone()).collect();
        search_matches(&labels, &self.search_query)
    }

    fn jump_to_search_match(&mut self, after_selected: bool) {
        let matches = self.search_matches();
        if matches.is_empty() {
            self.status = format_search_status(&self.search_query, &matches, self.selected);
            return;
        }
        let target = if after_selected {
            next_search_match(&matches, self.selected)
        } else {
            match_at_or_after(&matches, self.selected)
        };
        if let Some(t) = target {
            self.selected = t;
        }
        self.status = format_search_status(&self.search_query, &matches, self.selected);
    }

    /// Append a typed character while searching and jump to the first
    /// match at or after the current selection (wrapping).
    pub fn search_push(&mut self, ch: char) {
        if !self.searching {
            return;
        }
        self.search_query.push(ch);
        self.jump_to_search_match(false);
    }

    /// Delete the last query character while searching and re-jump.
    pub fn search_backspace(&mut self) {
        if !self.searching {
            return;
        }
        self.search_query.pop();
        if self.search_query.is_empty() {
            self.status = "/: type to search, Enter next, Esc cancel".to_string();
        } else {
            self.jump_to_search_match(false);
        }
    }

    /// Jump to the next match after the current selection (Enter while
    /// searching), wrapping around the list.
    pub fn search_next(&mut self) {
        if !self.searching || self.search_query.is_empty() {
            return;
        }
        self.jump_to_search_match(true);
    }

    /// Handle a left click at window coordinates. Clicking a list row
    /// selects it; clicking the already-selected row (or double-clicking
    /// a row) previews it. Clicking the preview panel toggles play/pause
    /// via [`Viewer::toggle_play`]. Returns true if the click hit either
    /// panel. `last_click` tracks the previous row click for double-click
    /// detection.
    pub fn click_at(
        &mut self,
        layout: &Layout,
        x: f64,
        y: f64,
        now: Instant,
        last_click: &mut Option<(Instant, usize)>,
    ) -> bool {
        if let Some(idx) = list_row_at(layout, self.list_offset, x, y, self.entries.len()) {
            let already_selected = idx == self.selected;
            let double = is_double_click(*last_click, now, idx);
            self.selected = idx;
            *last_click = Some((now, idx));
            if already_selected || double {
                self.preview_selected();
            }
            true
        } else if in_preview(layout, x, y) {
            *last_click = None;
            self.toggle_play();
            true
        } else {
            false
        }
    }

    /// Handle mouse wheel. Choice: wheel always scrolls the asset list
    /// selection when a list is showing, regardless of cursor position.
    /// With no list (single asset open), wheel steps frames instead and
    /// stops playback, mirroring `,`/`.` keys. `accum` carries fractional
    /// notches between events (high-resolution wheels/trackpads).
    pub fn on_wheel(&mut self, delta: MouseScrollDelta, accum: &mut f64) {
        let steps = wheel_selection_steps(accum, delta);
        if steps == 0 {
            return;
        }
        if !self.entries.is_empty() {
            self.move_selection(steps);
        } else {
            self.next_tick = None;
            self.advance_frame(steps.clamp(i32::MIN as i64, i32::MAX as i64) as i32);
        }
    }

    /// Save the current preview as PNG to the cwd.
    pub fn save_png(&mut self) {
        let content = match &self.content {
            Some(c) => c,
            None => {
                self.status = "nothing to save".to_string();
                return;
            }
        };
        let image: cnc_imaging::Image = match content {
            Content::Image { image, .. } => {
                cnc_imaging::Image::from_rgba(image.width, image.height, image.rgba.clone())
                    .expect("image rgba length is w*h*4 by construction")
            }
            Content::Shape { shape, frame, palette, .. } => shape.render(*frame, palette),
            Content::Animation { anim, frame, palette, .. } => {
                let mut rgba = vec![0u8; (anim.width * anim.height * 4) as usize];
                if let Some(f) = anim.frames.get(*frame) {
                    for (i, &idx) in f.iter().enumerate().take(rgba.len() / 4) {
                        let o = i * 4;
                        rgba[o] = palette[idx as usize * 3];
                        rgba[o + 1] = palette[idx as usize * 3 + 1];
                        rgba[o + 2] = palette[idx as usize * 3 + 2];
                        rgba[o + 3] = 255;
                    }
                }
                cnc_imaging::Image::from_rgba(anim.width, anim.height, rgba)
                    .expect("rgba length matches w*h*4 by construction")
            }
            Content::Audio { .. } | Content::Palette { .. } => {
                self.status = "save not supported for this type".to_string();
                return;
            }
        };
        let epoch_millis = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let counter = self.save_counter;
        self.save_counter += 1;
        let name = unique_save_name(epoch_millis, content_slot(content), counter);
        match image.save(Path::new(&name)) {
            Ok(()) => self.status = format!("saved {name}"),
            Err(e) => self.status = format!("save failed: {e}"),
        }
    }

    /// Close the open file (Esc): clear content and list.
    pub fn close(&mut self) {
        self.content = None;
        self.entries.clear();
        self.selected = 0;
        self.list_offset = 0;
        self.open_path = None;
        self.warning = None;
        self.next_tick = None;
        self.searching = false;
        self.search_query.clear();
        self.status = "closed — drop a file or restart with a path".to_string();
    }

    fn status_line2(&self) -> String {
        let counts = if self.entries.is_empty() {
            String::new()
        } else {
            format!("  |  {} items", self.entries.len())
        };
        format!(
            "q quit  Esc close  s save PNG  / search  F2 font scale  Up/Dn/click/wheel navigate  Enter/dbl-click preview  ,/. frame  Left/Right frame (no list)  Space/click-preview play{}",
            counts
        )
    }
}

/// Map a click at (`x`, `y`) to a list entry index, mirroring `draw_list`:
/// row `vi` occupies y in `[list_y + 2 + vi*layout.row_h, +layout.row_h)`. Returns `None`
/// outside the list panel, above/below the visible rows, or past the last
/// entry.
fn list_row_at(layout: &Layout, offset: usize, x: f64, y: f64, entry_count: usize) -> Option<usize> {
    if x < layout.list_x as f64 || x >= (layout.list_x + layout.list_w) as f64 {
        return None;
    }
    let rel = y - (layout.list_y + 2) as f64;
    if rel < 0.0 {
        return None;
    }
    let vi = (rel / layout.row_h as f64) as usize;
    if vi >= layout.list_h_rows {
        return None;
    }
    let idx = offset.checked_add(vi)?;
    (idx < entry_count).then_some(idx)
}

/// True if (`x`, `y`) is inside the preview panel including its border
/// (drawn at `prev_x - 2`, `prev_y - 2` with size `prev_w + 4`).
fn in_preview(layout: &Layout, x: f64, y: f64) -> bool {
    x >= (layout.prev_x - 2) as f64
        && x < (layout.prev_x + layout.prev_w + 2) as f64
        && y >= (layout.prev_y - 2) as f64
        && y < (layout.prev_y + layout.prev_h + 2) as f64
}

/// Double-click: same row clicked again within 500 ms.
fn is_double_click(last: Option<(Instant, usize)>, now: Instant, idx: usize) -> bool {
    match last {
        Some((t, i)) => {
            i == idx
                && matches!(now.checked_duration_since(t), Some(d) if d <= Duration::from_millis(500))
        }
        None => false,
    }
}

/// Convert a wheel event to selection steps (positive = move down).
/// Positive wheel amount means scroll up/away (winit convention, same as
/// depgui zoom), so steps negate it. Fractional notches accumulate in
/// `accum` across events; pixel deltas scale by 50px per notch (as depgui).
fn wheel_selection_steps(accum: &mut f64, delta: MouseScrollDelta) -> i64 {
    let amount = match delta {
        MouseScrollDelta::LineDelta(_, y) => y as f64,
        MouseScrollDelta::PixelDelta(p) => p.y / 50.0,
    };
    *accum += amount;
    let whole = accum.trunc();
    *accum -= whole;
    -(whole as i64)
}

fn content_slot(content: &Content) -> &'static str {
    match content {
        Content::Image { .. } => "image",
        Content::Shape { .. } => "shp",
        Content::Animation { .. } => "anim",
        Content::Audio { .. } => "aud",
        Content::Palette { .. } => "pal",
    }
}

/// Case-insensitive substring search over labels (depview semantics).
/// Empty query matches nothing.
fn search_matches(labels: &[String], query: &str) -> Vec<usize> {
    if query.is_empty() {
        return Vec::new();
    }
    let q = query.to_ascii_lowercase();
    labels
        .iter()
        .enumerate()
        .filter(|(_, label)| label.to_ascii_lowercase().contains(&q))
        .map(|(i, _)| i)
        .collect()
}

/// First match at or after <selected<, wrapping to the first match.
fn match_at_or_after(matches: &[usize], selected: usize) -> Option<usize> {
    matches
        .iter()
        .copied()
        .find(|m| *m >= selected)
        .or_else(|| matches.first().copied())
}

/// First match strictly after <selected<, wrapping to the first match.
fn next_search_match(matches: &[usize], selected: usize) -> Option<usize> {
    matches
        .iter()
        .copied()
        .find(|m| *m > selected)
        .or_else(|| matches.first().copied())
}

/// Status text shown while searching: query plus match count and the
/// 1-based position of the current selection among matches, or a
/// no-match message.
fn format_search_status(query: &str, matches: &[usize], selected: usize) -> String {
    if matches.is_empty() {
        format!("no match for '{}'", query)
    } else {
        let pos = matches.iter().position(|m| *m == selected).map(|p| p + 1).unwrap_or(0);
        format!("/{query}: {pos}/{} matches", matches.len())
    }
}

/// Status after opening a directory scan or MIX archive (GUI-07). Zero
/// assets get a plain explanation instead of a misleading count; the
/// (empty) list still shows.
fn format_open_status(path: &Path, n: usize, is_mix: bool) -> String {
    if n == 0 {
        format!("no known assets in {}", path.display())
    } else if is_mix {
        format!("MIX {}: {} entries — Up/Down select, Enter preview, q quit", path.display(), n)
    } else {
        format!("{}: {} assets — Up/Down select, Enter preview, q quit", path.display(), n)
    }
}

/// Unique PNG save filename: epoch milliseconds plus a monotonic
/// counter, so saves within the same millisecond never collide.
fn unique_save_name(epoch_millis: u128, slot: &str, counter: u64) -> String {
    format!("cncviewer_{epoch_millis}_{slot}_{counter}.png")
}

/// Best-effort magic sniff for entries without a usable extension hint.
fn sniff_kind(bytes: &[u8]) -> AssetKind {
    let by_magic = content::detect_kind(Path::new("x.bin"), bytes);
    if by_magic != AssetKind::Unknown {
        return by_magic;
    }
    if bytes.len() == 768 {
        return AssetKind::Pal;
    }
    if bytes.len() >= 14 {
        let frames = u16::from_le_bytes([bytes[0], bytes[1]]);
        let w = u16::from_le_bytes([bytes[6], bytes[7]]);
        let h = u16::from_le_bytes([bytes[8], bytes[9]]);
        if frames > 0 && w > 0 && h > 0 && w <= 2048 && h <= 2048 {
            return AssetKind::Shp;
        }
    }
    AssetKind::Unknown
}

/// Common C&C asset filenames used to label MIX entries by CRC. Far from
/// complete; unknown entries show as hex ids.
fn common_names() -> Vec<String> {
    let mut names = Vec::new();
    for base in [
        "IDEONS", "SHP", "MOUSE", "HIRET", "LORET", "TRANS", "CHEKLIST", "CONFDLG",
        "SOUND", "VISUDLG", "MAP", "BATTLE", "TEM", "SNO", "INT", "DES",
    ] {
        names.push(format!("{base}.SHP"));
    }
    for base in ["PAL", "TEMPAL", "SNOPAL", "INTPAL", "DESPAL", "UNITTEM", "UNITSNO"] {
        names.push(format!("{base}.PAL"));
    }
    for base in ["INTRO", "TIBERIAN", "LOGO", "MOVIE"] {
        names.push(format!("{base}.VQA"));
    }
    names
}

struct App {
    viewer: Viewer,
    window: Option<AppState>,
    initial_path: Option<PathBuf>,
    ctx: Option<Context<Window>>,
    /// Last cursor position from `CursorMoved` (MouseInput carries none).
    cursor: (f64, f64),
    /// Previous list-row click for double-click detection.
    last_click: Option<(Instant, usize)>,
    /// Fractional wheel notches carried between events.
    wheel_accum: f64,
}

impl App {
    fn status_lines(&self) -> [String; 2] {
        let mut line1 = self.viewer.status.clone();
        if let Some(w) = &self.viewer.warning {
            line1.push_str("  |  ");
            if w.starts_with("warning:") {
                line1.push_str(w);
            } else {
                line1.push_str(&format!("warning: {w}"));
            }
        }
        [line1, self.viewer.status_line2()]
    }

    fn apply_font_scale(&mut self) {
        let scale = self.viewer.font_scale;
        if let Some(state) = &mut self.window {
            let (w, h) = state.size;
            state.layout = Layout::new_with_scale(w as i64, h as i64, scale);
            state.canvas.scale = state.layout.scale;
        }
    }

    fn redraw(&mut self) {
        let (list_rows, mut status1, status2) = {
            let [l1, l2] = self.status_lines();
            let rows = self
                .window
                .as_ref()
                .map(|s| s.layout.list_h_rows)
                .unwrap_or(10);
            self.viewer.clamp_list_offset(rows);
            (rows, l1, l2)
        };
        let (entries, selected, offset, content) = (
            &self.viewer.entries,
            self.viewer.selected,
            self.viewer.list_offset,
            self.viewer.content.as_ref(),
        );
        let Some(state) = &mut self.window else {
            return;
        };
        {
            let s = &mut state.canvas;
            s.clear(render::COLOR_BG);
            draw_status(s, &state.layout, [&status1, &status2]);
            draw_list(s, &state.layout, entries, selected, offset);
            draw_preview(s, &state.layout, content);

            // Push canvas to the framebuffer, scaling if buffer size differs.
            if let Ok(mut buf) = state.surface.buffer_mut() {
                let (bw, bh) = (buf.width().get() as usize, buf.height().get() as usize);
                if bw != s.width || bh != s.height {
                    for y in 0..bh {
                        let sy = y * s.height / bh;
                        for x in 0..bw {
                            let sx = x * s.width / bw;
                            buf[y * bw + x] = s.pixels[sy * s.width + sx];
                        }
                    }
                } else {
                    buf.copy_from_slice(&s.pixels);
                }
                let _ = buf.present();
            }
        }
        let _ = list_rows;
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("cncviewer — C&C asset viewer")
            .with_inner_size(PhysicalSize::new(1024, 640));
        let window = match event_loop.create_window(attrs) {
            Ok(w) => w,
            Err(e) => {
                eprintln!("window creation failed: {e}");
                event_loop.exit();
                return;
            }
        };
        let size = window.inner_size();
        let size = (size.width.max(320), size.height.max(200));
        let arc = std::sync::Arc::new(window);
        let ctx = match Context::new(arc.clone()) {
            Ok(c) => c,
            Err(e) => {
                eprintln!("softbuffer context failed: {e}");
                event_loop.exit();
                return;
            }
        };
        let mut surface = match Surface::new(&ctx, arc.clone()) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("softbuffer surface failed: {e}");
                event_loop.exit();
                return;
            }
        };
        if let Err(e) = surface.resize(
            std::num::NonZeroU32::new(size.0).expect("size clamped nonzero"),
            std::num::NonZeroU32::new(size.1).expect("size clamped nonzero"),
        ) {
            eprintln!("surface resize failed: {e}");
            event_loop.exit();
            return;
        }
        let mut canvas = Canvas::new(size.0 as usize, size.1 as usize);
        let layout = Layout::new_with_scale(size.0 as i64, size.1 as i64, self.viewer.font_scale);
        canvas.scale = layout.scale;
        let win_handle = arc.clone();
        self.window = Some(AppState {
            window: win_handle,
            surface,
            canvas,
            layout,
            size,
        });
        if let Some(p) = self.initial_path.take() {
            self.viewer.open(&p);
        }
        arc.request_redraw();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Destroyed => event_loop.exit(),
            WindowEvent::Resized(size) => {
                let (w, h) = (size.width.max(320), size.height.max(200));
                if let Some(state) = &mut self.window {
                    state.size = (w, h);
                    let _ = state.surface.resize(
                        std::num::NonZeroU32::new(w).expect("size clamped nonzero"),
                        std::num::NonZeroU32::new(h).expect("size clamped nonzero"),
                    );
                    state.canvas = Canvas::new(w as usize, h as usize);
                    state.layout = Layout::new_with_scale(w as i64, h as i64, self.viewer.font_scale);
                    state.canvas.scale = state.layout.scale;
                    state.window.request_redraw();
                }
            }
            WindowEvent::DroppedFile(path) => {
                self.viewer.open(&path);
                self.redraw();
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state != ElementState::Pressed {
                    return;
                }
                self.handle_key(event, event_loop);
                self.redraw();
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (position.x, position.y);
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                self.handle_click();
                self.redraw();
            }
            WindowEvent::MouseWheel { delta, .. } => {
                self.viewer.on_wheel(delta, &mut self.wheel_accum);
                self.redraw();
            }
            WindowEvent::RedrawRequested => {
                self.redraw();
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(t) = self.viewer.next_tick {
            event_loop.set_control_flow(ControlFlow::WaitUntil(t));
        }
    }

    fn new_events(&mut self, event_loop: &ActiveEventLoop, cause: StartCause) {
        if let StartCause::ResumeTimeReached { .. } = cause {
            if self.viewer.on_tick(Instant::now()) {
                self.redraw();
                // next_tick already rescheduled by on_tick
            }
        }
        let _ = event_loop;
    }
}

impl App {
    fn handle_click(&mut self) {
        let (x, y) = self.cursor;
        let Some(state) = &self.window else {
            return;
        };
        self.viewer
            .click_at(&state.layout, x, y, Instant::now(), &mut self.last_click);
    }

    fn handle_key(&mut self, event: winit::event::KeyEvent, event_loop: &ActiveEventLoop) {
        // Physical key codes work on every layout; fall back to logical text.
        let phys = event.physical_key;
        let named = matches!(&event.logical_key, Key::Named(_));
        let key = &event.logical_key;

        let stop_play = |v: &mut Viewer| {
            v.next_tick = None;
        };

        if self.viewer.searching {
            match key {
                Key::Named(NamedKey::Escape) => self.viewer.cancel_search(),
                Key::Named(NamedKey::Enter) => self.viewer.search_next(),
                Key::Named(NamedKey::Backspace) => self.viewer.search_backspace(),
                Key::Character(s) => {
                    for c in s.chars() {
                        if !c.is_control() {
                            self.viewer.search_push(c);
                        }
                    }
                }
                _ => {}
            }
            return;
        }

        match (phys, key) {
            (PhysicalKey::Code(KeyCode::KeyQ), _) => event_loop.exit(),
            (_, Key::Named(NamedKey::Escape)) => self.viewer.close(),
            (PhysicalKey::Code(KeyCode::KeyS), _) => self.viewer.save_png(),
            (PhysicalKey::Code(KeyCode::Slash), _) => self.viewer.start_search(),
            (_, Key::Named(NamedKey::F2)) => {
                self.viewer.toggle_font_scale();
                self.apply_font_scale();
            }

            // Frame step / play controls
            (PhysicalKey::Code(KeyCode::Comma), _) => {
                stop_play(&mut self.viewer);
                self.viewer.advance_frame(-1);
            }
            (PhysicalKey::Code(KeyCode::Period), _) => {
                stop_play(&mut self.viewer);
                self.viewer.advance_frame(1);
            }
            (PhysicalKey::Code(KeyCode::Space), _) => {
                self.viewer.toggle_play();
                // Keep ticking: about_to_wait re-arms from next_tick.
            }

            // List navigation
            (PhysicalKey::Code(KeyCode::ArrowUp), _) => self.viewer.move_selection(-1),
            (PhysicalKey::Code(KeyCode::ArrowDown), _) => self.viewer.move_selection(1),
            (PhysicalKey::Code(KeyCode::PageUp), _) => {
                let rows = self.window.as_ref().map(|s| s.layout.list_h_rows).unwrap_or(10) as i64;
                self.viewer.move_selection(-rows);
            }
            (PhysicalKey::Code(KeyCode::PageDown), _) => {
                let rows = self.window.as_ref().map(|s| s.layout.list_h_rows).unwrap_or(10) as i64;
                self.viewer.move_selection(rows);
            }
            (PhysicalKey::Code(KeyCode::Home), _) => self.viewer.selection_home(),
            (PhysicalKey::Code(KeyCode::End), _) => self.viewer.selection_end(),
            (PhysicalKey::Code(KeyCode::Enter), _) => self.viewer.preview_selected(),

            // Arrows also step frames when no list is showing
            (PhysicalKey::Code(KeyCode::ArrowLeft), _) if self.viewer.entries.is_empty() => {
                stop_play(&mut self.viewer);
                self.viewer.advance_frame(-1);
            }
            (PhysicalKey::Code(KeyCode::ArrowRight), _) if self.viewer.entries.is_empty() => {
                stop_play(&mut self.viewer);
                self.viewer.advance_frame(1);
            }
            _ => {
                let _ = named;
            }
        }
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mut path: Option<PathBuf> = None;
    let mut override_pal: Option<PathBuf> = None;
    let mut font_scale: u32 = 1;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--palette" => {
                override_pal = args.next().map(PathBuf::from);
            }
            "--scale" => {
                let v = args.next().unwrap_or_default();
                match v.parse::<u32>() {
                    Ok(n) if n == 1 || n == 2 => font_scale = n,
                    _ => {
                        eprintln!("invalid --scale value: {v} (expected 1 or 2)");
                        std::process::exit(2);
                    }
                }
            }
            "--help" | "-h" => {
                println!(
                    "usage: cncviewer [path] [--palette <file.pal>] [--scale <1|2>]\n  path: MIX | SHP | VQA | WSA | PCX | TGA | BMP | AUD | PAL | directory
  --scale <1|2>: font scale (default 1; F2 toggles 1x/2x)"
                );
                return;
            }
            other => {
                if path.is_none() {
                    path = Some(PathBuf::from(other));
                } else {
                    eprintln!("unexpected argument: {other}");
                    std::process::exit(2);
                }
            }
        }
    }

    let event_loop = EventLoop::new().expect("event loop creation requires a display (X11/Wayland)");
    let mut viewer = Viewer::new(override_pal);
    viewer.set_font_scale(font_scale);
    let mut app = App {
        viewer,
        window: None,
        initial_path: path,
        ctx: None,
        cursor: (0.0, 0.0),
        last_click: None,
        wheel_accum: 0.0,
    };
    if let Err(e) = event_loop.run_app(&mut app) {
        eprintln!("event loop error: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn tmpdir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cncviewer-app-{}-{}", tag, std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn lcw_literal(data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut start = 0;
        while start < data.len() {
            let n = (data.len() - start).min(0x3F);
            out.push(0x80 | n as u8);
            out.extend_from_slice(&data[start..start + n]);
            start += n;
        }
        out.push(0x80);
        out
    }

    /// Spec-shaped TD SHP: 14-byte header, (frames+2) 8-byte table rows,
    /// LCW frames.
    fn write_shp(path: &Path, frames: usize) {
        let w: u16 = 4;
        let h: u16 = 4;
        let table = 14 + (frames + 2) * 8;
        let mut offsets = Vec::new();
        let mut blobs = Vec::new();
        let mut pos = table;
        let mut pixel_sets = Vec::new();
        for f in 0..frames {
            let pixels: Vec<u8> = (0..(w as usize) * (h as usize))
                .map(|i| if i % 2 == 0 { (f * 8 + i) as u8 } else { 0 })
                .collect();
            let blob = lcw_literal(&pixels);
            offsets.push(pos);
            pos += blob.len();
            blobs.push(blob);
            pixel_sets.push(pixels);
        }
        let mut data: Vec<u8> = Vec::new();
        data.extend_from_slice(&(frames as u16).to_le_bytes());
        data.extend_from_slice(&0u16.to_le_bytes()); // x
        data.extend_from_slice(&0u16.to_le_bytes()); // y
        data.extend_from_slice(&w.to_le_bytes());
        data.extend_from_slice(&h.to_le_bytes());
        data.extend_from_slice(&((w * h) as u16).to_le_bytes()); // delta size
        data.extend_from_slice(&0u16.to_le_bytes()); // flags
        for (i, off) in offsets.iter().enumerate() {
            data.extend_from_slice(&((*off as u32) | (0x80u32 << 24)).to_le_bytes());
            let end = offsets.get(i + 1).copied().unwrap_or(pos);
            data.extend_from_slice(&(end as u32).to_le_bytes());
        }
        data.extend_from_slice(&(pos as u32).to_le_bytes());
        data.extend_from_slice(&0u32.to_le_bytes());
        data.extend_from_slice(&0u32.to_le_bytes());
        data.extend_from_slice(&0u32.to_le_bytes());
        for b in blobs {
            data.extend_from_slice(&b);
        }
        std::fs::write(path, &data).unwrap();
    }

    #[test]
    fn viewer_opens_shape_and_steps_frames() {
        let dir = tmpdir("shp");
        let path = dir.join("t.shp");
        write_shp(&path, 3);
        let mut v = Viewer::new(None);
        v.open(&path);
        match &v.content {
            Some(Content::Shape { shape, frame, .. }) => {
                assert_eq!(shape.frame_count(), 3);
                assert_eq!(*frame, 0);
            }
            other => panic!("expected shape, got {:?}", other.as_ref().map(|c| c.summary())),
        }
        v.advance_frame(1);
        match &v.content {
            Some(Content::Shape { frame, .. }) => assert_eq!(*frame, 1),
            _ => panic!(),
        }
        v.advance_frame(1);
        match &v.content {
            Some(Content::Shape { frame, .. }) => assert_eq!(*frame, 2),
            _ => panic!(),
        }
        v.advance_frame(1); // wraps
        match &v.content {
            Some(Content::Shape { frame, .. }) => assert_eq!(*frame, 0),
            _ => panic!(),
        }
        v.advance_frame(-1); // wraps backwards
        match &v.content {
            Some(Content::Shape { frame, .. }) => assert_eq!(*frame, 2),
            _ => panic!(),
        }
        assert!(v.warning.is_some(), "grayscale warning expected without .pal");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn shape_playback_tick_steps_at_10fps() {
        let dir = tmpdir("tick");
        let path = dir.join("t.shp");
        write_shp(&path, 2);
        let mut v = Viewer::new(None);
        v.open(&path);
        v.toggle_play();
        assert!(v.next_tick.is_some());
        let t0 = Instant::now();
        let stepped = v.on_tick(t0 + Duration::from_millis(150));
        assert!(stepped);
        match &v.content {
            Some(Content::Shape { frame, .. }) => assert_eq!(*frame, 1),
            _ => panic!(),
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn viewer_scans_directory_and_previews_entry() {
        let dir = tmpdir("dir");
        write_shp(&dir.join("a.shp"), 1);
        std::fs::write(dir.join("p.pal"), vec![9u8; 768]).unwrap();
        let mut v = Viewer::new(None);
        v.open(&dir);
        assert_eq!(v.entries.len(), 2);
        // select a.shp (sorted first) and preview
        assert_eq!(v.entries[0].label, "a.shp");
        v.preview_selected();
        match &v.content {
            Some(Content::Shape { shape, .. }) => assert_eq!(shape.frame_count(), 1),
            other => panic!("expected shape, got {:?}", other.as_ref().map(|c| c.summary())),
        }
        assert!(v.warning.is_none(), "sibling p.pal should be found");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn viewer_lists_mix_and_previews_entry() {
        let dir = tmpdir("mix");
        let mix = dir.join("t.mix");
        cnc_mix::create(&mix, &[("DEMO.PAL".to_string(), vec![5u8; 768])]).unwrap();
        let mut v = Viewer::new(None);
        v.open(&mix);
        assert_eq!(v.entries.len(), 1);
        assert!(v.entries[0].label.ends_with(".bin"), "unknown name stays hex: {}", v.entries[0].label);
        v.preview_selected();
        match &v.content {
            Some(Content::Palette { palette, .. }) => assert_eq!(palette[0], 5),
            other => panic!("expected palette, got {:?}", other.as_ref().map(|c| c.summary())),
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn navigation_clamps_and_wraps() {
        let dir = tmpdir("nav");
        write_shp(&dir.join("a.shp"), 1);
        write_shp(&dir.join("b.shp"), 1);
        write_shp(&dir.join("c.shp"), 1);
        let mut v = Viewer::new(None);
        v.open(&dir);
        assert_eq!(v.entries.len(), 3);
        v.move_selection(1);
        assert_eq!(v.selected, 1);
        v.move_selection(-5);
        assert_eq!(v.selected, 2); // wraps
        v.selection_home();
        assert_eq!(v.selected, 0);
        v.selection_end();
        assert_eq!(v.selected, 2);
        v.clamp_list_offset(2);
        assert_eq!(v.list_offset, 1);
        v.selection_home();
        v.clamp_list_offset(2);
        assert_eq!(v.list_offset, 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn esc_closes_and_open_missing_reports() {
        let mut v = Viewer::new(None);
        v.open(Path::new("/definitely/not/here.mix"));
        assert!(v.content.is_none());
        assert!(v.status.contains("not found"));
        let dir = tmpdir("close");
        write_shp(&dir.join("a.shp"), 1);
        v.open(&dir.join("a.shp"));
        assert!(v.content.is_some(), "status: {}", v.status);
        v.close();
        assert!(v.content.is_none());
        assert!(v.entries.is_empty());
        assert!(v.next_tick.is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn save_png_writes_file() {
        let dir = tmpdir("save");
        let path = dir.join("t.shp");
        write_shp(&path, 1);
        let mut v = Viewer::new(None);
        v.open(&path);
        let cwd = std::env::current_dir().unwrap();
        let stamp = format!("cncviewer_test_{}.png", std::process::id());
        // save_png writes to cwd; emulate via direct render+save of current frame
        match &v.content {
            Some(Content::Shape { shape, frame, palette, .. }) => {
                let img = shape.render(*frame, palette);
                img.save(Path::new(&stamp)).unwrap();
            }
            _ => panic!(),
        }
        assert!(Path::new(&stamp).exists());
        std::fs::remove_file(&stamp).unwrap();
        let _ = cwd;
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn status_lines_contain_help() {
        let v = Viewer::new(None);
        let [l1, l2] = App {
            viewer: v,
            window: None,
            initial_path: None,
            ctx: None,
            cursor: (0.0, 0.0),
            last_click: None,
            wheel_accum: 0.0,
        }
        .status_lines();
        assert!(l2.contains("q quit"));
        assert!(l2.contains("s save PNG"));
        assert!(!l1.is_empty());
    }

    #[test]
    fn audio_content_builds_waveform_ready_state() {
        let dir = tmpdir("aud");
        let path = dir.join("s.aud");
        let mut data: Vec<u8> = Vec::new();
        data.extend_from_slice(&8000u16.to_le_bytes());
        data.extend_from_slice(&12u32.to_le_bytes()); // compressed size
        data.extend_from_slice(&4u32.to_le_bytes()); // output bytes
        data.push(0x02); // 16-bit mono
        data.push(0); // PCM
        data.extend_from_slice(&4u16.to_le_bytes());
        data.extend_from_slice(&4u16.to_le_bytes());
        data.extend_from_slice(&0xDEAFu32.to_le_bytes());
        data.extend_from_slice(&[1, 0, 2, 0]);
        std::fs::write(&path, &data).unwrap();
        let mut v = Viewer::new(None);
        v.open(&path);
        match &v.content {
            Some(Content::Audio { audio, .. }) => {
                assert_eq!(audio.sample_rate, 8000);
                assert_eq!(audio.samples.len(), 2);
            }
            other => panic!("expected audio, got {:?}", other.as_ref().map(|c| c.summary())),
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn animation_tick_uses_vqa_fps() {
        let dir = tmpdir("vqa");
        // Tiny FORM/WVQA v1: VQHD + PALT + one VPTZ frame (4x4, all index 0).
        let mut body: Vec<u8> = Vec::new();
        body.extend_from_slice(b"WVQA");
        let mut vqhd = vec![0u8; 42];
        vqhd[0..2].copy_from_slice(&1u16.to_le_bytes()); // version
        vqhd[4..6].copy_from_slice(&1u16.to_le_bytes()); // frames
        vqhd[6..8].copy_from_slice(&4u16.to_le_bytes()); // width
        vqhd[8..10].copy_from_slice(&4u16.to_le_bytes()); // height
        vqhd[10] = 4; // vector width
        vqhd[11] = 4; // vector height
        vqhd[12] = 10; // fps
        vqhd[13] = 1; // partial count
        vqhd[14..16].copy_from_slice(&256u16.to_be_bytes());
        body.extend_from_slice(b"VQHD");
        body.extend_from_slice(&(vqhd.len() as u32).to_be_bytes());
        body.extend_from_slice(&vqhd);
        body.extend_from_slice(b"PALT");
        body.extend_from_slice(&768u32.to_be_bytes());
        body.extend_from_slice(&vec![1u8; 768]);
        // VPTZ: format80 copy 2 zero bytes (4x2 decode buffer needs 2),
        // then EOF. 4x4 vectors use 2 bytes here.
        body.extend_from_slice(b"VPTZ");
        body.extend_from_slice(&4u32.to_be_bytes());
        body.extend_from_slice(&[0x82, 0x00, 0x00, 0x80]);
        let mut data: Vec<u8> = Vec::new();
        data.extend_from_slice(b"FORM");
        data.extend_from_slice(&(body.len() as u32).to_be_bytes());
        data.extend_from_slice(&body);
        let path = dir.join("t.vqa");
        std::fs::write(&path, &data).unwrap();
        let mut v = Viewer::new(None);
        v.open(&path);
        match &v.content {
            Some(Content::Animation { anim, .. }) => {
                assert_eq!(anim.width * anim.height, 16);
                assert!(anim.fps > 0.0);
            }
            other => panic!("expected animation, got {:?} (status {})", other.as_ref().map(|c| c.summary()), v.status),
        }
        assert!(v.next_tick.is_some(), "playing animation schedules ticks");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn list_row_at_maps_y_to_row() {
        let layout = Layout::new(1024, 640);
        // Rows start at list_y + 2, each layout.row_h tall (see draw_list).
        let y0 = (layout.list_y + 2) as f64;
        assert_eq!(list_row_at(&layout, 0, 10.0, y0, 10), Some(0));
        assert_eq!(list_row_at(&layout, 0, 10.0, y0 + layout.row_h as f64 - 0.1, 10), Some(0));
        assert_eq!(list_row_at(&layout, 0, 10.0, y0 + layout.row_h as f64, 10), Some(1));
        assert_eq!(list_row_at(&layout, 5, 10.0, y0, 10), Some(5));
        // Above first row, right of list panel, past last entry, below viewport.
        assert_eq!(list_row_at(&layout, 0, 10.0, y0 - 0.1, 10), None);
        assert_eq!(list_row_at(&layout, 0, layout.list_w as f64, y0, 10), None);
        assert_eq!(list_row_at(&layout, 0, 10.0, y0 + 3.0 * layout.row_h as f64, 3), None);
        let below = y0 + layout.list_h_rows as f64 * layout.row_h as f64;
        assert_eq!(list_row_at(&layout, 0, 10.0, below, 1000), None);
        assert_eq!(list_row_at(&layout, 0, 10.0, y0, 0), None);
    }

    #[test]
    fn in_preview_includes_border() {
        let layout = Layout::new(1024, 640);
        assert!(in_preview(&layout, (layout.prev_x - 2) as f64, (layout.prev_y - 2) as f64));
        assert!(in_preview(&layout, (layout.prev_x + layout.prev_w + 1) as f64, 100.0));
        assert!(!in_preview(&layout, (layout.prev_x - 3) as f64, 100.0));
        assert!(!in_preview(&layout, (layout.prev_x + layout.prev_w + 2) as f64, 100.0));
        assert!(!in_preview(&layout, 500.0, (layout.prev_y - 3) as f64));
    }

    #[test]
    fn double_click_window() {
        let t0 = Instant::now();
        assert!(is_double_click(Some((t0, 2)), t0 + Duration::from_millis(400), 2));
        assert!(!is_double_click(Some((t0, 2)), t0 + Duration::from_millis(600), 2));
        assert!(!is_double_click(Some((t0, 2)), t0 + Duration::from_millis(100), 3));
        assert!(!is_double_click(None, t0, 2));
    }

    #[test]
    fn wheel_steps_sign_and_fractional_accumulation() {
        let mut accum = 0.0;
        // Scroll down (negative amount) moves selection down.
        assert_eq!(wheel_selection_steps(&mut accum, MouseScrollDelta::LineDelta(0.0, -1.0)), 1);
        assert_eq!(wheel_selection_steps(&mut accum, MouseScrollDelta::LineDelta(0.0, 1.0)), -1);
        // Fractional notches accumulate until a whole notch is reached.
        assert_eq!(wheel_selection_steps(&mut accum, MouseScrollDelta::LineDelta(0.0, 0.4)), 0);
        assert_eq!(wheel_selection_steps(&mut accum, MouseScrollDelta::LineDelta(0.0, 0.4)), 0);
        assert_eq!(wheel_selection_steps(&mut accum, MouseScrollDelta::LineDelta(0.0, 0.4)), -1);
        // Pixel deltas: 50px per notch, as in depgui.
        accum = 0.0;
        let px = winit::dpi::PhysicalPosition::new(0.0, -100.0);
        assert_eq!(wheel_selection_steps(&mut accum, MouseScrollDelta::PixelDelta(px)), 2);
    }

    #[test]
    fn click_row_selects_then_previews_and_preview_click_toggles_play() {
        let dir = tmpdir("click");
        write_shp(&dir.join("a.shp"), 1);
        write_shp(&dir.join("b.shp"), 1);
        write_shp(&dir.join("c.shp"), 1);
        let layout = Layout::new(1024, 640);
        let row_y = |vi: usize| (layout.list_y + 2 + vi as i64 * layout.row_h) as f64 + 1.0;
        let mut v = Viewer::new(None);
        v.open(&dir);
        assert_eq!(v.entries.len(), 3);
        let mut last = None;
        let t0 = Instant::now();
        // First click on row 1 selects only.
        assert!(v.click_at(&layout, 10.0, row_y(1), t0, &mut last));
        assert_eq!(v.selected, 1);
        assert!(v.content.is_none());
        // Clicking the already-selected row previews it.
        assert!(v.click_at(&layout, 10.0, row_y(1), t0 + Duration::from_secs(5), &mut last));
        assert!(matches!(v.content, Some(Content::Shape { .. })));
        // Click outside both panels is unhandled.
        assert!(!v.click_at(&layout, 10.0, 5.0, t0, &mut last));
        std::fs::remove_dir_all(&dir).unwrap();

        // Preview click toggles shape playback on/off.
        let dir = tmpdir("clickprev");
        let path = dir.join("t.shp");
        write_shp(&path, 3);
        let mut v = Viewer::new(None);
        v.open(&path);
        assert!(v.next_tick.is_none(), "shapes start paused");
        let mut last = None;
        let (px, py) = ((layout.prev_x + 10) as f64, (layout.prev_y + 10) as f64);
        assert!(v.click_at(&layout, px, py, Instant::now(), &mut last));
        assert!(v.next_tick.is_some(), "preview click starts playback");
        assert!(v.click_at(&layout, px, py, Instant::now(), &mut last));
        assert!(v.next_tick.is_none(), "second preview click pauses");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn wheel_scrolls_list_or_steps_frames_without_list() {
        let dir = tmpdir("wheel");
        write_shp(&dir.join("a.shp"), 1);
        write_shp(&dir.join("b.shp"), 1);
        write_shp(&dir.join("c.shp"), 1);
        let mut v = Viewer::new(None);
        v.open(&dir);
        let mut accum = 0.0;
        v.on_wheel(MouseScrollDelta::LineDelta(0.0, -1.0), &mut accum);
        assert_eq!(v.selected, 1);
        v.on_wheel(MouseScrollDelta::LineDelta(0.0, 1.0), &mut accum);
        assert_eq!(v.selected, 0);
        std::fs::remove_dir_all(&dir).unwrap();

        // No list: wheel steps frames and stops playback.
        let dir = tmpdir("wheelframe");
        let path = dir.join("t.shp");
        write_shp(&path, 3);
        let mut v = Viewer::new(None);
        v.open(&path);
        v.toggle_play();
        assert!(v.next_tick.is_some());
        let mut accum = 0.0;
        v.on_wheel(MouseScrollDelta::LineDelta(0.0, -1.0), &mut accum);
        assert!(v.next_tick.is_none(), "wheel frame step stops playback");
        match &v.content {
            Some(Content::Shape { frame, .. }) => assert_eq!(*frame, 1),
            _ => panic!(),
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn viewer_with_labels(labels: &[&str]) -> Viewer {
        let mut v = Viewer::new(None);
        v.entries = labels
            .iter()
            .map(|label| ListEntry {
                label: label.to_string(),
                path: PathBuf::from(format!("{label}.bin")),
                mix_id: None,
                kind: AssetKind::Unknown,
            })
            .collect();
        v
    }

    #[test]
    fn search_matches_case_insensitive_and_status() {
        let labels = vec!["Alpha.SHP".to_string(), "beta.PAL".to_string(), "ALPHABET.SHP".to_string()];
        assert_eq!(search_matches(&labels, "alpha"), vec![0, 2]);
        assert_eq!(search_matches(&labels, "ALPHA"), vec![0, 2]);
        assert!(search_matches(&labels, "").is_empty());
        assert!(search_matches(&labels, "zzz").is_empty());
        assert_eq!(match_at_or_after(&[0, 2], 1), Some(2));
        assert_eq!(match_at_or_after(&[0, 2], 2), Some(2));
        assert_eq!(match_at_or_after(&[0, 2], 3), Some(0));
        assert_eq!(next_search_match(&[0, 2], 0), Some(2));
        assert_eq!(next_search_match(&[0, 2], 2), Some(0));
        assert_eq!(format_search_status("alpha", &[0, 2], 2), "/alpha: 2/2 matches");
        assert_eq!(format_search_status("zzz", &[], 0), "no match for 'zzz'");
    }

    #[test]
    fn open_status_zero_assets_and_counts() {
        assert_eq!(format_open_status(Path::new("/tmp/empty"), 0, false), "no known assets in /tmp/empty");
        assert_eq!(format_open_status(Path::new("/tmp/empty.mix"), 0, true), "no known assets in /tmp/empty.mix");
        assert_eq!(
            format_open_status(Path::new("/tmp/dir"), 3, false),
            "/tmp/dir: 3 assets — Up/Down select, Enter preview, q quit"
        );
        assert_eq!(
            format_open_status(Path::new("/tmp/a.mix"), 2, true),
            "MIX /tmp/a.mix: 2 entries — Up/Down select, Enter preview, q quit"
        );
    }

    #[test]
    fn viewer_search_typing_jumps_enter_cycles_esc_cancels() {
        let mut v = viewer_with_labels(&["one.SHP", "two.PAL", "three.SHP", "onetwo.PAL"]);
        v.selected = 0;
        v.start_search();
        assert!(v.searching);
        v.search_push('o');
        assert_eq!(v.selected, 0);
        assert_eq!(v.status, "/o: 1/3 matches");
        v.search_next();
        assert_eq!(v.selected, 1);
        assert_eq!(v.status, "/o: 2/3 matches");
        v.search_next();
        assert_eq!(v.selected, 3);
        v.search_next();
        assert_eq!(v.selected, 0);
        v.search_push('n');
        assert_eq!(v.selected, 0);
        assert_eq!(v.status, "/on: 1/2 matches");
        v.search_next();
        assert_eq!(v.selected, 3);
        v.search_backspace();
        assert_eq!(v.search_query, "o");
        assert_eq!(v.selected, 3);
        v.search_push('z');
        assert_eq!(v.selected, 3);
        assert_eq!(v.status, "no match for 'oz'");
        v.cancel_search();
        assert!(!v.searching);
        assert!(v.search_query.is_empty());
    }

    #[test]
    fn unique_save_name_no_collision_same_ms() {
        let a = unique_save_name(1700000000000, "shp", 0);
        let b = unique_save_name(1700000000000, "shp", 1);
        assert_ne!(a, b);
        assert_eq!(a, "cncviewer_1700000000000_shp_0.png");
        assert_ne!(a, unique_save_name(1700000000000, "anim", 0));
    }

    #[test]
    fn font_scale_toggle_and_set() {
        let mut v = Viewer::new(None);
        assert_eq!(v.font_scale, 1);
        assert_eq!(v.toggle_font_scale(), 2);
        assert!(v.status.contains("2x"));
        assert_eq!(v.toggle_font_scale(), 1);
        v.set_font_scale(9);
        assert_eq!(v.font_scale, 2);
        v.set_font_scale(0);
        assert_eq!(v.font_scale, 1);
    }

    #[test]
    fn footer_hints_and_warning_prefix() {
        let mut v = Viewer::new(None);
        v.warning = Some("no palette found; using grayscale ramp".to_string());
        let [l1, l2] = App {
            viewer: v,
            window: None,
            initial_path: None,
            ctx: None,
            cursor: (0.0, 0.0),
            last_click: None,
            wheel_accum: 0.0,
        }
        .status_lines();
        assert!(l1.contains("warning: no palette found"), "{l1}");
        assert!(l2.contains(",/. frame"), "{l2}");
        assert!(l2.contains("Left/Right frame (no list)"), "{l2}");
        assert!(l2.contains("/ search"), "{l2}");
        assert!(l2.contains("F2 font scale"), "{l2}");
    }
}
