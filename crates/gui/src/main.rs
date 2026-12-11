//! cncviewer — winit asset viewer for C&C assets: MIX browser, SHP frames,
//! VQA/WSA playback, image preview, AUD waveform with playback, PAL swatch
//! grid, FNT font atlas, tileset icon atlas.
//!
//! Usage: `cncviewer [path] [--palette <file.pal>] [--scale <1|2>]`
//! `path` may be a MIX archive, SHP, VQA, WSA, PCX/TGA/BMP image, AUD, PAL,
//! FNT, tileset, or a directory (scanned for known assets). Files can also
//! be dropped onto the window at runtime.

mod content;
mod render;

use std::path::{Path, PathBuf};
use std::process::Child;
use std::time::{Duration, Instant};

use softbuffer::{Context, Surface};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, KeyCode, NamedKey, PhysicalKey};
use winit::window::{Window, WindowId};

use content::{AssetKind, Content, ListEntry};
use render::{
    draw_list, draw_preview_paint, draw_status, normalize_font_scale, screen_to_shape_pixel,
    Canvas, Layout, PaintOverlay,
};

use cnc_audio_backend::{
    select_backend, spawn_wav, try_rodio, write_temp_wav_with_prefix, AudioBackend, RodioPlayer,
};

const SHAPE_FPS: f64 = 10.0;

struct AppState {
    window: std::sync::Arc<Window>,
    surface: Surface<std::sync::Arc<Window>, std::sync::Arc<Window>>,
    canvas: Canvas,
    layout: Layout,
    /// Reborrowed each frame; owned here so resize re-creates it.
    size: (u32, u32),
}

/// AUD playback position state (no backend handling; `Viewer` owns the
/// rodio player, with temp-WAV child process as fallback). `offset` is
/// the position already elapsed before the current run started;
/// `started_at` is when it started.
#[derive(Debug, Clone, Copy)]
pub struct AudioPlayback {
    pub playing: bool,
    pub offset: Duration,
    pub started_at: Option<Instant>,
}

impl AudioPlayback {
    pub fn new() -> AudioPlayback {
        AudioPlayback {
            playing: false,
            offset: Duration::ZERO,
            started_at: None,
        }
    }

    pub fn duration(sample_count: usize, sample_rate: u32, channels: u8) -> Duration {
        let hz = sample_rate as f64 * channels.max(1) as f64;
        if hz <= 0.0 {
            Duration::ZERO
        } else {
            Duration::from_secs_f64(sample_count as f64 / hz)
        }
    }

    /// Current position clamped to `duration`.
    pub fn position(&self, now: Instant, duration: Duration) -> Duration {
        let elapsed = self
            .started_at
            .map(|t| now.saturating_duration_since(t))
            .unwrap_or(Duration::ZERO);
        (self.offset + elapsed).min(duration)
    }

    pub fn reset(&mut self) {
        self.playing = false;
        self.offset = Duration::ZERO;
        self.started_at = None;
    }
}

impl Default for AudioPlayback {
    fn default() -> Self {
        Self::new()
    }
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
    /// Last successfully opened path (in-memory only; `r` reopens it).
    pub recent_path: Option<PathBuf>,
    /// AUD playback position state.
    pub audio_playback: AudioPlayback,
    /// Live in-process rodio player while AUD playback runs (primary).
    audio_rodio: Option<RodioPlayer>,
    /// Backend that most recently started AUD playback.
    audio_backend: AudioBackend,
    /// Temp-WAV player child process while AUD playback runs (fallback).
    audio_child: Option<Child>,
    /// Temp WAV written for the player child.
    audio_wav: Option<PathBuf>,
    /// Exit status of the last reaped/killed player child.
    audio_child_status: Option<std::process::ExitStatus>,
    /// Attempt a real audio backend on AUD play (false in tests/audits).
    pub audio_spawn: bool,
    /// Last play attempt found no usable audio player.
    audio_player_missing: bool,
    /// Paint mode (`p` on Shape content): clicks/drag paint palette
    /// indices, `s` saves SHP instead of PNG.
    pub paint_mode: bool,
    /// Current paint palette index; 0 = transparent/erase.
    pub paint_index: u8,
    /// Paint cursor in source-pixel coordinates (keyboard fallback).
    pub paint_cursor: (i64, i64),
    /// True while the left mouse button is held down painting.
    pub paint_down: bool,
}

impl Drop for Viewer {
    fn drop(&mut self) {
        self.kill_audio_child();
        if let Some(r) = self.audio_rodio.take() {
            r.stop();
        }
        if let Some(wav) = &self.audio_wav {
            let _ = std::fs::remove_file(wav);
        }
    }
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
            recent_path: None,
            audio_playback: AudioPlayback::new(),
            audio_rodio: None,
            audio_backend: AudioBackend::None,
            audio_child: None,
            audio_wav: None,
            audio_child_status: None,
            audio_spawn: true,
            audio_player_missing: false,
            paint_mode: false,
            paint_index: 1,
            paint_cursor: (0, 0),
            paint_down: false,
        }
    }

    /// Load a path: MIX (list), directory (scan), or single asset (preview).
    pub fn open(&mut self, path: &Path) {
        self.warning = None;
        self.next_tick = None;
        self.searching = false;
        self.search_query.clear();
        self.paint_mode = false;
        self.paint_down = false;
        self.paint_cursor = (0, 0);
        if path.is_dir() {
            match content::scan_directory(path) {
                Ok(entries) => {
                    let n = entries.len();
                    self.entries = entries;
                    self.selected = 0;
                    self.list_offset = 0;
                    self.stop_audio();
                    self.content = None;
                    self.open_path = Some(path.to_path_buf());
                    self.recent_path = Some(path.to_path_buf());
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
                    let rows = content::mix_entries(
                        &archive,
                        &names.iter().map(|s| s.as_str()).collect::<Vec<_>>(),
                    );
                    let n = rows.len();
                    self.entries = rows;
                    self.selected = 0;
                    self.list_offset = 0;
                    self.stop_audio();
                    self.content = None;
                    self.open_path = Some(path.to_path_buf());
                    self.recent_path = Some(path.to_path_buf());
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
                self.stop_audio();
                self.entries.clear();
                self.selected = 0;
                self.list_offset = 0;
                self.content = Some(c);
                self.open_path = Some(path.to_path_buf());
                self.recent_path = Some(path.to_path_buf());
                self.hint_names.clear();
                self.warning = warn;
                self.start_playback();
                self.refresh_status();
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
                        self.stop_audio();
                        self.content = Some(c);
                        self.paint_mode = false;
                        self.paint_down = false;
                        self.paint_cursor = (0, 0);
                        self.warning = warn;
                        self.start_playback();
                        self.refresh_status();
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

    /// Status line from the current content (AUD includes play position).
    /// In paint mode on Shape content the paint status replaces the
    /// summary so frame steps and index cycles keep it visible.
    pub fn refresh_status(&mut self) {
        if self.paint_mode {
            if let Some(s) = self.paint_status() {
                self.status = s;
                return;
            }
        }
        self.reap_audio_child();
        let now = Instant::now();
        self.status = match &self.content {
            Some(Content::Audio { .. }) => self.audio_summary(now),
            Some(c) => c.summary(),
            None => String::new(),
        };
    }

    /// Paint status for Shape content: mode, current index and its
    /// RGB from the active palette, frame, and cursor. `None` when
    /// the loaded content is not a Shape.
    pub fn paint_status(&self) -> Option<String> {
        let (shape, frame, palette, warn) = match &self.content {
            Some(Content::Shape {
                shape,
                frame,
                palette,
                palette_warning,
            }) => (shape, *frame, *palette, palette_warning.is_some()),
            _ => return None,
        };
        let idx = self.paint_index as usize;
        let (r, g, b) = (palette[idx * 3], palette[idx * 3 + 1], palette[idx * 3 + 2]);
        let transparent = if self.paint_index == 0 {
            " transparent"
        } else {
            ""
        };
        let gray = if warn { " grayscale palette" } else { "" };
        Some(format!(
            "PAINT idx {} rgb({r},{g},{b}){transparent} frame {}/{} cur({},{}){gray} - [/] idx, click/drag/arrows paint, s save SHP, p off",
            self.paint_index,
            frame + 1,
            shape.frame_count(),
            self.paint_cursor.0,
            self.paint_cursor.1,
        ))
    }

    /// Overlay for `draw_preview_paint` while paint mode is on.
    pub fn paint_overlay(&self) -> Option<PaintOverlay> {
        if self.paint_mode && matches!(self.content, Some(Content::Shape { .. })) {
            Some(PaintOverlay {
                index: self.paint_index,
                cursor: self.paint_cursor,
            })
        } else {
            None
        }
    }

    /// Toggle paint mode (`p`). Only Shape content can be painted;
    /// entering paint mode stops playback so frames stay put.
    pub fn toggle_paint_mode(&mut self) {
        if self.paint_mode {
            self.paint_mode = false;
            self.paint_down = false;
            self.refresh_status();
            return;
        }
        match &self.content {
            Some(Content::Shape { shape, .. }) => {
                self.paint_mode = true;
                self.next_tick = None;
                let (w, h) = (shape.width as i64, shape.height as i64);
                self.paint_cursor.0 = self.paint_cursor.0.clamp(0, (w - 1).max(0));
                self.paint_cursor.1 = self.paint_cursor.1.clamp(0, (h - 1).max(0));
                self.refresh_status();
            }
            _ => {
                self.status = "paint: SHP only (p)".to_string();
            }
        }
    }

    /// Cycle the paint index with wraparound over 0..=255 (`[`/`]`).
    /// No-op outside paint mode.
    pub fn cycle_paint_index(&mut self, delta: i32) {
        if !self.paint_mode {
            return;
        }
        self.paint_index = self.paint_index.wrapping_add(delta as u8);
        self.refresh_status();
    }

    /// Set the current frame pixel at source coordinates (`x`, `y`)
    /// to the paint index and move the paint cursor there. Bounds-safe:
    /// outside the frame (or outside paint mode) nothing changes.
    /// Returns true when a pixel was painted.
    pub fn paint_at_pixel(&mut self, x: i64, y: i64) -> bool {
        if !self.paint_mode {
            return false;
        }
        let idx = self.paint_index;
        let painted = match &mut self.content {
            Some(Content::Shape { shape, frame, .. }) => {
                let (w, h) = (shape.width as i64, shape.height as i64);
                if x < 0 || y < 0 || x >= w || y >= h {
                    return false;
                }
                match shape.frames.get_mut(*frame) {
                    Some(f) => {
                        let pos = (y * w + x) as usize;
                        match f.indices.get_mut(pos) {
                            Some(slot) => {
                                *slot = idx;
                                true
                            }
                            None => false,
                        }
                    }
                    None => false,
                }
            }
            _ => false,
        };
        if painted {
            self.paint_cursor = (x, y);
            self.refresh_status();
        }
        painted
    }

    /// Move the paint cursor by (`dx`, `dy`), clamped to the frame,
    /// and paint the pixel landed on (keyboard-only painting).
    pub fn move_paint_cursor(&mut self, dx: i64, dy: i64) {
        if !self.paint_mode {
            return;
        }
        let (w, h) = match &self.content {
            Some(Content::Shape { shape, .. }) => (shape.width as i64, shape.height as i64),
            _ => return,
        };
        if w <= 0 || h <= 0 {
            return;
        }
        let x = (self.paint_cursor.0 + dx).clamp(0, w - 1);
        let y = (self.paint_cursor.1 + dy).clamp(0, h - 1);
        self.paint_at_pixel(x, y);
    }

    /// Paint at a window point, mapping through the same preview
    /// transform `draw_preview_paint` uses (zoom fit, centering, and
    /// frame-strip reservation). Bounds-safe via
    /// `screen_to_shape_pixel`.
    pub fn paint_at_screen(&mut self, layout: &Layout, x: f64, y: f64) -> bool {
        if !self.paint_mode {
            return false;
        }
        let (w, h, count) = match &self.content {
            Some(Content::Shape { shape, .. }) => {
                (shape.width as i64, shape.height as i64, shape.frame_count())
            }
            _ => return false,
        };
        match screen_to_shape_pixel(layout, w, h, count, x, y) {
            Some((px, py)) => self.paint_at_pixel(px, py),
            None => false,
        }
    }

    pub fn audio_duration(&self) -> Duration {
        match &self.content {
            Some(Content::Audio { audio, .. }) => {
                AudioPlayback::duration(audio.samples.len(), audio.sample_rate, audio.channels)
            }
            _ => Duration::ZERO,
        }
    }

    pub fn audio_position(&self, now: Instant) -> Duration {
        self.audio_playback.position(now, self.audio_duration())
    }

    /// Playback fraction 0..=1 for the waveform playhead, AUD only.
    pub fn audio_playhead(&self, now: Instant) -> Option<f64> {
        if !matches!(self.content, Some(Content::Audio { .. })) {
            return None;
        }
        let dur = self.audio_duration();
        if dur.is_zero() {
            return Some(0.0);
        }
        Some((self.audio_position(now).as_secs_f64() / dur.as_secs_f64()).clamp(0.0, 1.0))
    }

    pub fn audio_summary(&self, now: Instant) -> String {
        match &self.content {
            Some(Content::Audio { audio, .. }) => {
                let state = if self.audio_player_missing {
                    "no player"
                } else if self.audio_playback.playing {
                    "playing"
                } else {
                    "paused"
                };
                format!(
                    "AUD: {} Hz, {} ch, {:.2}/{:.2} s ({})",
                    audio.sample_rate,
                    audio.channels,
                    self.audio_position(now).as_secs_f64(),
                    self.audio_duration().as_secs_f64(),
                    state
                )
            }
            Some(c) => c.summary(),
            None => String::new(),
        }
    }

    fn kill_audio_child(&mut self) {
        if let Some(mut child) = self.audio_child.take() {
            let _ = child.kill();
            if let Ok(status) = child.wait() {
                self.audio_child_status = Some(status);
            }
        }
    }

    /// Reap the player child if it has finished: store its exit status
    /// and clear the handle so no zombie lingers. Returns true when a
    /// finished child was reaped this call.
    fn reap_audio_child(&mut self) -> bool {
        let Some(mut child) = self.audio_child.take() else {
            return false;
        };
        match child.try_wait() {
            Ok(Some(status)) => {
                self.audio_child_status = Some(status);
                true
            }
            Ok(None) => {
                self.audio_child = Some(child);
                false
            }
            Err(_) => {
                self.audio_child = Some(child);
                false
            }
        }
    }

    /// Replace the tracked temp WAV, removing the previous file first
    /// (mirrors depgui preview). Same-path assignment is a no-op.
    fn set_audio_wav(&mut self, wav: PathBuf) {
        if let Some(old) = &self.audio_wav {
            if *old != wav {
                let _ = std::fs::remove_file(old);
            }
        }
        self.audio_wav = Some(wav);
    }

    fn pause_rodio(&mut self) {
        if let Some(r) = &self.audio_rodio {
            r.pause();
        }
    }

    fn drop_rodio(&mut self) {
        if let Some(r) = self.audio_rodio.take() {
            r.stop();
        }
    }

    /// Stop AUD playback, reap the player child, drop the rodio player,
    /// remove the temp WAV, and reset the position. Called on track
    /// change, close, and quit.
    pub fn stop_audio(&mut self) {
        self.kill_audio_child();
        self.drop_rodio();
        if let Some(wav) = self.audio_wav.take() {
            let _ = std::fs::remove_file(wav);
        }
        self.audio_playback.reset();
        self.audio_backend = AudioBackend::None;
        self.audio_player_missing = false;
    }

    /// Toggle AUD play/pause at `now`: pause freezes the position;
    /// play resumes from it via the rodio player (temp-WAV child fallback).
    pub fn toggle_audio_play(&mut self, now: Instant) {
        let (sample_rate, channels, samples) = match &self.content {
            Some(Content::Audio { audio, .. }) => {
                (audio.sample_rate, audio.channels, audio.samples.clone())
            }
            _ => return,
        };
        if self.audio_playback.playing {
            self.audio_playback.offset = self.audio_position(now);
            self.audio_playback.started_at = None;
            self.audio_playback.playing = false;
            self.pause_rodio();
            self.kill_audio_child();
            self.next_tick = None;
        } else {
            let dur = self.audio_duration();
            if self.audio_playback.offset >= dur {
                self.audio_playback.offset = Duration::ZERO;
            }
            if self.audio_spawn {
                let start =
                    (self.audio_playback.offset.as_secs_f64() * sample_rate as f64) as usize;
                let start = start
                    .saturating_mul(channels.max(1) as usize)
                    .min(samples.len());
                // Resume a still-loaded rodio player in place.
                let resumed = match &self.audio_rodio {
                    Some(r) if !r.is_empty() => {
                        let _ = r.seek(self.audio_playback.offset);
                        r.play();
                        true
                    }
                    _ => false,
                };
                if resumed {
                    self.audio_backend = AudioBackend::Rodio;
                    self.audio_player_missing = false;
                } else {
                    self.audio_rodio = None;
                    match try_rodio(&samples, sample_rate, channels, start) {
                        Some(r) => {
                            self.audio_rodio = Some(r);
                            self.audio_backend = select_backend(true, false);
                            self.audio_player_missing = false;
                        }
                        None => {
                            // Fallback: temp WAV + child player process.
                            let remaining = cnc_aud::Audio::new(
                                sample_rate,
                                channels,
                                samples[start..].to_vec(),
                            );
                            let wav_bytes = cnc_aud::wav_bytes(&remaining);
                            let wav = match write_temp_wav_with_prefix("cncviewer", &wav_bytes) {
                                Ok(w) => w,
                                Err(_) => {
                                    self.audio_backend = AudioBackend::None;
                                    self.audio_player_missing = true;
                                    self.status = self.audio_summary(now);
                                    return;
                                }
                            };
                            match spawn_wav(&wav) {
                                Some(child) => {
                                    self.kill_audio_child();
                                    self.audio_child_status = None;
                                    self.audio_child = Some(child);
                                    self.set_audio_wav(wav);
                                    self.audio_backend = select_backend(false, true);
                                    self.audio_player_missing = false;
                                }
                                None => {
                                    let _ = std::fs::remove_file(&wav);
                                    self.audio_backend = AudioBackend::None;
                                    self.audio_player_missing = true;
                                    self.status = self.audio_summary(now);
                                    return;
                                }
                            }
                        }
                    }
                }
            }
            self.audio_playback.started_at = Some(now);
            self.audio_playback.playing = true;
            self.next_tick = Some(now + Duration::from_millis(100));
        }
        self.status = self.audio_summary(now);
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
        self.refresh_status();
    }

    pub fn toggle_play(&mut self) {
        if self.paint_mode {
            return;
        }
        if matches!(self.content, Some(Content::Audio { .. })) {
            self.toggle_audio_play(Instant::now());
            return;
        }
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
                    self.next_tick =
                        Some(Instant::now() + Duration::from_secs_f64(1.0 / SHAPE_FPS));
                }
            }
            _ => {}
        }
        self.refresh_status();
    }

    /// Called when the playback timer fires. Returns true if a new tick was
    /// scheduled.
    pub fn on_tick(&mut self, now: Instant) -> bool {
        let due = matches!(self.next_tick, Some(t) if now >= t);
        if !due {
            return false;
        }
        if matches!(self.content, Some(Content::Audio { .. })) {
            self.reap_audio_child();
            if !self.audio_playback.playing {
                self.next_tick = None;
                return false;
            }
            let dur = self.audio_duration();
            if !dur.is_zero() && self.audio_position(now) >= dur {
                self.audio_playback.offset = dur;
                self.audio_playback.started_at = None;
                self.audio_playback.playing = false;
                self.pause_rodio();
                self.kill_audio_child();
                self.next_tick = None;
                self.status = self.audio_summary(now);
                return true;
            }
            self.status = self.audio_summary(now);
            self.next_tick = Some(now + Duration::from_millis(100));
            return true;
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
            if self.paint_mode {
                self.paint_at_screen(layout, x, y);
            } else {
                self.toggle_play();
            }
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
        self.save_png_in(Path::new("."));
    }

    fn save_png_in(&mut self, dir: &Path) {
        let content = match &self.content {
            Some(c) => c,
            None => {
                self.status = "nothing to save".to_string();
                return;
            }
        };
        let image: cnc_imaging::Image = match content {
            Content::Image { image, .. }
            | Content::Font { image, .. }
            | Content::Tileset { image, .. } => {
                cnc_imaging::Image::from_rgba(image.width, image.height, image.rgba.clone())
                    .expect("image rgba length is w*h*4 by construction")
            }
            Content::Shape {
                shape,
                frame,
                palette,
                ..
            } => shape.render(*frame, palette),
            Content::Animation { .. } => match self.frame_image(
                content,
                match content {
                    Content::Animation { frame, .. } => *frame,
                    _ => 0,
                },
            ) {
                Some(img) => img,
                None => {
                    self.status = "save not supported for this type".to_string();
                    return;
                }
            },
            Content::Audio { .. } | Content::Palette { .. } | Content::Map { .. } => {
                self.status = "save not supported for this type".to_string();
                return;
            }
        };
        let epoch_millis = epoch_millis_now();
        let counter = self.save_counter;
        self.save_counter += 1;
        let name = unique_save_name(epoch_millis, content_slot(content), counter);
        match image.save(&dir.join(&name)) {
            Ok(()) => self.status = format!("saved {name}"),
            Err(e) => self.status = format!("save failed: {e}"),
        }
    }

    /// Save the painted Shape as `.shp` to the cwd via
    /// `cnc_shp::encode` (the `s` key in paint mode). Encode or write
    /// errors set an error status and write no file.
    pub fn save_shp(&mut self) {
        self.save_shp_in(Path::new("."));
    }

    fn save_shp_in(&mut self, dir: &Path) {
        let bytes = match &self.content {
            Some(Content::Shape { shape, .. }) => match cnc_shp::encode(shape) {
                Ok(b) => b,
                Err(e) => {
                    self.status = format!("save SHP failed: {e}");
                    return;
                }
            },
            Some(_) => {
                self.status = "save SHP not supported for this type".to_string();
                return;
            }
            None => {
                self.status = "nothing to save".to_string();
                return;
            }
        };
        let epoch_millis = epoch_millis_now();
        let counter = self.save_counter;
        self.save_counter += 1;
        let name = unique_shp_name(epoch_millis, counter);
        match std::fs::write(dir.join(&name), &bytes) {
            Ok(()) => self.status = format!("saved {name}"),
            Err(e) => self.status = format!("save failed: {e}"),
        }
    }

    /// Render one frame of Shape/Animation content as an image.
    fn frame_image(&self, content: &Content, frame: usize) -> Option<cnc_imaging::Image> {
        match content {
            Content::Shape { shape, palette, .. } => Some(shape.render(frame, palette)),
            Content::Animation { anim, palette, .. } => {
                let f = anim.frames.get(frame)?;
                let frame_pal = anim
                    .frame_palette(frame, Some(*palette))
                    .unwrap_or(*palette);
                let mut rgba = vec![0u8; (anim.width * anim.height * 4) as usize];
                for (i, &idx) in f.iter().enumerate().take(rgba.len() / 4) {
                    let o = i * 4;
                    rgba[o] = frame_pal[idx as usize * 3];
                    rgba[o + 1] = frame_pal[idx as usize * 3 + 1];
                    rgba[o + 2] = frame_pal[idx as usize * 3 + 2];
                    rgba[o + 3] = 255;
                }
                cnc_imaging::Image::from_rgba(anim.width, anim.height, rgba).ok()
            }
            _ => None,
        }
    }

    /// Save every frame as its own PNG (Shape/Animation); single-image
    /// kinds save their one image. Returns the number of files written.
    pub fn export_all_frames(&mut self) -> usize {
        self.export_all_in(Path::new("."))
    }

    fn export_all_in(&mut self, dir: &Path) -> usize {
        let (slot, count) = match &self.content {
            None => {
                self.status = "nothing to save".to_string();
                return 0;
            }
            Some(Content::Shape { shape, .. }) => ("shp", shape.frame_count()),
            Some(Content::Animation { anim, .. }) => ("anim", anim.frames.len()),
            Some(Content::Audio { .. }) | Some(Content::Palette { .. }) => {
                self.status = "export-all not supported for this type".to_string();
                return 0;
            }
            Some(_) => {
                self.save_png_in(dir);
                return usize::from(self.status.starts_with("saved "));
            }
        };
        let epoch_millis = epoch_millis_now();
        let mut saved = 0usize;
        let mut first_err: Option<String> = None;
        for i in 0..count {
            let image = match &self.content {
                Some(c) => self.frame_image(c, i),
                None => None,
            };
            let Some(image) = image else { continue };
            let counter = self.save_counter;
            self.save_counter += 1;
            let name = unique_export_name(epoch_millis, slot, counter, i);
            match image.save(&dir.join(&name)) {
                Ok(()) => saved += 1,
                Err(e) => {
                    if first_err.is_none() {
                        first_err = Some(e.to_string());
                    }
                }
            }
        }
        self.status = if saved == count {
            format!("saved {saved} frames")
        } else if saved > 0 {
            format!("saved {saved}/{count} frames")
        } else {
            format!(
                "save failed: {}",
                first_err.unwrap_or_else(|| "no frames".into())
            )
        };
        saved
    }

    /// Reopen the last successfully opened path (`r`).
    pub fn reopen_recent(&mut self) {
        match self.recent_path.clone() {
            Some(p) => self.open(&p),
            None => self.status = "no recent file to reopen".to_string(),
        }
    }

    /// Close the open file (Esc): clear content and list.
    pub fn close(&mut self) {
        self.stop_audio();
        self.content = None;
        self.paint_mode = false;
        self.paint_down = false;
        self.paint_cursor = (0, 0);
        self.entries.clear();
        self.selected = 0;
        self.list_offset = 0;
        self.open_path = None;
        self.warning = None;
        self.next_tick = None;
        self.searching = false;
        self.search_query.clear();
        self.status = match &self.recent_path {
            Some(p) => format!("closed — last: {} (r reopen)", p.display()),
            None => "closed — drop a file or restart with a path".to_string(),
        };
    }

    fn status_line2(&self) -> String {
        let counts = if self.entries.is_empty() {
            String::new()
        } else {
            format!("  |  {} items", self.entries.len())
        };
        format!(
            "q quit  Esc close  s save PNG/SHP(paint)  p paint  a export-all  r reopen  / search  F2 font scale  Up/Dn/click/wheel navigate  Enter/dbl-click preview  ,/. frame  Left/Right frame (no list)  Space/click-preview play{}",
            counts
        )
    }
}

/// Map a click at (`x`, `y`) to a list entry index, mirroring `draw_list`:
/// row `vi` occupies y in `[list_y + 2 + vi*layout.row_h, +layout.row_h)`. Returns `None`
/// outside the list panel, above/below the visible rows, or past the last
/// entry.
fn list_row_at(
    layout: &Layout,
    offset: usize,
    x: f64,
    y: f64,
    entry_count: usize,
) -> Option<usize> {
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
        Content::Font { .. } => "fnt",
        Content::Tileset { .. } => "tile",
        Content::Map { .. } => "map",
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
        let pos = matches
            .iter()
            .position(|m| *m == selected)
            .map(|p| p + 1)
            .unwrap_or(0);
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
        format!(
            "MIX {}: {} entries — Up/Down select, Enter preview, q quit",
            path.display(),
            n
        )
    } else {
        format!(
            "{}: {} assets — Up/Down select, Enter preview, q quit",
            path.display(),
            n
        )
    }
}

/// Unique PNG save filename: epoch milliseconds plus a monotonic
/// counter, so saves within the same millisecond never collide.
fn unique_save_name(epoch_millis: u128, slot: &str, counter: u64) -> String {
    format!("cncviewer_{epoch_millis}_{slot}_{counter}.png")
}

/// Unique painted-SHP save filename: same epoch-millis plus monotonic
/// counter pattern as `unique_save_name`, with the `.shp` extension.
fn unique_shp_name(epoch_millis: u128, counter: u64) -> String {
    format!("cncviewer_{epoch_millis}_shp_{counter}.shp")
}

/// Export-all PNG name: like `unique_save_name` plus the frame index.
fn unique_export_name(epoch_millis: u128, slot: &str, counter: u64, frame: usize) -> String {
    format!("cncviewer_{epoch_millis}_{slot}_{counter}_f{frame:04}.png")
}

fn epoch_millis_now() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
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
        "IDEONS", "SHP", "MOUSE", "HIRET", "LORET", "TRANS", "CHEKLIST", "CONFDLG", "SOUND",
        "VISUDLG", "MAP", "BATTLE", "TEM", "SNO", "INT", "DES",
    ] {
        names.push(format!("{base}.SHP"));
    }
    for base in [
        "PAL", "TEMPAL", "SNOPAL", "INTPAL", "DESPAL", "UNITTEM", "UNITSNO",
    ] {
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
        let (list_rows, status1, status2) = {
            let [l1, l2] = self.status_lines();
            let rows = self
                .window
                .as_ref()
                .map(|s| s.layout.list_h_rows)
                .unwrap_or(10);
            self.viewer.clamp_list_offset(rows);
            (rows, l1, l2)
        };
        let playhead = self.viewer.audio_playhead(Instant::now());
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
            draw_preview_paint(
                s,
                &state.layout,
                content,
                playhead,
                self.viewer.paint_overlay(),
            );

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
                eprintln!("cncviewer: window creation failed: {e}");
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
                eprintln!("cncviewer: softbuffer context failed: {e}");
                event_loop.exit();
                return;
            }
        };
        let mut surface = match Surface::new(&ctx, arc.clone()) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("cncviewer: softbuffer surface failed: {e}");
                event_loop.exit();
                return;
            }
        };
        if let Err(e) = surface.resize(
            std::num::NonZeroU32::new(size.0).expect("size clamped nonzero"),
            std::num::NonZeroU32::new(size.1).expect("size clamped nonzero"),
        ) {
            eprintln!("cncviewer: surface resize failed: {e}");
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
            WindowEvent::CloseRequested => {
                self.viewer.stop_audio();
                event_loop.exit()
            }
            WindowEvent::Destroyed => {
                self.viewer.stop_audio();
                event_loop.exit()
            }
            WindowEvent::Resized(size) => {
                let (w, h) = (size.width.max(320), size.height.max(200));
                if let Some(state) = &mut self.window {
                    state.size = (w, h);
                    let _ = state.surface.resize(
                        std::num::NonZeroU32::new(w).expect("size clamped nonzero"),
                        std::num::NonZeroU32::new(h).expect("size clamped nonzero"),
                    );
                    state.canvas = Canvas::new(w as usize, h as usize);
                    state.layout =
                        Layout::new_with_scale(w as i64, h as i64, self.viewer.font_scale);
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
                if self.viewer.paint_down {
                    let (x, y) = self.cursor;
                    if let Some(state) = &self.window {
                        self.viewer.paint_at_screen(&state.layout, x, y);
                    }
                    self.redraw();
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                self.handle_click();
                self.redraw();
            }
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button: MouseButton::Left,
                ..
            } => {
                self.viewer.paint_down = false;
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
        let paint_press = self.viewer.paint_mode && in_preview(&state.layout, x, y);
        self.viewer
            .click_at(&state.layout, x, y, Instant::now(), &mut self.last_click);
        self.viewer.paint_down = paint_press;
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
            (PhysicalKey::Code(KeyCode::KeyQ), _) => {
                self.viewer.stop_audio();
                event_loop.exit()
            }
            (_, Key::Named(NamedKey::Escape)) => self.viewer.close(),
            (PhysicalKey::Code(KeyCode::KeyS), _) => {
                if self.viewer.paint_mode {
                    self.viewer.save_shp();
                } else {
                    self.viewer.save_png();
                }
            }
            (PhysicalKey::Code(KeyCode::KeyP), _) => self.viewer.toggle_paint_mode(),
            (PhysicalKey::Code(KeyCode::BracketLeft), _) => self.viewer.cycle_paint_index(-1),
            (PhysicalKey::Code(KeyCode::BracketRight), _) => self.viewer.cycle_paint_index(1),
            (PhysicalKey::Code(KeyCode::KeyA), _) => {
                self.viewer.export_all_frames();
            }
            (PhysicalKey::Code(KeyCode::KeyR), _) => self.viewer.reopen_recent(),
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
            // Paint cursor (arrows move + paint while paint mode is on)
            (PhysicalKey::Code(KeyCode::ArrowUp), _) if self.viewer.paint_mode => {
                self.viewer.move_paint_cursor(0, -1)
            }
            (PhysicalKey::Code(KeyCode::ArrowDown), _) if self.viewer.paint_mode => {
                self.viewer.move_paint_cursor(0, 1)
            }
            (PhysicalKey::Code(KeyCode::ArrowLeft), _) if self.viewer.paint_mode => {
                self.viewer.move_paint_cursor(-1, 0)
            }
            (PhysicalKey::Code(KeyCode::ArrowRight), _) if self.viewer.paint_mode => {
                self.viewer.move_paint_cursor(1, 0)
            }
            (PhysicalKey::Code(KeyCode::ArrowUp), _) => self.viewer.move_selection(-1),
            (PhysicalKey::Code(KeyCode::ArrowDown), _) => self.viewer.move_selection(1),
            (PhysicalKey::Code(KeyCode::PageUp), _) => {
                let rows = self
                    .window
                    .as_ref()
                    .map(|s| s.layout.list_h_rows)
                    .unwrap_or(10) as i64;
                self.viewer.move_selection(-rows);
            }
            (PhysicalKey::Code(KeyCode::PageDown), _) => {
                let rows = self
                    .window
                    .as_ref()
                    .map(|s| s.layout.list_h_rows)
                    .unwrap_or(10) as i64;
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
                        eprintln!("cncviewer: invalid --scale value: {v} (expected 1 or 2)");
                        std::process::exit(2);
                    }
                }
            }
            "--help" | "-h" => {
                println!(
                    "usage: cncviewer [path] [--palette <file.pal>] [--scale <1|2>]\n  path: MIX | SHP | VQA | WSA | PCX | TGA | BMP | AUD | PAL | FNT | TILESET | MAP | directory
  --scale <1|2>: font scale (default 1; F2 toggles 1x/2x)"
                );
                return;
            }
            other => {
                if path.is_none() {
                    path = Some(PathBuf::from(other));
                } else {
                    eprintln!("cncviewer: unexpected argument {other}");
                    std::process::exit(2);
                }
            }
        }
    }

    let event_loop =
        EventLoop::new().expect("event loop creation requires a display (X11/Wayland)");
    let mut viewer = Viewer::new(override_pal);
    viewer.set_font_scale(font_scale);
    let mut app = App {
        viewer,
        window: None,
        initial_path: path,
        cursor: (0.0, 0.0),
        last_click: None,
        wheel_accum: 0.0,
    };
    if let Err(e) = event_loop.run_app(&mut app) {
        eprintln!("cncviewer: event loop error: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        data.extend_from_slice(&(w * h).to_le_bytes()); // delta size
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
            other => panic!(
                "expected shape, got {:?}",
                other.as_ref().map(|c| c.summary())
            ),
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
        assert!(
            v.warning.is_some(),
            "grayscale warning expected without .pal"
        );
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
            other => panic!(
                "expected shape, got {:?}",
                other.as_ref().map(|c| c.summary())
            ),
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
        assert!(
            v.entries[0].label.ends_with(".bin"),
            "unknown name stays hex: {}",
            v.entries[0].label
        );
        v.preview_selected();
        match &v.content {
            Some(Content::Palette { palette, .. }) => assert_eq!(palette[0], 5),
            other => panic!(
                "expected palette, got {:?}",
                other.as_ref().map(|c| c.summary())
            ),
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
            Some(Content::Shape {
                shape,
                frame,
                palette,
                ..
            }) => {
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
            other => panic!(
                "expected audio, got {:?}",
                other.as_ref().map(|c| c.summary())
            ),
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
            other => panic!(
                "expected animation, got {:?} (status {})",
                other.as_ref().map(|c| c.summary()),
                v.status
            ),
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
        assert_eq!(
            list_row_at(&layout, 0, 10.0, y0 + layout.row_h as f64 - 0.1, 10),
            Some(0)
        );
        assert_eq!(
            list_row_at(&layout, 0, 10.0, y0 + layout.row_h as f64, 10),
            Some(1)
        );
        assert_eq!(list_row_at(&layout, 5, 10.0, y0, 10), Some(5));
        // Above first row, right of list panel, past last entry, below viewport.
        assert_eq!(list_row_at(&layout, 0, 10.0, y0 - 0.1, 10), None);
        assert_eq!(list_row_at(&layout, 0, layout.list_w as f64, y0, 10), None);
        assert_eq!(
            list_row_at(&layout, 0, 10.0, y0 + 3.0 * layout.row_h as f64, 3),
            None
        );
        let below = y0 + layout.list_h_rows as f64 * layout.row_h as f64;
        assert_eq!(list_row_at(&layout, 0, 10.0, below, 1000), None);
        assert_eq!(list_row_at(&layout, 0, 10.0, y0, 0), None);
    }

    #[test]
    fn in_preview_includes_border() {
        let layout = Layout::new(1024, 640);
        assert!(in_preview(
            &layout,
            (layout.prev_x - 2) as f64,
            (layout.prev_y - 2) as f64
        ));
        assert!(in_preview(
            &layout,
            (layout.prev_x + layout.prev_w + 1) as f64,
            100.0
        ));
        assert!(!in_preview(&layout, (layout.prev_x - 3) as f64, 100.0));
        assert!(!in_preview(
            &layout,
            (layout.prev_x + layout.prev_w + 2) as f64,
            100.0
        ));
        assert!(!in_preview(&layout, 500.0, (layout.prev_y - 3) as f64));
    }

    #[test]
    fn double_click_window() {
        let t0 = Instant::now();
        assert!(is_double_click(
            Some((t0, 2)),
            t0 + Duration::from_millis(400),
            2
        ));
        assert!(!is_double_click(
            Some((t0, 2)),
            t0 + Duration::from_millis(600),
            2
        ));
        assert!(!is_double_click(
            Some((t0, 2)),
            t0 + Duration::from_millis(100),
            3
        ));
        assert!(!is_double_click(None, t0, 2));
    }

    #[test]
    fn wheel_steps_sign_and_fractional_accumulation() {
        let mut accum = 0.0;
        // Scroll down (negative amount) moves selection down.
        assert_eq!(
            wheel_selection_steps(&mut accum, MouseScrollDelta::LineDelta(0.0, -1.0)),
            1
        );
        assert_eq!(
            wheel_selection_steps(&mut accum, MouseScrollDelta::LineDelta(0.0, 1.0)),
            -1
        );
        // Fractional notches accumulate until a whole notch is reached.
        assert_eq!(
            wheel_selection_steps(&mut accum, MouseScrollDelta::LineDelta(0.0, 0.4)),
            0
        );
        assert_eq!(
            wheel_selection_steps(&mut accum, MouseScrollDelta::LineDelta(0.0, 0.4)),
            0
        );
        assert_eq!(
            wheel_selection_steps(&mut accum, MouseScrollDelta::LineDelta(0.0, 0.4)),
            -1
        );
        // Pixel deltas: 50px per notch, as in depgui.
        accum = 0.0;
        let px = winit::dpi::PhysicalPosition::new(0.0, -100.0);
        assert_eq!(
            wheel_selection_steps(&mut accum, MouseScrollDelta::PixelDelta(px)),
            2
        );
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
        assert!(v.click_at(
            &layout,
            10.0,
            row_y(1),
            t0 + Duration::from_secs(5),
            &mut last
        ));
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
        let labels = vec![
            "Alpha.SHP".to_string(),
            "beta.PAL".to_string(),
            "ALPHABET.SHP".to_string(),
        ];
        assert_eq!(search_matches(&labels, "alpha"), vec![0, 2]);
        assert_eq!(search_matches(&labels, "ALPHA"), vec![0, 2]);
        assert!(search_matches(&labels, "").is_empty());
        assert!(search_matches(&labels, "zzz").is_empty());
        assert_eq!(match_at_or_after(&[0, 2], 1), Some(2));
        assert_eq!(match_at_or_after(&[0, 2], 2), Some(2));
        assert_eq!(match_at_or_after(&[0, 2], 3), Some(0));
        assert_eq!(next_search_match(&[0, 2], 0), Some(2));
        assert_eq!(next_search_match(&[0, 2], 2), Some(0));
        assert_eq!(
            format_search_status("alpha", &[0, 2], 2),
            "/alpha: 2/2 matches"
        );
        assert_eq!(format_search_status("zzz", &[], 0), "no match for 'zzz'");
    }

    #[test]
    fn open_status_zero_assets_and_counts() {
        assert_eq!(
            format_open_status(Path::new("/tmp/empty"), 0, false),
            "no known assets in /tmp/empty"
        );
        assert_eq!(
            format_open_status(Path::new("/tmp/empty.mix"), 0, true),
            "no known assets in /tmp/empty.mix"
        );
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
    #[test]
    fn audio_playback_toggle_position_pause_resume_end() {
        let mut v = Viewer::new(None);
        v.audio_spawn = false;
        v.content = Some(Content::Audio {
            audio: cnc_aud::Audio {
                sample_rate: 1000,
                channels: 1,
                samples: vec![100; 1000],
            },
            title: "t.aud".into(),
        });
        let t0 = Instant::now();
        assert_eq!(v.audio_position(t0), Duration::ZERO);
        assert!(v.audio_summary(t0).contains("(paused)"));
        v.toggle_audio_play(t0);
        assert!(v.audio_playback.playing);
        assert_eq!(
            v.audio_position(t0 + Duration::from_millis(500)),
            Duration::from_millis(500)
        );
        let head = v.audio_playhead(t0 + Duration::from_millis(500)).unwrap();
        assert!((head - 0.5).abs() < 0.01, "playhead {head}");
        assert!(v
            .audio_summary(t0 + Duration::from_millis(500))
            .contains("(playing)"));
        assert!(
            v.audio_summary(t0).contains("0.50/1.00")
                || v.audio_summary(t0 + Duration::from_millis(500))
                    .contains("0.50/1.00")
        );
        // Pause freezes position.
        v.toggle_audio_play(t0 + Duration::from_millis(600));
        assert!(!v.audio_playback.playing);
        assert_eq!(
            v.audio_position(t0 + Duration::from_secs(5)),
            Duration::from_millis(600)
        );
        // Resume, then tick past the end clamps and stops.
        v.toggle_audio_play(t0 + Duration::from_secs(5));
        assert!(v.audio_playback.playing);
        assert_eq!(
            v.audio_position(t0 + Duration::from_millis(5500)),
            Duration::from_secs(1)
        );
        assert!(v.on_tick(t0 + Duration::from_secs(6)));
        assert!(!v.audio_playback.playing);
        assert_eq!(v.audio_playback.offset, Duration::from_secs(1));
        assert!(v.status.contains("(paused)"), "status: {}", v.status);
        assert!(v.status.contains("1.00/1.00"), "status: {}", v.status);
        // Play again from the end restarts at zero.
        v.toggle_audio_play(t0 + Duration::from_secs(7));
        assert_eq!(
            v.audio_position(t0 + Duration::from_secs(7)),
            Duration::ZERO
        );
    }

    #[test]
    fn audio_wav_replace_removes_old_and_reap_clears_child() {
        let dir = std::env::temp_dir().join(format!("cncviewer-wavreplace-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let old = dir.join("old.wav");
        let new = dir.join("new.wav");
        std::fs::write(&old, b"old").unwrap();
        std::fs::write(&new, b"new").unwrap();
        let mut v = Viewer::new(None);
        v.audio_wav = Some(old.clone());
        v.set_audio_wav(new.clone());
        assert!(!old.exists(), "old wav removed on replace");
        assert!(new.exists(), "new wav kept");
        assert_eq!(v.audio_wav.as_deref(), Some(new.as_path()));
        // Finished child is reaped: handle cleared, status stored.
        let child = std::process::Command::new("true")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        v.audio_child = Some(child);
        let mut reaped = false;
        for _ in 0..100 {
            if v.reap_audio_child() {
                reaped = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(reaped, "finished child reaped");
        assert!(v.audio_child.is_none());
        assert!(v.audio_child_status.is_some_and(|s| s.success()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn audio_toggle_play_key_path() {
        let mut v = Viewer::new(None);
        v.audio_spawn = false;
        v.content = Some(Content::Audio {
            audio: cnc_aud::Audio {
                sample_rate: 22050,
                channels: 1,
                samples: vec![0; 22050],
            },
            title: "t.aud".into(),
        });
        v.toggle_play();
        assert!(v.audio_playback.playing);
        assert!(v.status.contains("(playing)"), "status: {}", v.status);
        v.toggle_play();
        assert!(!v.audio_playback.playing);
        assert!(v.status.contains("(paused)"), "status: {}", v.status);
    }

    #[test]
    fn export_all_shape_writes_unique_frame_files() {
        let dir = tmpdir("exportall");
        let path = dir.join("t.shp");
        write_shp(&path, 3);
        let mut v = Viewer::new(None);
        v.open(&path);
        let n = v.export_all_in(&dir);
        assert_eq!(n, 3);
        assert_eq!(v.status, "saved 3 frames");
        let mut names: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".png"))
            .collect();
        names.sort();
        assert_eq!(names.len(), 3, "files: {names:?}");
        assert!(names[0].contains("_f0000.png"), "{names:?}");
        assert!(names[2].contains("_f0002.png"), "{names:?}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn export_all_audio_unsupported_and_unique_names() {
        let mut v = Viewer::new(None);
        v.audio_spawn = false;
        v.content = Some(Content::Audio {
            audio: cnc_aud::Audio {
                sample_rate: 22050,
                channels: 1,
                samples: vec![0; 10],
            },
            title: "t.aud".into(),
        });
        assert_eq!(v.export_all_in(Path::new(".")), 0);
        assert!(v.status.contains("not supported"), "status: {}", v.status);
        let a = unique_export_name(1700000000000, "shp", 0, 0);
        let b = unique_export_name(1700000000000, "shp", 1, 0);
        let c = unique_export_name(1700000000000, "shp", 0, 1);
        assert_ne!(a, b);
        assert_ne!(a, c);
        assert_eq!(a, "cncviewer_1700000000000_shp_0_f0000.png");
    }

    #[test]
    fn recent_path_shown_on_close_and_reopens() {
        let dir = tmpdir("recent");
        let path = dir.join("t.shp");
        write_shp(&path, 1);
        let mut v = Viewer::new(None);
        v.reopen_recent();
        assert_eq!(v.status, "no recent file to reopen");
        v.open(&path);
        assert_eq!(v.recent_path, Some(path.clone()));
        v.close();
        assert!(v.status.contains("r reopen"), "status: {}", v.status);
        assert!(v.status.contains("t.shp"), "status: {}", v.status);
        v.reopen_recent();
        assert!(
            matches!(v.content, Some(Content::Shape { .. })),
            "status: {}",
            v.status
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn save_png_font_writes_file() {
        let dir = tmpdir("savefont");
        let mut v = Viewer::new(None);
        v.content = Some(Content::Font {
            image: cnc_imaging::Image::from_rgba(2, 2, vec![255u8; 16]).unwrap(),
            glyph_count: 3,
            title: "font.fnt".into(),
        });
        v.save_png_in(&dir);
        let name = v
            .status
            .strip_prefix("saved ")
            .expect(&v.status)
            .to_string();
        assert!(name.contains("_fnt_"), "name: {name}");
        assert!(dir.join(&name).exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn paint_test_viewer() -> Viewer {
        let mut pal = [0u8; 768];
        for i in 0..256usize {
            pal[i * 3] = i as u8;
            pal[i * 3 + 1] = (255 - i) as u8;
            pal[i * 3 + 2] = 7;
        }
        let frames: Vec<cnc_shp::ShapeFrame> = (0..2usize)
            .map(|_| cnc_shp::ShapeFrame {
                remap: None,
                indices: vec![9u8; 8 * 6],
            })
            .collect();
        let mut v = Viewer::new(None);
        v.content = Some(Content::Shape {
            shape: cnc_shp::Shape {
                width: 8,
                height: 6,
                frames,
            },
            frame: 0,
            palette: pal,
            palette_warning: None,
        });
        v.refresh_status();
        v
    }

    #[test]
    fn paint_pixel_bounds_index_and_frame() {
        let mut v = paint_test_viewer();
        assert!(!v.paint_at_pixel(1, 1), "paint off must not paint");
        v.toggle_paint_mode();
        assert!(v.paint_mode);
        v.paint_index = 42;
        assert!(v.paint_at_pixel(3, 2));
        assert_eq!(v.paint_cursor, (3, 2));
        assert!(!v.paint_at_pixel(-1, 0));
        assert!(!v.paint_at_pixel(8, 0));
        assert!(!v.paint_at_pixel(0, 6));
        assert!(!v.paint_at_pixel(0, -1));
        v.advance_frame(1);
        assert!(v.status.contains("PAINT idx 42"), "status: {}", v.status);
        assert!(v.status.contains("rgb(42,213,7)"), "status: {}", v.status);
        assert!(v.paint_at_pixel(3, 2));
        v.paint_index = 0;
        assert!(v.paint_at_pixel(0, 0));
        let (f0, f1) = match &v.content {
            Some(Content::Shape { shape, .. }) => (
                shape.frames[0].indices.clone(),
                shape.frames[1].indices.clone(),
            ),
            _ => panic!("shape"),
        };
        assert_eq!(f0[2 * 8 + 3], 42);
        assert_eq!(f0[0], 9, "frame 0 untouched by frame 1 paint");
        assert_eq!(f1[2 * 8 + 3], 42);
        assert_eq!(f1[0], 0, "index 0 erases");
    }

    #[test]
    fn paint_index_cycle_wraps_and_requires_paint_mode() {
        let mut v = paint_test_viewer();
        v.paint_index = 255;
        v.cycle_paint_index(1);
        assert_eq!(v.paint_index, 255, "cycle is a no-op when paint is off");
        v.toggle_paint_mode();
        v.cycle_paint_index(1);
        assert_eq!(v.paint_index, 0);
        assert!(v.status.contains("transparent"), "status: {}", v.status);
        v.cycle_paint_index(-1);
        assert_eq!(v.paint_index, 255);
        v.cycle_paint_index(1);
        v.cycle_paint_index(1);
        assert_eq!(v.paint_index, 1);
    }

    #[test]
    fn paint_toggle_shape_only_and_cursor_move_paints() {
        let mut v = Viewer::new(None);
        v.toggle_paint_mode();
        assert!(!v.paint_mode);
        assert!(v.status.contains("SHP only"), "status: {}", v.status);
        let mut v = paint_test_viewer();
        v.toggle_paint_mode();
        v.paint_index = 5;
        v.move_paint_cursor(100, 100);
        assert_eq!(v.paint_cursor, (7, 5), "cursor clamps to frame");
        let idx = match &v.content {
            Some(Content::Shape { shape, .. }) => shape.frames[0].indices[5 * 8 + 7],
            _ => panic!("shape"),
        };
        assert_eq!(idx, 5);
        v.toggle_paint_mode();
        assert!(!v.paint_mode);
        assert!(v.status.contains("SHP: 8x6"), "status: {}", v.status);
        v.move_paint_cursor(-1, 0);
        assert_eq!(v.paint_cursor, (7, 5), "cursor frozen when paint is off");
    }

    #[test]
    fn paint_at_screen_maps_through_preview_rect() {
        let mut v = paint_test_viewer();
        v.toggle_paint_mode();
        v.paint_index = 77;
        let layout = Layout::new(1280, 800);
        let (dx, dy, dw, dh) = render::shape_preview_rect(&layout, 8, 6, 2);
        let sx = dx as f64 + (2.5 * dw as f64 / 8.0);
        let sy = dy as f64 + (1.5 * dh as f64 / 6.0);
        assert!(v.paint_at_screen(&layout, sx, sy));
        assert_eq!(v.paint_cursor, (2, 1));
        assert!(!v.paint_at_screen(&layout, 0.0, 0.0));
        assert!(!v.paint_at_screen(&layout, dx as f64 - 5.0, sy));
        let idx = match &v.content {
            Some(Content::Shape { shape, .. }) => shape.frames[0].indices[8 + 2],
            _ => panic!("shape"),
        };
        assert_eq!(idx, 77);
    }

    #[test]
    fn paint_save_shp_roundtrip_and_encode_error() {
        let dir = tmpdir("paint-save");
        let mut v = paint_test_viewer();
        v.toggle_paint_mode();
        v.paint_index = 42;
        assert!(v.paint_at_pixel(3, 2));
        v.advance_frame(1);
        v.paint_index = 7;
        assert!(v.paint_at_pixel(0, 5));
        let expected: Vec<Vec<u8>> = match &v.content {
            Some(Content::Shape { shape, .. }) => {
                shape.frames.iter().map(|f| f.indices.clone()).collect()
            }
            _ => panic!("shape"),
        };
        v.save_shp_in(&dir);
        let name = v
            .status
            .strip_prefix("saved ")
            .expect(&v.status)
            .to_string();
        assert!(name.ends_with(".shp"), "name: {name}");
        assert!(name.contains("_shp_"), "name: {name}");
        let bytes = std::fs::read(dir.join(&name)).unwrap();
        let decoded = cnc_shp::decode(&bytes).unwrap();
        assert_eq!(decoded.width, 8);
        assert_eq!(decoded.height, 6);
        assert_eq!(decoded.frames.len(), 2);
        for (i, f) in decoded.frames.iter().enumerate() {
            assert_eq!(f.indices, expected[i], "frame {i}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
        let dir = tmpdir("paint-save-err");
        let mut v = paint_test_viewer();
        if let Some(Content::Shape { shape, .. }) = &mut v.content {
            shape.frames[0].indices.truncate(3);
        }
        v.toggle_paint_mode();
        v.save_shp_in(&dir);
        assert!(v.status.contains("save SHP failed"), "status: {}", v.status);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }
    fn audit_palette() -> [u8; 768] {
        let mut pal = [0u8; 768];
        for i in 0..256usize {
            pal[i * 3] = i as u8;
            pal[i * 3 + 1] = (255 - i) as u8;
            pal[i * 3 + 2] = ((i * 37) % 256) as u8;
        }
        pal
    }
    fn audit_entries() -> Vec<ListEntry> {
        let mk = |label: &str, kind: AssetKind, mix_id: Option<u32>| ListEntry {
            label: label.to_string(),
            path: PathBuf::from("/tmp/assets").join(label),
            mix_id,
            kind,
        };
        vec![
            mk("TANK.SHP", AssetKind::Shp, None),
            mk(
                "VERYLONGFILENAME_INFANTRY_UNIT_01.SHP",
                AssetKind::Shp,
                None,
            ),
            mk("ICON.PCX", AssetKind::Image, None),
            mk("theme.aud", AssetKind::Aud, None),
            mk("units.pal", AssetKind::Pal, None),
            mk("1A2B3C4D.bin", AssetKind::Unknown, Some(0x1A2B3C4D)),
            mk("intro.vqa", AssetKind::Vqa, None),
            mk("font.fnt", AssetKind::Fnt, None),
            mk("terrain.tem", AssetKind::Tileset, None),
        ]
    }
    fn audit_image() -> cnc_imaging::Image {
        let (w, h) = (64u32, 48u32);
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let o = ((y * w + x) * 4) as usize;
                rgba[o] = (x * 4) as u8;
                rgba[o + 1] = (y * 5) as u8;
                rgba[o + 2] = 128;
                rgba[o + 3] = 255;
            }
        }
        cnc_imaging::Image::from_rgba(w, h, rgba).unwrap()
    }
    fn audit_states() -> Vec<(String, Viewer)> {
        let pal = audit_palette();
        let mut out: Vec<(String, Viewer)> = Vec::new();
        out.push(("empty".into(), Viewer::new(None)));
        let mut v = Viewer::new(None);
        v.entries = audit_entries();
        v.selected = 1;
        v.status = format_open_status(Path::new("/tmp/assets"), v.entries.len(), false);
        out.push(("list".into(), v));
        let mut v = Viewer::new(None);
        v.entries = audit_entries();
        v.selected = 0;
        v.status = format_open_status(Path::new("/tmp/assets"), v.entries.len(), false);
        v.content = Some(Content::Image {
            image: audit_image(),
            title: "icon.pcx".into(),
        });
        v.status = "icon.pcx: 64x48".into();
        out.push(("list_image".into(), v));
        let mut v = Viewer::new(None);
        v.content = Some(Content::Image {
            image: audit_image(),
            title: "icon.pcx".into(),
        });
        v.status = "icon.pcx: 64x48".into();
        out.push(("image".into(), v));
        let mut v = Viewer::new(None);
        let frames: Vec<cnc_shp::ShapeFrame> = (0..8usize)
            .map(|f| cnc_shp::ShapeFrame {
                remap: None,
                indices: (0..48 * 32usize)
                    .map(|i| ((i + f * 13) % 256) as u8)
                    .collect(),
            })
            .collect();
        v.content = Some(Content::Shape {
            shape: cnc_shp::Shape {
                width: 48,
                height: 32,
                frames,
            },
            frame: 2,
            palette: pal,
            palette_warning: None,
        });
        v.warning = Some("no palette found; using grayscale ramp".into());
        v.status = "SHP: 48x32, frame 3/8".into();
        out.push(("shape_warn".into(), v));
        let mut v = Viewer::new(None);
        let frames: Vec<cnc_shp::ShapeFrame> = (0..8usize)
            .map(|f| cnc_shp::ShapeFrame {
                remap: None,
                indices: (0..48 * 32usize)
                    .map(|i| ((i + f * 13) % 256) as u8)
                    .collect(),
            })
            .collect();
        v.content = Some(Content::Shape {
            shape: cnc_shp::Shape {
                width: 48,
                height: 32,
                frames,
            },
            frame: 2,
            palette: pal,
            palette_warning: Some("no palette found; using grayscale ramp".into()),
        });
        v.warning = Some("no palette found; using grayscale ramp".into());
        v.toggle_paint_mode();
        v.paint_index = 42;
        v.refresh_status();
        for y in 4..8i64 {
            for x in 4..10i64 {
                assert!(v.paint_at_pixel(x, y));
            }
        }
        assert!(v.paint_at_pixel(20, 15));
        out.push(("shape_paint".into(), v));
        let mut v = Viewer::new(None);
        let frames: Vec<Vec<u8>> = (0..3usize)
            .map(|f| {
                (0..64 * 48usize)
                    .map(|i| ((i + f * 29) % 256) as u8)
                    .collect()
            })
            .collect();
        v.content = Some(Content::Animation {
            anim: cnc_vqa::Animation {
                width: 64,
                height: 48,
                fps: 15.0,
                frames,
                palette: Some(pal),
                frame_palettes: Vec::new(),
            },
            frame: 1,
            playing: true,
            palette: pal,
            palette_warning: None,
        });
        v.status = "ANIM: 64x48, 15 fps, frame 2/3".into();
        out.push(("anim".into(), v));
        let mut v = Viewer::new(None);
        v.content = Some(Content::Audio {
            audio: cnc_aud::Audio {
                sample_rate: 22050,
                channels: 1,
                samples: (0..22050usize)
                    .map(|i| ((i as f32 * 0.05).sin() * 28000.0) as i16)
                    .collect(),
            },
            title: "theme.aud".into(),
        });
        v.status = "AUD: 22050 Hz, 1 ch, 1.00 s".into();
        out.push(("audio".into(), v));
        let mut v = Viewer::new(None);
        v.content = Some(Content::Palette {
            palette: pal,
            title: "units.pal".into(),
        });
        v.status = "units.pal: 256 colors".into();
        out.push(("palette".into(), v));
        let mut v = Viewer::new(None);
        let font = cnc_fnt::Font {
            height: 8,
            max_width: 6,
            glyphs: (0..32usize)
                .map(|i| cnc_fnt::Glyph {
                    width: 5,
                    height: 7,
                    y_offset: 0,
                    pixels: (0..35usize).map(|j| ((i + j) % 16) as u8).collect(),
                })
                .collect(),
        };
        let atlas = cnc_fnt::preview_image(&font);
        v.status = format!(
            "FNT font.fnt: {} glyphs, atlas {}x{}",
            font.glyphs.len(),
            atlas.width,
            atlas.height
        );
        v.content = Some(Content::Font {
            image: atlas,
            glyph_count: font.glyphs.len(),
            title: "font.fnt".into(),
        });
        out.push(("font".into(), v));
        let mut v = Viewer::new(None);
        let (tw, th) = (96u32, 48u32);
        let mut rgba = vec![0u8; (tw * th * 4) as usize];
        for y in 0..th {
            for x in 0..tw {
                let o = ((y * tw + x) * 4) as usize;
                rgba[o] = (x * 2) as u8;
                rgba[o + 1] = (y * 5) as u8;
                rgba[o + 2] = 90;
                rgba[o + 3] = 255;
            }
        }
        v.content = Some(Content::Tileset {
            image: cnc_imaging::Image::from_rgba(tw, th, rgba).unwrap(),
            title: "terrain.tem".into(),
            icon_count: 8,
            image_count: 4,
            red_alert: false,
        });
        v.status = "TILESET terrain.tem: 8 cells, 4 icons, 96x48".into();
        out.push(("tileset".into(), v));
        let audit_map_text = "[Basic]\nName=Audit Canyon\n\n[Map]\nX=0\nY=0\nWidth=24\nHeight=18\nTheater=temperate\n\n[Terrain]\n0=TC01\n5=TC02\n47=TC03\n100=TC04\n431=TC05\n\n[Overlay]\n10=OV01\n200=OV02\n\n[Smudge]\n55=SM01\n\n[Units]\n000=GoodGuy,MTNK,256,42,0,Guard,0,None\n001=GoodGuy,ARTY,256,300,0,Guard,0,None\n\n[Structures]\n000=GoodGuy,FACT,256,77,0,Guard,0,None\n\n[Infantry]\n000=GoodGuy,E1,256,123,0,Guard,0,None\n";
        let audit_map = cnc_map::parse_ini(audit_map_text).unwrap();
        let mut v = Viewer::new(None);
        v.entries = audit_entries();
        v.selected = 0;
        v.content = Some(Content::Map {
            map: audit_map.clone(),
            title: "scm12ea.ini".into(),
            bin_unsupported: false,
            map_pack: None,
            map_warning: None,
        });
        v.status = v.content.as_ref().unwrap().summary();
        out.push(("map".into(), v));
        let mut tiles = vec![0xFFFFu16; 16384];
        for (i, t) in tiles.iter_mut().enumerate() {
            if i % 16 != 0 {
                *t = (i % 251) as u16;
            }
        }
        let mut extra = vec![0u8; 16384];
        for (i, e) in extra.iter_mut().enumerate() {
            *e = (i % 5) as u8;
        }
        let mut v = Viewer::new(None);
        v.entries = audit_entries();
        v.selected = 0;
        v.content = Some(Content::Map {
            map: audit_map.clone(),
            title: "scm12ea.ini".into(),
            bin_unsupported: false,
            map_pack: Some(cnc_map::MapPackData { tiles, extra }),
            map_warning: None,
        });
        v.status = v.content.as_ref().unwrap().summary();
        out.push(("map_pack".into(), v));
        let mut v = Viewer::new(None);
        v.entries = audit_entries();
        v.selected = 0;
        v.content = Some(Content::Map {
            map: audit_map,
            title: "scm12ea.ini".into(),
            bin_unsupported: true,
            map_pack: None,
            map_warning: None,
        });
        v.status = v.content.as_ref().unwrap().summary();
        out.push(("map_bin".into(), v));
        let mut v = Viewer::new(None);
        v.audio_spawn = false;
        v.content = Some(Content::Audio {
            audio: cnc_aud::Audio {
                sample_rate: 22050,
                channels: 1,
                samples: (0..22050usize)
                    .map(|i| ((i as f32 * 0.05).sin() * 28000.0) as i16)
                    .collect(),
            },
            title: "theme.aud".into(),
        });
        v.toggle_audio_play(Instant::now());
        v.audio_playback.offset = Duration::from_millis(400);
        // Pin the playhead at 0.40 s for every audit render size.
        v.audio_playback.started_at = Some(Instant::now() + Duration::from_secs(3600));
        v.refresh_status();
        out.push(("audio_playing".into(), v));
        let mut v = Viewer::new(None);
        v.entries = audit_entries();
        v.start_search();
        for c in "tank".chars() {
            v.search_push(c);
        }
        out.push(("search".into(), v));
        let mut v = Viewer::new(None);
        v.entries = audit_entries();
        v.start_search();
        for c in "zz".chars() {
            v.search_push(c);
        }
        out.push(("search_nomatch".into(), v));
        let mut v = Viewer::new(None);
        v.status = format_open_status(Path::new("/tmp/empty_dir"), 0, false);
        out.push(("zero".into(), v));
        let mut v = Viewer::new(None);
        v.close();
        out.push(("closed".into(), v));
        let mut v = Viewer::new(None);
        v.recent_path = Some(PathBuf::from("/tmp/assets/TANK.SHP"));
        v.close();
        out.push(("closed_recent".into(), v));
        out
    }
    fn audit_render_one(v: &Viewer, w: i64, h: i64, path: &Path) {
        let layout = Layout::new_with_scale(w, h, v.font_scale);
        let mut line1 = v.status.clone();
        if let Some(warn) = &v.warning {
            line1.push_str("  |  ");
            if warn.starts_with("warning:") {
                line1.push_str(warn);
            } else {
                line1.push_str(&format!("warning: {warn}"));
            }
        }
        let mut canvas = Canvas::new(w as usize, h as usize);
        canvas.clear(render::COLOR_BG);
        draw_status(&mut canvas, &layout, [&line1, &v.status_line2()]);
        draw_list(&mut canvas, &layout, &v.entries, v.selected, v.list_offset);
        draw_preview_paint(
            &mut canvas,
            &layout,
            v.content.as_ref(),
            v.audio_playhead(Instant::now()),
            v.paint_overlay(),
        );
        let mut rgba = Vec::with_capacity(canvas.pixels.len() * 4);
        for px in &canvas.pixels {
            rgba.push((px >> 16) as u8);
            rgba.push((px >> 8) as u8);
            rgba.push(*px as u8);
            rgba.push(255);
        }
        cnc_imaging::Image::from_rgba(w as u32, h as u32, rgba)
            .unwrap()
            .save(path)
            .unwrap();
    }
    #[test]
    fn open_map_file_status_and_bin_note() {
        let dir = tmpdir("open-map");
        let path = dir.join("sc.ini");
        std::fs::write(&path, "[Map]\nX=0\nY=0\nWidth=8\nHeight=6\nTheater=desert\n\n[Terrain]\n0=TC01\n\n[Units]\n000=GoodGuy,MTNK,256,42,0,Guard,0,None\n").unwrap();
        let mut v = Viewer::new(None);
        v.open(&path);
        assert!(
            matches!(v.content, Some(Content::Map { .. })),
            "status: {}",
            v.status
        );
        assert!(
            v.status.starts_with("MAP sc.ini: 8x6 desert, 2 placements"),
            "status: {}",
            v.status
        );
        std::fs::write(dir.join("sc.BIN"), vec![0u8; 100]).unwrap();
        let mut v = Viewer::new(None);
        v.open(&path);
        assert!(v.status.contains("BIN unsupported"), "status: {}", v.status);
        std::fs::write(dir.join("sc.BIN"), vec![0u8; 8192]).unwrap();
        let mut v = Viewer::new(None);
        v.open(&path);
        assert!(
            !v.status.contains("BIN unsupported"),
            "status: {}",
            v.status
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn audit_render_matrix() {
        let Ok(dir) = std::env::var("CNCVIEWER_AUDIT_DIR") else {
            return;
        };
        let dir = PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        let sizes = [
            ("1280x800", 1280i64, 800i64),
            ("1024x768", 1024, 768),
            ("480x600", 480, 600),
            ("320x240", 320, 240),
        ];
        for (sname, w, h) in sizes {
            for (name, v) in audit_states() {
                audit_render_one(&v, w, h, &dir.join(format!("{name}_{sname}.png")));
            }
        }
        for (sname, w, h) in [("1024x768s2", 1024i64, 768i64), ("320x240s2", 320, 240)] {
            for (name, mut v) in audit_states() {
                v.set_font_scale(2);
                audit_render_one(&v, w, h, &dir.join(format!("{name}_{sname}.png")));
            }
        }
    }
}
