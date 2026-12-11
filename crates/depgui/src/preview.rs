//! Asset preview for a selected graph node: locate the bytes behind a node
//! (top-level or nested MIX entry), sniff/decode them, and drive playback.

use crate::logging::Level;
use cnc_deps::{Graph, NodeKind};
use cnc_imaging::Image;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

static SEQ: AtomicU64 = AtomicU64::new(0);

pub struct Diag {
    pub level: Level,
    pub msg: String,
}

pub struct Preview {
    pub title: String,
    pub kind: NodeKind,
    pub meta: Vec<String>,
    pub media: Media,
    pub diagnostics: Vec<Diag>,
}

pub enum Media {
    Error(String),
    Text { lines: Vec<String> },
    Archive { entries: usize },
    Image(Image),
    Anim {
        width: u32,
        height: u32,
        fps: f64,
        /// Palette-index maps (SHP/WSA/VQA).
        frames: Vec<Vec<u8>>,
        /// Per-frame palette aligned with `frames`, when the format has one.
        palettes: Vec<Option<[u8; 768]>>,
        fallback: Option<[u8; 768]>,
        frame: usize,
        playing: bool,
        next: Instant,
        audio: Option<AudioTrack>,
    },
    Audio(AudioTrack),
    Palette([u8; 768]),
}

impl Drop for Preview {
    fn drop(&mut self) {
        // AudioTrack's own Drop stops the child and removes the temp WAV.
    }
}

pub struct AudioTrack {
    pub samples: Vec<i16>,
    pub sample_rate: u32,
    pub channels: u8,
    pub wav: PathBuf,
    pub player: Option<Child>,
    pub playing: bool,
    /// Playback position already elapsed before the current player started.
    pub offset: Duration,
    /// When the current player process started (None when paused).
    pub started_at: Option<Instant>,
}

impl AudioTrack {
    pub fn new(samples: Vec<i16>, sample_rate: u32, channels: u8) -> AudioTrack {
        Self::new_with(samples, sample_rate, channels, true)
    }

    /// `autoplay=false` prepares the track without writing/spawning anything
    /// (headless renders and audits); `start` can still play it later.
    pub fn new_with(
        samples: Vec<i16>,
        sample_rate: u32,
        channels: u8,
        autoplay: bool,
    ) -> AudioTrack {
        let wav = tmp_path("wav");
        let player = if autoplay {
            let audio = cnc_aud::Audio::new(sample_rate, channels, samples.clone());
            let _ = std::fs::write(&wav, cnc_aud::wav_bytes(&audio));
            spawn_wav(&wav)
        } else {
            None
        };
        let playing = player.is_some();
        AudioTrack {
            samples,
            sample_rate,
            channels,
            wav,
            player,
            playing,
            offset: Duration::ZERO,
            started_at: if playing { Some(Instant::now()) } else { None },
        }
    }

    pub fn duration(&self) -> Duration {
        let hz = (self.sample_rate as f64) * (self.channels.max(1) as f64);
        if hz <= 0.0 {
            Duration::ZERO
        } else {
            Duration::from_secs_f64(self.samples.len() as f64 / hz)
        }
    }

    /// Current playback location, clamped to the track duration.
    pub fn position(&self, now: Instant) -> Duration {
        let elapsed = self
            .started_at
            .map(|t| now.saturating_duration_since(t))
            .unwrap_or(Duration::ZERO);
        (self.offset + elapsed).min(self.duration())
    }

    fn stop(&mut self) {
        self.offset = self.position(Instant::now());
        if let Some(mut p) = self.player.take() {
            let _ = p.kill();
            let _ = p.wait();
        }
        self.started_at = None;
        self.playing = false;
    }

    /// First interleaved sample index for the stored position, aligned to a
    /// channel frame so a resume cannot swap stereo channels.
    fn resume_start_sample(&self) -> usize {
        let frames = (self.offset.as_secs_f64() * self.sample_rate as f64) as usize;
        frames
            .saturating_mul(self.channels.max(1) as usize)
            .min(self.samples.len())
    }

    fn start(&mut self) {
        let duration = self.duration();
        if self.offset >= duration {
            self.offset = Duration::ZERO;
        }
        if self.player.is_none() {
            // Resume from the stored position by writing the remaining samples.
            let start = self.resume_start_sample();
            let audio = cnc_aud::Audio::new(
                self.sample_rate,
                self.channels,
                self.samples[start..].to_vec(),
            );
            let _ = std::fs::write(&self.wav, cnc_aud::wav_bytes(&audio));
            self.player = spawn_wav(&self.wav);
        }
        self.started_at = if self.player.is_some() { Some(Instant::now()) } else { None };
        self.playing = self.player.is_some();
    }

    pub fn toggle(&mut self) {
        if self.playing {
            self.stop();
        } else {
            self.start();
        }
    }
}

impl Drop for AudioTrack {
    fn drop(&mut self) {
        self.stop();
        let _ = std::fs::remove_file(&self.wav);
    }
}

impl Preview {
    pub fn summary(&self) -> String {
        match &self.media {
            Media::Error(e) => format!("error: {e}"),
            Media::Text { lines } => format!("text, {} line(s)", lines.len()),
            Media::Archive { entries } => format!("MIX archive: {entries} entries"),
            Media::Image(img) => format!("image {}x{}", img.width, img.height),
            Media::Anim { width, height, frames, fps, .. } => {
                format!("animation {width}x{height}, {} frames @ {fps:.1} fps", frames.len())
            }
            Media::Audio(t) => format!(
                "audio {} Hz, {} ch, {:.2}s",
                t.sample_rate,
                t.channels,
                t.samples.len() as f64
                    / (t.sample_rate as f64 * t.channels.max(1) as f64)
            ),
            Media::Palette(_) => "palette: 256 colors".to_string(),
        }
    }

    /// Summary for a synthetic category group node (`Shape ×N`).
    pub fn group_summary(label: &str, kind: NodeKind, count: usize, sample: &[String]) -> Preview {
        let mut meta = vec![
            format!("category group: {count} entries"),
            format!("kind: {kind:?}"),
        ];
        if !sample.is_empty() {
            meta.push(format!("sample: {}", sample.join(", ")));
        }
        meta.push("click the group node again to collapse".into());
        Preview {
            title: label.to_string(),
            kind,
            meta,
            media: Media::Text { lines: Vec::new() },
            diagnostics: Vec::new(),
        }
    }

    pub fn load(graph: &Graph, idx: usize) -> Preview {
        Self::load_with(graph, idx, true)
    }

    /// `autoplay=false` prepares media without starting audio (headless render).
    pub fn load_with(graph: &Graph, idx: usize, autoplay: bool) -> Preview {
        let node = &graph.nodes[idx];
        let title = format!("{:?} {}", node.kind, node.label);
        let mut meta = Vec::new();
        meta.push(format!("kind: {:?}", node.kind));
        meta.push(format!("label: {}", node.label));
        if !node.detail.is_empty() {
            meta.push(format!("source: {}", node.detail));
        }
        let mut diagnostics = Vec::new();
        diagnostics.push(Diag {
            level: Level::Debug,
            msg: format!("load {:?} {}", node.kind, node.label),
        });
        if !node.detail.is_empty() {
            diagnostics.push(Diag {
                level: Level::Debug,
                msg: format!("source: {}", node.detail),
            });
        }
        let media = match decode(graph, idx, &mut meta, autoplay, &mut diagnostics) {
            Ok(m) => m,
            Err(e) => {
                diagnostics.push(Diag { level: Level::Error, msg: format!("decode failed: {e}") });
                Media::Error(e)
            }
        };
        Preview { title, kind: node.kind, meta, media, diagnostics }
    }

    pub fn is_playing(&self) -> bool {
        match &self.media {
            Media::Anim { playing, .. } => *playing,
            Media::Audio(track) => track.playing,
            _ => false,
        }
    }

    /// Advance animation; returns true when a redraw is needed.
    pub fn tick(&mut self, now: Instant) -> bool {
        if let Media::Anim { frames, fps, frame, playing, next, .. } = &mut self.media {
            if !*playing || frames.is_empty() {
                return false;
            }
            if now < *next {
                return false;
            }
            let step = 1.0 / fps.max(1.0);
            *frame = (*frame + 1) % frames.len();
            *next += Duration::from_secs_f64(step);
            if *next <= now {
                *next = now + Duration::from_secs_f64(step);
            }
            return true;
        }
        if let Media::Audio(track) = &mut self.media {
            if !track.playing {
                return false;
            }
            if track.position(now) >= track.duration() {
                track.stop();
                return true;
            }
            return true;
        }
        false
    }

    pub fn next_tick(&self) -> Option<Instant> {
        match &self.media {
            Media::Anim { playing: true, next, .. } => Some(*next),
            Media::Audio(track) if track.playing => {
                Some(Instant::now() + Duration::from_millis(50))
            }
            _ => None,
        }
    }

    /// `(position, duration)` for audio playback, used by the playhead.
    pub fn audio_progress(&self, now: Instant) -> Option<(Duration, Duration)> {
        match &self.media {
            Media::Audio(track) => Some((track.position(now), track.duration())),
            _ => None,
        }
    }

    pub fn toggle_play(&mut self) {
        match &mut self.media {
            Media::Anim { playing, next, audio, .. } => {
                *playing = !*playing;
                *next = Instant::now();
                if let Some(track) = audio {
                    if *playing {
                        track.start();
                    } else {
                        track.stop();
                    }
                }
            }
            Media::Audio(track) => track.toggle(),
            _ => {}
        }
    }

    pub fn palette_for(&self, frame: usize) -> Option<[u8; 768]> {
        match &self.media {
            Media::Anim { palettes, fallback, .. } => palettes
                .get(frame)
                .and_then(|p| *p)
                .or(*fallback),
            _ => None,
        }
    }
}

fn tmp_path(ext: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "cncdepview-{}-{}-{n}.{ext}",
        std::process::id(),
        Instant::now().elapsed().as_nanos()
    ))
}

/// Split a node detail into the archive bytes behind it. Detail format:
/// `<root MIX path>:<entry id>[!<nested id>...] offset=... size=...`.
pub fn load_bytes(graph: &Graph, idx: usize) -> Result<Vec<u8>, String> {
    let node = &graph.nodes[idx];
    let detail = node.detail.split(" [").next().unwrap_or("");
    if detail.is_empty() {
        return Err("no source path in node detail".into());
    }
    let head = detail.split_once(" offset=").map(|(h, _)| h).unwrap_or(detail);
    let Some((root, chain)) = head.split_once(':') else {
        return std::fs::read(head).map_err(|e| format!("{}: {e}", node.detail));
    };
    let mut ids = Vec::new();
    for part in chain.split('!') {
        let id: u32 = part
            .trim()
            .parse()
            .map_err(|_| format!("bad entry id '{part}'"))?;
        ids.push(id);
    }
    if ids.is_empty() {
        return Err("empty entry chain".into());
    }
    let mut archive = cnc_mix::MixArchive::open(Path::new(root.trim()))
        .map_err(|e| format!("{root}: {e:?}"))?;
    for (pos, id) in ids.iter().enumerate() {
        let bytes = archive
            .read(*id)
            .ok_or_else(|| format!("entry {id:08X} missing from {root}"))?
            .to_vec();
        if pos + 1 == ids.len() {
            return Ok(bytes);
        }
        archive = cnc_mix::MixArchive::from_data(bytes)
            .map_err(|e| format!("nested MIX {:08X}: {e:?}", *id))?;
    }
    Err("nested chain read failed".into())
}

fn best_palette(graph: &Graph, idx: usize) -> Option<[u8; 768]> {
    let node = &graph.nodes[idx];
    let prefix = node
        .detail
        .split_once(':')
        .map(|(p, _)| p)
        .or_else(|| node.detail.split_once('!').map(|(p, _)| p))
        .unwrap_or("");
    let mut read_pal = |i: usize| -> Option<[u8; 768]> {
        if let Ok(bytes) = load_bytes(graph, i) {
            if bytes.len() >= 768 {
                let mut pal = [0u8; 768];
                pal.copy_from_slice(&bytes[..768]);
                return Some(pal);
            }
        }
        None
    };
    // Prefer a palette stored next to the shape.
    for (i, other) in graph.nodes.iter().enumerate() {
        if i == idx || other.kind != NodeKind::Palette {
            continue;
        }
        if !prefix.is_empty() && other.detail.starts_with(prefix) {
            if let Some(pal) = read_pal(i) {
                return Some(pal);
            }
        }
    }
    // Fall back to any palette in the graph (theatre palettes live in other
    // archives); better than an unreadable grayscale sprite.
    for (i, other) in graph.nodes.iter().enumerate() {
        if i != idx && other.kind == NodeKind::Palette {
            if let Some(pal) = read_pal(i) {
                return Some(pal);
            }
        }
    }
    None
}

fn diag(diags: &mut Vec<Diag>, level: Level, msg: impl Into<String>) {
    diags.push(Diag { level, msg: msg.into() });
}

fn anim_media(
    width: u32,
    height: u32,
    fps: f64,
    frames: Vec<Vec<u8>>,
    palettes: Vec<Option<[u8; 768]>>,
    fallback: Option<[u8; 768]>,
    audio: Option<AudioTrack>,
) -> Media {
    Media::Anim {
        width,
        height,
        fps,
        frames,
        palettes,
        fallback,
        frame: 0,
        playing: true,
        next: Instant::now(),
        audio,
    }
}

fn shp_media(shape: cnc_shp::Shape, palette: Option<[u8; 768]>, meta: &mut Vec<String>) -> Media {
    meta.push(format!("size: {}x{}", shape.width, shape.height));
    meta.push(format!("frames: {}", shape.frames.len()));
    meta.push(format!(
        "palette: {}",
        if palette.is_some() { "found in graph" } else { "grayscale (no palette found)" }
    ));
    let frames: Vec<Vec<u8>> = shape.frames.iter().map(|f| f.indices.clone()).collect();
    anim_media(shape.width as u32, shape.height as u32, 10.0, frames, Vec::new(), palette, None)
}

fn wsa_media(a: cnc_vqa::Animation, meta: &mut Vec<String>) -> Media {
    meta.push(format!("size: {}x{}", a.width, a.height));
    meta.push(format!("frames: {}", a.frames.len()));
    meta.push(format!("fps: {:.2} (WSA)", a.fps));
    anim_media(a.width, a.height, a.fps.max(1.0), a.frames, a.frame_palettes, a.palette, None)
}

fn vqa_media(
    vqa: cnc_vqa::Vqa,
    autoplay: bool,
    meta: &mut Vec<String>,
    diags: &mut Vec<Diag>,
) -> Media {
    let a = vqa.animation;
    meta.push(format!("size: {}x{}", a.width, a.height));
    meta.push(format!("frames: {}", a.frames.len()));
    meta.push(format!("fps: {:.2}", a.fps));
    let mut audio_track = None;
    if let Some(au) = vqa.audio {
        meta.push(format!(
            "audio: {} Hz, {} ch, {:.2}s",
            au.sample_rate,
            au.channels,
            au.samples.len() as f64 / (au.sample_rate as f64 * au.channels.max(1) as f64)
        ));
        let t = AudioTrack::new_with(au.samples, au.sample_rate, au.channels, autoplay);
        diag(
            diags,
            Level::Debug,
            format!(
                "vqa audio: {} Hz {} ch, player {}",
                t.sample_rate,
                t.channels,
                if t.player.is_some() { "started" } else { "unavailable" }
            ),
        );
        meta.push(format!(
            "audio playback: {}",
            if t.player.is_some() || std::path::Path::new(&t.wav).exists() {
                "ready (p play/pause)"
            } else {
                "no player found (animation only)"
            }
        ));
        audio_track = Some(t);
    } else {
        meta.push("audio: none".into());
    }
    anim_media(a.width, a.height, a.fps.max(1.0), a.frames, a.frame_palettes, a.palette, audio_track)
}

fn audio_media(audio: cnc_aud::Audio, autoplay: bool, meta: &mut Vec<String>, diags: &mut Vec<Diag>) -> Media {
    let dur = audio.samples.len() as f64
        / (audio.sample_rate as f64 * audio.channels.max(1) as f64);
    meta.push(format!("rate: {} Hz", audio.sample_rate));
    meta.push(format!("channels: {}", audio.channels));
    meta.push(format!("samples: {}", audio.samples.len()));
    meta.push(format!("duration: {dur:.2}s"));
    let track = AudioTrack::new_with(audio.samples, audio.sample_rate, audio.channels, autoplay);
    let available = autoplay && track.player.is_some() || !autoplay;
    diag(
        diags,
        Level::Debug,
        format!(
            "audio: {} Hz {} ch, player {}",
            track.sample_rate,
            track.channels,
            if available { "ready" } else { "unavailable" }
        ),
    );
    meta.push(format!(
        "audio playback: {}",
        if available { "ready (p play/pause)" } else { "no player found (waveform only)" }
    ));
    Media::Audio(track)
}

/// Strictly validate a plain MIX header so random blobs never enter the
/// decrypt/parse path from the generic fallback.
fn looks_like_plain_mix(bytes: &[u8]) -> bool {
    if bytes.len() < 6 {
        return false;
    }
    let first = u16::from_le_bytes([bytes[0], bytes[1]]) as usize;
    if first != 0 {
        let total = u32::from_le_bytes([bytes[2], bytes[3], bytes[4], bytes[5]]) as usize;
        let Some(index_bytes) = first.checked_mul(12) else {
            return false;
        };
        return 6usize
            .checked_add(index_bytes)
            .is_some_and(|end| end <= bytes.len() && bytes.len() - end == total);
    }
    if bytes.len() < 10 {
        return false;
    }
    let flags = u16::from_le_bytes([bytes[2], bytes[3]]);
    let count = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
    let total = u32::from_le_bytes([bytes[6], bytes[7], bytes[8], bytes[9]]) as usize;
    if flags & 0x0002 != 0 || flags & !0x0003 != 0 || count == 0 {
        return false;
    }
    let Some(index_bytes) = count.checked_mul(12) else {
        return false;
    };
    let digest = if flags & 0x0001 != 0 { 20 } else { 0 };
    10usize
        .checked_add(index_bytes)
        .is_some_and(|end| end <= bytes.len() && bytes.len() - end - digest == total)
}

fn archive_media(bytes: &[u8], meta: &mut Vec<String>, diags: &mut Vec<Diag>) -> Result<Media, String> {
    match cnc_mix::MixArchive::from_data(bytes.to_vec()) {
        Ok(a) => {
            meta.push(format!("archive entries: {}", a.entries().len()));
            diag(diags, Level::Debug, format!("MIX parsed: {} entries", a.entries().len()));
            Ok(Media::Archive { entries: a.entries().len() })
        }
        Err(e) => Err(format!("MIX: {e:?}")),
    }
}

fn palette_media(bytes: &[u8]) -> Result<Media, String> {
    if bytes.len() >= 768 {
        let mut pal = [0u8; 768];
        pal.copy_from_slice(&bytes[..768]);
        Ok(Media::Palette(pal))
    } else {
        Err(format!("palette too short: {} bytes", bytes.len()))
    }
}

fn image_media(img: Image, meta: &mut Vec<String>) -> Media {
    meta.push(format!("size: {}x{}", img.width, img.height));
    Media::Image(img)
}

fn decode_text(bytes: &[u8]) -> Option<String> {
    if bytes.is_empty() {
        return None;
    }
    let zeros = bytes.iter().filter(|&&b| b == 0).count();
    let utf16 = bytes.len() % 2 == 0 && zeros * 3 > bytes.len();
    let text = if utf16 {
        let units: Vec<u16> = bytes
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    };
    let total = text.chars().count().max(1);
    let ascii_ok = text
        .chars()
        .filter(|c| c.is_ascii_graphic() || matches!(c, ' ' | '\n' | '\r' | '\t'))
        .count();
    if utf16 {
        // MIX/binary headers are full of zero bytes; only accept UTF-16 when
        // the decoded characters are overwhelmingly ASCII text.
        if ascii_ok * 100 / total < 92 || text.contains('\0') {
            return None;
        }
    } else {
        let printable = text
            .chars()
            .filter(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t'))
            .count();
        if printable * 100 / total < 92 {
            return None;
        }
    }
    let mut out = String::new();
    for line in text.lines().take(600) {
        let trimmed: String = line.chars().take(200).collect();
        out.push_str(&trimmed);
        out.push('\n');
        if out.len() > 8000 {
            break;
        }
    }
    Some(out)
}

// ---------------------------------------------------------------------------
// C&C / Red Alert FNT v3 (4bpp proportional bitmap font)
// ---------------------------------------------------------------------------

struct FntGlyph {
    width: usize,
    height: usize,
    y_offset: usize,
    pixels: Vec<u8>, // nibbles, low nibble first per byte
}

fn decode_fnt(bytes: &[u8]) -> Option<(u8, u8, Vec<FntGlyph>)> {
    if bytes.len() < 20 {
        return None;
    }
    let word = |off: usize| u16::from_le_bytes([bytes[off], bytes[off + 1]]) as usize;
    // v3: CompMethod 0, NumBlks 5; InfoBlock placed right after the 14-byte header.
    if bytes[2] != 0x00 || bytes[3] != 0x05 {
        return None;
    }
    let info = word(4);
    if info + 6 > bytes.len() || bytes[info] != 0x12 || bytes[info + 1] != 0x10 || bytes[info + 2] != 0x00 {
        return None;
    }
    let nr = bytes[info + 3] as usize;
    let height = bytes[info + 4];
    let max_width = bytes[info + 5];
    let count = nr + 1;
    let offset_blk = word(6);
    let width_blk = word(8);
    let data_blk = word(10);
    let height_blk = word(12);
    if offset_blk + count * 2 > bytes.len()
        || width_blk + count > bytes.len()
        || height_blk + count * 2 > bytes.len()
    {
        return None;
    }
    let mut glyphs = Vec::with_capacity(count);
    for i in 0..count {
        let off = u16::from_le_bytes([
            bytes[offset_blk + i * 2],
            bytes[offset_blk + i * 2 + 1],
        ]) as usize;
        let width = bytes[width_blk + i] as usize;
        let hword = u16::from_le_bytes([
            bytes[height_blk + i * 2],
            bytes[height_blk + i * 2 + 1],
        ]);
        let gh = (hword >> 8) as usize;
        let gy = (hword & 0xFF) as usize;
        if width == 0 || gh == 0 || off == 0 {
            glyphs.push(FntGlyph { width, height: 0, y_offset: gy, pixels: Vec::new() });
            continue;
        }
        let stride = (width + 1) / 2;
        let need = stride.checked_mul(gh)?;
        if off < data_blk || off + need > bytes.len() {
            return None;
        }
        let mut pixels = Vec::with_capacity(width * gh);
        for row in 0..gh {
            let base = off + row * stride;
            for col in 0..width {
                let b = bytes[base + col / 2];
                pixels.push(if col % 2 == 0 { b & 0x0F } else { b >> 4 });
            }
        }
        glyphs.push(FntGlyph { width, height: gh, y_offset: gy, pixels });
    }
    Some((height, max_width, glyphs))
}

fn fnt_preview_image(height: u8, max_width: u8, glyphs: &[FntGlyph]) -> Image {
    const COLS: usize = 16;
    let cell_w = (max_width as usize).max(1);
    let cell_h = (height as usize).max(1);
    let scale = if cell_h <= 6 { 4 } else { 2 };
    let rows = (glyphs.len() + COLS - 1) / COLS;
    let img_w = (COLS * cell_w + COLS + 1) * scale;
    let img_h = (rows * cell_h + rows + 1) * scale;
    let mut rgba = vec![255u8; img_w * img_h * 4];
    for i in 0..(img_w * img_h) {
        rgba[i * 4] = 28;
        rgba[i * 4 + 1] = 28;
        rgba[i * 4 + 2] = 36;
    }
    for (gi, g) in glyphs.iter().enumerate() {
        let gx = (gi % COLS) * (cell_w + 1) + 1;
        let gy = (gi / COLS) * (cell_h + 1) + 1;
        if g.height == 0 {
            continue;
        }
        for row in 0..g.height {
            for col in 0..g.width {
                let v = g.pixels[row * g.width + col];
                let target_y = gy + g.y_offset + row;
                if target_y >= gy + cell_h {
                    continue;
                }
                let c = if v == 0 { (60, 60, 72) } else { (220, 220, 180) };
                for sy in 0..scale {
                    for sx in 0..scale {
                        let px = (gx + col) * scale + sx;
                        let py = target_y * scale + sy;
                        if px < img_w && py < img_h {
                            let o = (py * img_w + px) * 4;
                            rgba[o] = c.0;
                            rgba[o + 1] = c.1;
                            rgba[o + 2] = c.2;
                            rgba[o + 3] = 255;
                        }
                    }
                }
            }
        }
    }
    Image::from_rgba(img_w as u32, img_h as u32, rgba).ok().unwrap_or_else(|| Image::new(1, 1))
}

fn fnt_media(bytes: &[u8], meta: &mut Vec<String>) -> Option<Media> {
    let (height, max_width, glyphs) = decode_fnt(bytes)?;
    meta.push(format!("font: {} glyphs", glyphs.len()));
    meta.push(format!("font height: {height}, max width: {max_width}"));
    meta.push("decoded as: FNT font atlas".into());
    Some(Media::Image(fnt_preview_image(height, max_width, &glyphs)))
}

fn tileset_media(
    bytes: &[u8],
    graph: &Graph,
    idx: usize,
    meta: &mut Vec<String>,
    diags: &mut Vec<Diag>,
) -> Option<Media> {
    let ts = match cnc_tileset::decode(bytes) {
        Ok(ts) => ts,
        Err(e) => {
            diag(diags, Level::Debug, format!("tileset: {e}"));
            return None;
        }
    };
    diag(diags, Level::Debug, "tileset: ok");
    meta.push(format!(
        "tileset: {}x{} icons, {} cells, {} images{}",
        ts.width,
        ts.height,
        ts.count,
        ts.images.len(),
        if ts.red_alert {
            format!(", map {}x{}", ts.map_width, ts.map_height)
        } else {
            ", TD atlas".to_string()
        }
    ));
    let pal = best_palette(graph, idx).unwrap_or_else(cnc_imaging::grayscale_palette);
    let img = ts.render(&pal)?;
    meta.push(format!("size: {}x{}", img.width, img.height));
    Some(Media::Image(img))
}

fn text_prefix(bytes: &[u8]) -> Option<String> {
    let mut out = String::new();
    for &b in bytes.iter().take(120) {
        if b == b'\n' || b == b'\r' || b == b'\t' || (32..=126).contains(&b) {
            out.push(b as char);
        } else {
            break;
        }
    }
    let trimmed = out.trim();
    (trimmed.len() >= 8).then(|| trimmed.chars().take(100).collect())
}

fn text_media(bytes: &[u8], meta: &mut Vec<String>) -> Option<Media> {
    let text = decode_text(bytes)?;
    let lines: Vec<String> = text.lines().map(|l| l.to_string()).collect();
    meta.push(format!("text lines: {}", lines.len()));
    meta.push("decoded as: text".into());
    Some(Media::Text { lines })
}

/// Last resort: sniff the bytes rather than trusting the node's kind.
fn fallback_media(
    bytes: &[u8],
    graph: &Graph,
    idx: usize,
    label: &str,
    meta: &mut Vec<String>,
    diags: &mut Vec<Diag>,
    autoplay: bool,
) -> Result<Media, String> {
    diag(diags, Level::Debug, "trying fallback decoders");
    if let Some(m) = text_media(bytes, meta) {
        diag(diags, Level::Debug, "fallback text: ok");
        return Ok(m);
    }
    diag(diags, Level::Debug, "fallback text: not printable");
    if let Some(m) = fnt_media(bytes, meta) {
        diag(diags, Level::Debug, "fallback FNT: ok");
        return Ok(m);
    }
    diag(diags, Level::Debug, "fallback FNT: no");
    match cnc_imaging::load_image(bytes, label) {
        Ok(img) => {
            diag(diags, Level::Debug, "fallback image: ok");
            meta.push("decoded as: image (sniffed)".into());
            return Ok(image_media(img, meta));
        }
        Err(e) => diag(diags, Level::Debug, format!("fallback image: {e:?}")),
    }
    if let Some(m) = tileset_media(bytes, graph, idx, meta, diags) {
        meta.push("decoded as: tileset (sniffed)".into());
        return Ok(m);
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"FORM" && &bytes[8..12] == b"WVQA"
        || bytes.starts_with(b"VQHD")
    {
        match cnc_vqa::decode_vqa(bytes) {
            Ok(v) => {
                diag(diags, Level::Debug, "fallback VQA: ok");
                meta.push("decoded as: VQA (sniffed)".into());
                return Ok(vqa_media(v, autoplay, meta, diags));
            }
            Err(e) => diag(diags, Level::Debug, format!("fallback VQA: {e}")),
        }
    }
    match cnc_vqa::decode_wsa(bytes) {
        Ok(a) => {
            diag(diags, Level::Debug, "fallback WSA: ok");
            meta.push("decoded as: WSA (sniffed)".into());
            return Ok(wsa_media(a, meta));
        }
        Err(e) => diag(diags, Level::Debug, format!("fallback WSA: {e}")),
    }
    match cnc_shp::decode(bytes) {
        Ok(shape) => {
            diag(diags, Level::Debug, "fallback SHP: ok");
            meta.push("decoded as: SHP (sniffed)".into());
            return Ok(shp_media(shape, best_palette(graph, idx), meta));
        }
        Err(e) => diag(diags, Level::Debug, format!("fallback SHP: {e}")),
    }
    match cnc_aud::Audio::decode(bytes) {
        Ok(audio) => {
            diag(diags, Level::Debug, "fallback AUD: ok");
            meta.push("decoded as: AUD (sniffed)".into());
            return Ok(audio_media(audio, autoplay, meta, diags));
        }
        Err(e) => diag(diags, Level::Debug, format!("fallback AUD: {e:?}")),
    }
    if bytes.len() == 768 {
        diag(diags, Level::Debug, "fallback palette: ok");
        meta.push("decoded as: palette (sniffed)".into());
        return palette_media(bytes);
    }
    if looks_like_plain_mix(bytes) {
        match archive_media(bytes, meta, diags) {
            Ok(m) => {
                meta.push("decoded as: MIX (sniffed)".into());
                return Ok(m);
            }
            Err(e) => diag(diags, Level::Debug, format!("fallback MIX: {e}")),
        }
    } else {
        diag(diags, Level::Debug, "fallback MIX: header not plausible");
    }
    Err("no decoder matched the bytes".into())
}

fn decode(
    graph: &Graph,
    idx: usize,
    meta: &mut Vec<String>,
    autoplay: bool,
    diags: &mut Vec<Diag>,
) -> Result<Media, String> {
    let node = &graph.nodes[idx];
    let bytes = load_bytes(graph, idx)?;
    meta.push(format!("bytes: {}", bytes.len()));
    diag(diags, Level::Debug, format!("bytes: {}, first: {}", bytes.len(), hex_head(&bytes, 16)));
    // Untyped nodes get one canonical sniff for the initial dispatch;
    // typed nodes keep their graph kind. The try-each-decoder fallback
    // below still runs on any primary failure.
    let effective_kind = match node.kind {
        NodeKind::Entry | NodeKind::Other | NodeKind::IniSection | NodeKind::IniKey => {
            match cnc_deps::detect_kind(&node.label, &bytes) {
                NodeKind::Entry | NodeKind::Other | NodeKind::IniSection | NodeKind::IniKey => {
                    node.kind
                }
                detected => detected,
            }
        }
        k => k,
    };
    if effective_kind != node.kind {
        diag(
            diags,
            Level::Debug,
            format!("sniffed kind {effective_kind:?} (node kind {:?})", node.kind),
        );
    }
    let primary = match effective_kind {
        NodeKind::Archive => archive_media(&bytes, meta, diags),
        NodeKind::Palette => palette_media(&bytes),
        NodeKind::Shape => match cnc_shp::decode(&bytes) {
            Ok(shape) => {
                diag(diags, Level::Debug, "SHP: ok");
                Ok(shp_media(shape, best_palette(graph, idx), meta))
            }
            Err(e) => {
                diag(diags, Level::Debug, format!("SHP: {e}"));
                Err(format!("SHP: {e}"))
            }
        },
        NodeKind::Video => {
            let is_vqa = (bytes.len() >= 12 && &bytes[0..4] == b"FORM" && &bytes[8..12] == b"WVQA")
                || bytes.starts_with(b"VQHD");
            if is_vqa {
                match cnc_vqa::decode_vqa(&bytes) {
                    Ok(v) => {
                        diag(diags, Level::Debug, "VQA: ok");
                        Ok(vqa_media(v, autoplay, meta, diags))
                    }
                    Err(e) => {
                        diag(diags, Level::Debug, format!("VQA: {e}"));
                        Err(format!("VQA: {e}"))
                    }
                }
            } else {
                match cnc_vqa::decode_wsa(&bytes) {
                    Ok(a) => {
                        diag(diags, Level::Debug, "WSA: ok");
                        Ok(wsa_media(a, meta))
                    }
                    Err(e) => {
                        diag(diags, Level::Debug, format!("WSA: {e}"));
                        Err(format!("WSA: {e}"))
                    }
                }
            }
        }
        NodeKind::Audio => match cnc_aud::Audio::decode(&bytes) {
            Ok(a) => {
                diag(diags, Level::Debug, "AUD: ok");
                Ok(audio_media(a, autoplay, meta, diags))
            }
            Err(e) => {
                diag(diags, Level::Debug, format!("AUD: {e:?}"));
                Err(format!("AUD: {e:?}"))
            }
        },
        NodeKind::Image => match cnc_imaging::load_image(&bytes, &node.label) {
            Ok(img) => {
                diag(diags, Level::Debug, "image: ok");
                Ok(image_media(img, meta))
            }
            Err(e) => {
                diag(diags, Level::Debug, format!("image: {e:?}"));
                if let Some(m) = fnt_media(&bytes, meta) {
                    diag(diags, Level::Debug, "font: ok");
                    Ok(m)
                } else if let Some(m) = tileset_media(&bytes, graph, idx, meta, diags) {
                    Ok(m)
                } else {
                    Err(format!("image: {e:?}"))
                }
            }
        },
        NodeKind::IniKey | NodeKind::IniSection | NodeKind::Other | NodeKind::Entry => {
            if bytes.is_empty() {
                return Err("no data".into());
            }
            if let Some(m) = text_media(&bytes, meta) {
                diag(diags, Level::Debug, "text: ok");
                Ok(m)
            } else {
                Err("untyped binary asset".into())
            }
        }
    };
    match primary {
        Ok(m) => Ok(m),
        Err(primary_err) => {
            if matches!(node.kind, NodeKind::Archive | NodeKind::Palette) {
                return Err(primary_err);
            }
            diag(
                diags,
                Level::Warn,
                format!("primary decode failed ({primary_err}); trying fallbacks"),
            );
            match fallback_media(&bytes, graph, idx, &node.label, meta, diags, autoplay) {
                Ok(m) => Ok(m),
                Err(f) => {
                    let mut hex = String::new();
                    for b in bytes.iter().take(32) {
                        hex.push_str(&format!("{b:02X} "));
                    }
                    meta.push(format!("head: {hex}"));
                    if let Some(prefix) = text_prefix(&bytes) {
                        meta.push(format!("text prefix: {prefix}"));
                    }
                    Err(format!("{primary_err}; {f}"))
                }
            }
        }
    }
}

fn hex_head(bytes: &[u8], n: usize) -> String {
    let mut out = String::new();
    for b in bytes.iter().take(n) {
        out.push_str(&format!("{b:02X}"));
    }
    out
}

fn spawn_wav(wav: &Path) -> Option<Child> {
    let arg = wav.to_string_lossy().to_string();
    let attempts: [(&str, Vec<String>); 4] = [
        ("pw-play", vec![arg.clone()]),
        ("paplay", vec![arg.clone()]),
        ("ffplay", vec!["-nodisp".into(), "-autoexit".into(), "-loglevel".into(), "quiet".into(), arg.clone()]),
        ("aplay", vec![arg.clone()]),
    ];
    for (cmd, args) in attempts {
        let Ok(child) = Command::new(cmd)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        else {
            continue;
        };
        return Some(child);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use cnc_deps::{EdgeKind, NodeKind};

    #[test]
    fn detail_heads_parse() {
        let a = "offset=1 size=2";
        assert_eq!(a.split_once(" offset="), None);
        let h = "/tmp/a.mix:123 offset=4 size=5".split_once(" offset=").unwrap().0;
        assert_eq!(h, "/tmp/a.mix:123");
        let (_, id) = h.rsplit_once(':').unwrap();
        assert_eq!(id, "123");
    }

    #[test]
    fn loads_shape_from_mix() {
        // Build a one-frame SHP and put it in a classic MIX, then make a graph
        // node that points at it like cncdeps does.
        let dir = std::env::temp_dir().join(format!("cncdepview-preview-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mix_path = dir.join("T.MIX");
        let mut shp = Vec::new();
        shp.extend_from_slice(&1u16.to_le_bytes());
        shp.extend_from_slice(&[0u8; 4]);
        shp.extend_from_slice(&4u16.to_le_bytes());
        shp.extend_from_slice(&4u16.to_le_bytes());
        shp.extend_from_slice(&16u16.to_le_bytes());
        shp.extend_from_slice(&0u16.to_le_bytes());
        let table = 14 + 3 * 8;
        shp.extend_from_slice(&((table as u32) | (0x80 << 24)).to_le_bytes());
        shp.extend_from_slice(&0u32.to_le_bytes());
        shp.extend_from_slice(&((table + 18) as u32).to_le_bytes());
        shp.extend_from_slice(&0u32.to_le_bytes());
        shp.extend_from_slice(&[0u8; 8]);
        shp.extend_from_slice(&[0x90]);
        shp.extend_from_slice(&[1u8; 16]);
        shp.push(0x80);
        cnc_mix::create(&mix_path, &[("S.SHP".to_string(), shp)]).unwrap();
        let id = cnc_mix::crc_name("S.SHP");
        let mut g = Graph::default();
        let root = g.add_node("T.MIX", NodeKind::Archive, mix_path.display().to_string());
        let node = g.add_node(
            &format!("{id:08X}"),
            NodeKind::Shape,
            format!("{}:{} offset=0 size=18", mix_path.display(), id),
        );
        g.add_edge(root, node, EdgeKind::Contains, "");
        let p = Preview::load(&g, node.0 as usize);
        assert!(matches!(p.media, Media::Anim { .. }), "got {:?}", p.title);
        let _ = std::fs::remove_dir_all(&dir);
    }
}