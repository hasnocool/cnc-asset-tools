//! Asset preview for a selected graph node: locate the bytes behind a node
//! (top-level or nested MIX entry), sniff/decode them, and drive playback.

use cnc_deps::{Graph, NodeKind};
use cnc_imaging::Image;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

static SEQ: AtomicU64 = AtomicU64::new(0);

pub struct Preview {
    pub title: String,
    pub kind: NodeKind,
    pub meta: Vec<String>,
    pub media: Media,
}

pub enum Media {
    Error(String),
    Text,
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
}

impl AudioTrack {
    pub fn new(samples: Vec<i16>, sample_rate: u32, channels: u8) -> AudioTrack {
        let wav = tmp_path("wav");
        let audio = cnc_aud::Audio::new(sample_rate, channels, samples.clone());
        let _ = std::fs::write(&wav, cnc_aud::wav_bytes(&audio));
        let player = spawn_wav(&wav);
        let playing = player.is_some();
        AudioTrack { samples, sample_rate, channels, wav, player, playing }
    }

    fn stop(&mut self) {
        if let Some(mut p) = self.player.take() {
            let _ = p.kill();
            let _ = p.wait();
        }
        self.playing = false;
    }

    fn start(&mut self) {
        if self.player.is_none() {
            let audio = cnc_aud::Audio::new(self.sample_rate, self.channels, self.samples.clone());
            let _ = std::fs::write(&self.wav, cnc_aud::wav_bytes(&audio));
            self.player = spawn_wav(&self.wav);
        }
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
        let media = match decode(graph, idx, &mut meta, autoplay) {
            Ok(m) => m,
            Err(e) => Media::Error(e),
        };
        Preview { title, kind: node.kind, meta, media }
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
        false
    }

    pub fn next_tick(&self) -> Option<Instant> {
        match &self.media {
            Media::Anim { playing: true, next, .. } => Some(*next),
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

/// Split a node detail into the archive bytes behind it.
pub fn load_bytes(graph: &Graph, idx: usize) -> Result<Vec<u8>, String> {
    let node = &graph.nodes[idx];
    let detail = node.detail.split(" [").next().unwrap_or("");
    if detail.is_empty() {
        return Err("no source path in node detail".into());
    }
    let head = detail.split_once(" offset=").map(|(h, _)| h).unwrap_or(detail);
    if let Some((outer, id_hex)) = head.split_once('!') {
        let outer_bytes = read_simple(outer, node)?;
        let tmp = tmp_path("mix");
        std::fs::write(&tmp, &outer_bytes).map_err(|e| format!("temp: {e}"))?;
        let nested = cnc_mix::MixArchive::open(&tmp).map_err(|e| format!("nested MIX: {e:?}"))?;
        let _ = std::fs::remove_file(&tmp);
        let id = u32::from_str_radix(id_hex.trim(), 16)
            .map_err(|_| format!("bad nested id '{id_hex}'"))?;
        nested
            .read(id)
            .map(|b| b.to_vec())
            .ok_or_else(|| format!("nested entry {id:08X} missing"))
    } else if let Some((path, id)) = head.rsplit_once(':') {
        let id: u32 = id.trim().parse().map_err(|_| format!("bad entry id '{id}'"))?;
        let archive = cnc_mix::MixArchive::open(Path::new(path.trim()))
            .map_err(|e| format!("{path}: {e:?}"))?;
        archive
            .read(id)
            .map(|b| b.to_vec())
            .ok_or_else(|| format!("entry {id:08X} missing from {path}"))
    } else {
        std::fs::read(head).map_err(|e| format!("{head}: {e}"))
    }
}

fn read_simple(spec: &str, node: &cnc_deps::Node) -> Result<Vec<u8>, String> {
    if let Some((path, id)) = spec.rsplit_once(':') {
        if spec.contains('!') {
            return Err("nested nested archives unsupported".into());
        }
        let id: u32 = id.trim().parse().map_err(|_| format!("bad entry id '{id}'"))?;
        let archive = cnc_mix::MixArchive::open(Path::new(path.trim()))
            .map_err(|e| format!("{path}: {e:?}"))?;
        archive
            .read(id)
            .map(|b| b.to_vec())
            .ok_or_else(|| format!("entry {id:08X} missing from {path}"))
    } else {
        std::fs::read(spec).map_err(|e| format!("{}: {e}", node.detail))
    }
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

fn decode(graph: &Graph, idx: usize, meta: &mut Vec<String>, autoplay: bool) -> Result<Media, String> {
    let node = &graph.nodes[idx];
    let bytes = load_bytes(graph, idx)?;
    meta.push(format!("bytes: {}", bytes.len()));
    match node.kind {
        NodeKind::Archive => {
            let tmp = tmp_path("mix");
            std::fs::write(&tmp, &bytes).map_err(|e| format!("temp: {e}"))?;
            let res = cnc_mix::MixArchive::open(&tmp);
            let _ = std::fs::remove_file(&tmp);
            match res {
                Ok(a) => {
                    meta.push(format!("archive entries: {}", a.entries().len()));
                    Ok(Media::Archive { entries: a.entries().len() })
                }
                Err(e) => Err(format!("MIX: {e:?}")),
            }
        }
        NodeKind::Palette => {
            if bytes.len() >= 768 {
                let mut pal = [0u8; 768];
                pal.copy_from_slice(&bytes[..768]);
                Ok(Media::Palette(pal))
            } else {
                Err(format!("palette too short: {} bytes", bytes.len()))
            }
        }
        NodeKind::Shape => match cnc_shp::decode(&bytes) {
            Ok(shape) => {
                let palette = best_palette(graph, idx);
                meta.push(format!("size: {}x{}", shape.width, shape.height));
                meta.push(format!("frames: {}", shape.frames.len()));
                meta.push(format!(
                    "palette: {}",
                    if palette.is_some() { "found in graph" } else { "grayscale (no palette found)" }
                ));
                let frames: Vec<Vec<u8>> = shape.frames.iter().map(|f| f.indices.clone()).collect();
                Ok(Media::Anim {
                    width: shape.width as u32,
                    height: shape.height as u32,
                    fps: 10.0,
                    frames,
                    palettes: Vec::new(),
                    fallback: palette,
                    frame: 0,
                    playing: true,
                    next: Instant::now(),
                    audio: None,
                })
            }
            Err(shp_err) => {
                // Header overlap: some WSA animations were typed as Shape.
                let a = cnc_vqa::decode_wsa(&bytes).map_err(|_| format!("SHP: {shp_err}"))?;
                meta.push("container: WSA (typed as Shape by header)".into());
                meta.push(format!("size: {}x{}", a.width, a.height));
                meta.push(format!("frames: {}", a.frames.len()));
                meta.push(format!("fps: {:.2}", a.fps));
                Ok(Media::Anim {
                    width: a.width,
                    height: a.height,
                    fps: a.fps.max(1.0),
                    frames: a.frames,
                    palettes: a.frame_palettes,
                    fallback: a.palette,
                    frame: 0,
                    playing: true,
                    next: Instant::now(),
                    audio: None,
                })
            }
        },
        NodeKind::Video => {
            if bytes.len() >= 12 && &bytes[0..4] == b"FORM" || bytes.starts_with(b"VQHD") {
                let vqa = cnc_vqa::decode_vqa(&bytes).map_err(|e| format!("VQA: {e}"))?;
                let a = vqa.animation;
                meta.push(format!("size: {}x{}", a.width, a.height));
                meta.push(format!("frames: {}", a.frames.len()));
                meta.push(format!("fps: {:.2}", a.fps));
                let audio = match vqa.audio {
                    Some(au) => {
                        meta.push(format!(
                            "audio: {} Hz, {} ch, {:.2}s",
                            au.sample_rate,
                            au.channels,
                            au.samples.len() as f64
                                / (au.sample_rate as f64 * au.channels.max(1) as f64)
                        ));
                        Some(au)
                    }
                    None => {
                        meta.push("audio: none".into());
                        None
                    }
                };
                let audio_track = audio.map(|au| {
                    let mut t = AudioTrack::new(au.samples, au.sample_rate, au.channels);
                    if !autoplay {
                        t.stop();
                    }
                    t
                });
                if let Some(track) = &audio_track {
                    let available = track.player.is_some() || std::path::Path::new(&track.wav).exists();
                    meta.push(format!(
                        "audio playback: {}",
                        if available { "ready (p play/pause)" } else { "no player found (animation only)" }
                    ));
                }
                Ok(Media::Anim {
                    width: a.width,
                    height: a.height,
                    fps: a.fps.max(1.0),
                    frames: a.frames,
                    palettes: a.frame_palettes,
                    fallback: a.palette,
                    frame: 0,
                    playing: true,
                    next: Instant::now(),
                    audio: audio_track,
                })
            } else {
                let a = cnc_vqa::decode_wsa(&bytes).map_err(|e| format!("WSA: {e}"))?;
                meta.push(format!("size: {}x{}", a.width, a.height));
                meta.push(format!("frames: {}", a.frames.len()));
                meta.push(format!("fps: {:.2} (WSA default)", a.fps));
                Ok(Media::Anim {
                    width: a.width,
                    height: a.height,
                    fps: a.fps.max(1.0),
                    frames: a.frames,
                    palettes: a.frame_palettes,
                    fallback: a.palette,
                    frame: 0,
                    playing: true,
                    next: Instant::now(),
                    audio: None,
                })
            }
        }
        NodeKind::Audio => {
            let audio = cnc_aud::Audio::decode(&bytes).map_err(|e| format!("AUD: {e:?}"))?;
            let dur = audio.samples.len() as f64
                / (audio.sample_rate as f64 * audio.channels.max(1) as f64);
            meta.push(format!("rate: {} Hz", audio.sample_rate));
            meta.push(format!("channels: {}", audio.channels));
            meta.push(format!("samples: {}", audio.samples.len()));
            meta.push(format!("duration: {dur:.2}s"));
            let mut track = AudioTrack::new(audio.samples, audio.sample_rate, audio.channels);
            let available = track.player.is_some() || std::path::Path::new(&track.wav).exists();
            if !autoplay {
                track.stop();
            }
            meta.push(format!(
                "audio playback: {}",
                if available { "ready (p play/pause)" } else { "no player found (waveform only)" }
            ));
            Ok(Media::Audio(track))
        }
        NodeKind::Image => {
            let img = cnc_imaging::load_image(&bytes, &node.label)
                .map_err(|e| format!("image: {e:?}"))?;
            meta.push(format!("size: {}x{}", img.width, img.height));
            Ok(Media::Image(img))
        }
        NodeKind::IniKey | NodeKind::IniSection | NodeKind::Other | NodeKind::Entry => {
            if bytes.is_empty() {
                return Err("no data".into());
            }
            let mut hex = String::new();
            for b in bytes.iter().take(32) {
                hex.push_str(&format!("{b:02X} "));
            }
            meta.push(format!("head: {hex}"));
            Ok(Media::Text)
        }
    }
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
