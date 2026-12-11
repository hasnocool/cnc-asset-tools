//! Westwood VQA video and WSA animation decoders.
//!
//! # VQA
//!
//! Supports the classic IFF container (`FORM`/`WVQA`) used by the shipped
//! C&C Remastered movies: VQA versions 1 and 2 with a 256-colour palette.
//! Chunk sizes are big-endian, 6-bit palettes are expanded to 8-bit, and
//! frames are paletted index maps.
//!
//! Chunks handled: `VQHD` (header), `PALT`, `CPL0`/`CPLZ` (palette),
//! `CBF0`/`CBFZ` (full codebook), `CBP0`/`CBPZ` (partial codebook
//! accumulation), `VPTZ`/`VPTR`/`VPRZ` (frame data), `VQFR` (v2 frame
//! group), `VQFL` (v2 full codebook), `FINF` (ignored), and `SND0`/`SND1`/
//! `SND2` audio. Format80 RLE and the split lobyte/hibyte codebook index
//! scheme follow the reference algorithm.
//!
//! Not supported (named errors): VQA3 high-colour files (no palette) and
//! unknown chunk layouts that would decode to a non-conforming frame.
//!
//! # WSA
//!
//! Command & Conquer header (`frames`, x/y, width, height, delta size,
//! flags, `frames + 2` file offsets, optional 768-byte palette), LCW-
//! compressed Westwood XOR-delta frames applied to a persistent buffer.
//! Files without an initial state (first offset 0) start from a cleared
//! buffer, per the format's documented behaviour.
use cnc_imaging::Image;

const MAX_VECTORS: usize = 0x10000;

/// Total decoded-pixel budget across all frames (256M pixels). Per-frame
/// pixels are capped separately at 16M; this bounds whole-animation memory
/// for VQA, WSA, and SHP-style frame accumulation.
pub const MAX_TOTAL_PIXELS: u64 = 268_435_456;

fn check_total_budget(frames: usize, pixels: usize) -> Result<(), VqaError> {
    let total = (frames as u64).checked_mul(pixels as u64).ok_or_else(|| {
        VqaError::Unsupported("total decoded pixels overflow".into())
    })?;
    if total > MAX_TOTAL_PIXELS {
        return Err(VqaError::Unsupported(format!(
            "total decoded {total} pixels exceeds {MAX_TOTAL_PIXELS}"
        )));
    }
    Ok(())
}

fn add_frame_pixels(total: u64, frame_pixels: usize) -> Result<u64, VqaError> {
    let next = total
        .checked_add(frame_pixels as u64)
        .ok_or_else(|| VqaError::Unsupported("total decoded pixels overflow".into()))?;
    if next > MAX_TOTAL_PIXELS {
        return Err(VqaError::Unsupported(format!(
            "total decoded {next} pixels exceeds {MAX_TOTAL_PIXELS}"
        )));
    }
    Ok(next)
}
const FORMAT80_STEP_LIMIT: usize = 1 << 22;

#[derive(Debug)]
pub enum VqaError {
    BadMagic,
    Truncated,
    Unsupported(String),
    Io(std::io::Error),
}

impl std::fmt::Display for VqaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            VqaError::BadMagic => write!(f, "bad VQA/WSA magic"),
            VqaError::Truncated => write!(f, "truncated VQA/WSA data"),
            VqaError::Unsupported(s) => write!(f, "unsupported variant: {s}"),
            VqaError::Io(e) => write!(f, "IO error: {e}"),
        }
    }
}

impl std::error::Error for VqaError {}

/// A decoded paletted animation.
pub struct Animation {
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    /// Palette index maps, one `width * height` buffer per frame.
    pub frames: Vec<Vec<u8>>,
    /// Embedded 8-bit RGB palette when the source carries one (the first
    /// palette seen; VQA can change it mid-stream).
    pub palette: Option<[u8; 768]>,
    /// Per-frame palette in effect when the frame was decoded, aligned with
    /// `frames`. Empty for formats without palette updates (WSA).
    pub frame_palettes: Vec<Option<[u8; 768]>>,
}

impl Animation {
    /// Palette in effect for frame `i`, falling back to `fallback`.
    pub fn frame_palette(&self, i: usize, fallback: Option<[u8; 768]>) -> Option<[u8; 768]> {
        self.frame_palettes
            .get(i)
            .and_then(|p| *p)
            .or(fallback)
            .or(self.palette)
    }

    /// Convert every frame to RGBA with `palette` (index 0 stays opaque).
    pub fn render_rgba(&self, palette: &[u8; 768]) -> Vec<Image> {
        self.frames
            .iter()
            .map(|f| Image::from_indices(self.width, self.height, f, palette, None))
            .collect()
    }
}

/// Decoded PCM audio attached to a VQA.
pub struct VqaAudio {
    pub sample_rate: u32,
    pub channels: u8,
    pub samples: Vec<i16>,
}

pub struct Vqa {
    pub animation: Animation,
    pub audio: Option<VqaAudio>,
}

// ---------------------------------------------------------------------------
// VQA
// ---------------------------------------------------------------------------

struct VqaState {
    version: u16,
    width: usize,
    height: usize,
    vec_w: usize,
    vec_h: usize,
    partial_count: i32,
    countdown: i32,
    codebook: Vec<u8>,
    next_codebook: Vec<u8>,
    decode_buffer: Vec<u8>,
    palette: Option<[u8; 768]>,
    fps: f64,
    total_pixels: u64,
}

impl VqaState {
    fn new(header: &[u8]) -> Result<Self, VqaError> {
        if header.len() < 42 {
            return Err(VqaError::Truncated);
        }
        let version = u16::from_le_bytes([header[0], header[1]]);
        if version != 1 && version != 2 {
            return Err(VqaError::Unsupported(format!(
                "VQA version {version} (only paletted v1/v2)"
            )));
        }
        let width = u16::from_le_bytes([header[6], header[7]]) as usize;
        let height = u16::from_le_bytes([header[8], header[9]]) as usize;
        let vec_w = header[10] as usize;
        let vec_h = header[11] as usize;
        if width.checked_mul(height).map(|p| p > 16_000_000).unwrap_or(true) {
            return Err(VqaError::Unsupported(format!(
                "frame {width}x{height} exceeds 16M pixels"
            )));
        }
        if width == 0 || height == 0 || vec_w != 4 || !(vec_h == 2 || vec_h == 4) {
            return Err(VqaError::Unsupported(format!(
                "vector/geometry {width}x{height} block {vec_w}x{vec_h}"
            )));
        }
        let fps = match header[12] {
            1..=30 => header[12] as f64,
            _ => 15.0,
        };
        let partial_count = header[13].max(1) as i32;
        // Palette entries are 6-bit in v1/v2; colours bytes 14..16 are not
        // needed beyond the version check.
        let vectors = if vec_h == 4 { 0x10000 } else { 0x1000 };
        let entry = 4 * vec_h;
        let mut codebook = vec![0u8; vectors * entry];
        let solid_base = if vec_h == 4 { 0xFF00 } else { 0xF00 };
        for i in 0..0x100 {
            let v = i as u8;
            let start = (solid_base + i) * entry;
            for b in codebook[start..start + entry].iter_mut() {
                *b = v;
            }
        }
        Ok(Self {
            version,
            width,
            height,
            vec_w,
            vec_h,
            partial_count,
            countdown: partial_count,
            codebook,
            next_codebook: Vec::new(),
            decode_buffer: vec![
                0u8;
                (width / vec_w) * (height / vec_h) * 2
            ],
            palette: None,
            fps,
            total_pixels: 0,
        })
    }

    fn palette_or_ramp(&self) -> Option<[u8; 768]> {
        self.palette
    }

    /// Process one frame-group's chunks (the body of a VQFR, or the v1
    /// chunks accumulated up to a frame). A frame is pushed for each
    /// `VPTZ`/`VPTR`/`VPRZ` encountered.
    fn process_group(
        &mut self,
        chunks: &[(&[u8; 4], &[u8])],
        frames: &mut Vec<Vec<u8>>,
        frame_palettes: &mut Vec<Option<[u8; 768]>>,
    ) -> Result<(), VqaError> {
        // 1. Palette.
        if let Some((_, d)) = chunks.iter().find(|(t, _)| **t == *b"CPL0") {
            self.set_palette_raw(d)?;
        }
        if let Some((_, d)) = chunks.iter().find(|(t, _)| **t == *b"CPLZ") {
            let mut pal = [0u8; 768];
            format80(d, &mut pal, false)?;
            self.palette = Some(pal);
        }
        // 2. Full codebook.
        if let Some((_, d)) = chunks.iter().find(|(t, _)| **t == *b"CBF0") {
            let n = d.len().min(self.codebook.len());
            self.codebook[..n].copy_from_slice(&d[..n]);
        }
        if let Some((_, d)) = chunks.iter().find(|(t, _)| **t == *b"CBFZ") {
            format80(d, &mut self.codebook, false)?;
        }
        // 3. Frame data.
        let mut rendered = false;
        for (tag, d) in chunks {
            if **tag == *b"VPTZ" || **tag == *b"VPRZ" {
                let mut buf = std::mem::take(&mut self.decode_buffer);
                let res = format80(d, &mut buf, true);
                self.decode_buffer = buf;
                res?;
            } else if **tag == *b"VPTR" {
                let n = d.len().min(self.decode_buffer.len());
                self.decode_buffer[..n].copy_from_slice(&d[..n]);
            } else {
                continue;
            }
            self.total_pixels = add_frame_pixels(self.total_pixels, self.width * self.height)?;
            let frame = self.render_frame()?;
            frame_palettes.push(self.palette);
            frames.push(frame);
            rendered = true;
        }
        let _ = rendered;
        // 4. Partial codebook accumulation (after the frame, matching the
        //    reference decoder).
        let mut advanced = false;
        for (tag, d) in chunks {
            if **tag == *b"CBP0" || **tag == *b"CBPZ" {
                self.next_codebook.extend_from_slice(d);
                self.countdown -= 1;
                advanced = true;
            }
        }
        if advanced && self.countdown <= 0 {
            if chunks.iter().any(|(t, _)| **t == *b"CBPZ") {
                let next = std::mem::take(&mut self.next_codebook);
                let mut buf = std::mem::take(&mut self.codebook);
                let res = format80(&next, &mut buf, false);
                self.next_codebook = next;
                self.codebook = buf;
                res?;
            } else {
                let n = self.next_codebook.len().min(self.codebook.len());
                self.codebook[..n].copy_from_slice(&self.next_codebook[..n]);
            }
            self.next_codebook.clear();
            self.countdown = self.partial_count;
        }
        Ok(())
    }

    fn set_palette_raw(&mut self, data: &[u8]) -> Result<(), VqaError> {
        if data.len() < 3 {
            return Err(VqaError::Truncated);
        }
        // Palette chunks can carry fewer than 256 entries (753 bytes = 251
        // colours in shipped movies); remaining entries stay black.
        let mut pal = [0u8; 768];
        for i in 0..data.len().min(768) {
            let v = data[i] & 0x3F;
            let c = (v << 2) | ((v << 2) >> 6);
            pal[i] = c;
        }
        self.palette = Some(pal);
        Ok(())
    }

    fn render_frame(&self) -> Result<Vec<u8>, VqaError> {
        let mut frame = vec![0u8; self.width * self.height];
        let shift = if self.vec_h == 4 { 4 } else { 3 };
        let half = self.decode_buffer.len() / 2;
        let mut block = 0usize;
        for y in (0..self.height).step_by(self.vec_h) {
            for x in (0..self.width).step_by(4) {
                let (lo, hi) = if self.version == 1 {
                    let lo = *self.decode_buffer.get(block * 2).ok_or(VqaError::Truncated)?;
                    let hi = *self
                        .decode_buffer
                        .get(block * 2 + 1)
                        .ok_or(VqaError::Truncated)?;
                    (lo, hi)
                } else {
                    let lo = *self.decode_buffer.get(block).ok_or(VqaError::Truncated)?;
                    let hi = *self
                        .decode_buffer
                        .get(half + block)
                        .ok_or(VqaError::Truncated)?;
                    (lo, hi)
                };
                block += 1;

                if self.version == 1 && hi == 0xFF {
                    let v = 255 - lo;
                    for row in 0..self.vec_h {
                        let off = (y + row) * self.width + x;
                        for col in 0..4.min(self.width - x) {
                            frame[off + col] = v;
                        }
                    }
                    continue;
                }
                let index = if self.version == 1 {
                    (((hi as usize) << 8 | lo as usize) >> 3) << shift
                } else {
                    (((hi as usize) << 8) | lo as usize) << shift
                };
                if index + 4 * self.vec_h > self.codebook.len() {
                    return Err(VqaError::Truncated);
                }
                for row in 0..self.vec_h {
                    let src = index + row * 4;
                    let dst = (y + row) * self.width + x;
                    let n = 4.min(self.width - x);
                    frame[dst..dst + n].copy_from_slice(&self.codebook[src..src + n]);
                }
            }
        }
        Ok(frame)
    }
}

/// Decode a VQA movie/VQA-magic animation from raw bytes.
pub fn decode_vqa(bytes: &[u8]) -> Result<Vqa, VqaError> {
    let (chunks, limit) = collect_chunks(bytes)?;
    if chunks.is_empty() {
        return Err(VqaError::BadMagic);
    }
    let header = chunks
        .iter()
        .find(|(t, _)| **t == *b"VQHD")
        .map(|(_, d)| *d)
        .ok_or(VqaError::BadMagic)?;
    let mut state = VqaState::new(header)?;
    let mut frames: Vec<Vec<u8>> = Vec::new();
    let mut frame_palettes: Vec<Option<[u8; 768]>> = Vec::new();
    let mut audio_chunks: Vec<(u8, &[u8])> = Vec::new(); // tag digit, payload
    let mut pending: Vec<(&[u8; 4], &[u8])> = Vec::new();

    for (tag, data) in &chunks {
        match *tag {
            b"VQHD" => {}
            b"FINF" | b"PALT" => {
                if **tag == *b"PALT" && data.len() >= 768 {
                    let mut pal = [0u8; 768];
                    for i in 0..768 {
                        let v = data[i] & 0x3F;
                        pal[i] = (v << 2) | ((v << 2) >> 6);
                    }
                    state.palette = Some(pal);
                }
            }
            b"SND0" | b"SND1" | b"SND2" => {
                audio_chunks.push((tag[3].wrapping_sub(b'0'), data));
            }
            b"VQFR" => {
                let sub = collect_chunks(data)?.0;
                let refs: Vec<(&[u8; 4], &[u8])> = sub.iter().map(|(t, d)| (*t, *d)).collect();
                state.process_group(&refs, &mut frames, &mut frame_palettes)?;
                pending.clear();
            }
            b"VPTZ" | b"VPTR" | b"VPRZ" => {
                pending.push((tag, data));
                let refs: Vec<(&[u8; 4], &[u8])> = pending.iter().copied().collect();
                state.process_group(&refs, &mut frames, &mut frame_palettes)?;
                pending.clear();
            }
            b"CBF0" | b"CBFZ" | b"CBP0" | b"CBPZ" | b"CPL0" | b"CPLZ" => {
                pending.push((tag, data));
            }
            b"VQFL" => {
                // v2 full codebook chunk: raw table of vectors.
                let n = data.len().min(state.codebook.len());
                state.codebook[..n].copy_from_slice(&data[..n]);
            }
            _ => {}
        }
    }
    let _ = limit;

    if frames.is_empty() {
        return Err(VqaError::Truncated);
    }
    let palette = state.palette_or_ramp();
    let animation = Animation {
        width: state.width as u32,
        height: state.height as u32,
        fps: state.fps,
        frames,
        palette,
        frame_palettes,
    };
    let audio = build_audio(&audio_chunks, header)?;
    Ok(Vqa { animation, audio })
}

fn build_audio(
    chunks: &[(u8, &[u8])],
    header: &[u8],
) -> Result<Option<VqaAudio>, VqaError> {
    if chunks.is_empty() {
        return Ok(None);
    }
    let sample_rate = u16::from_le_bytes([header[24], header[25]]) as u32;
    let sample_rate = if sample_rate == 0 { 22050 } else { sample_rate };
    let channels = header[26].clamp(1, 2);
    let bps = header[27];
    let mut samples: Vec<i16> = Vec::new();
    // ADPCM predictor/step state persists across SND2 chunks, so the
    // payload is concatenated and decoded as one stream.
    let mut adpcm: Vec<u8> = Vec::new();
    for (tag, data) in chunks {
        match tag {
            0 | 1 => {
                // SND0/SND1: raw PCM, 8- or 16-bit.
                if bps == 16 {
                    for ch in data.chunks_exact(2) {
                        samples.push(i16::from_le_bytes([ch[0], ch[1]]));
                    }
                } else {
                    for &b in *data {
                        samples.push(((b as i16) - 128) << 8);
                    }
                }
            }
            2 => adpcm.extend_from_slice(data),
            _ => {}
        }
    }
    if !adpcm.is_empty() {
        samples.extend(cnc_aud::ima::decode_blocks(&adpcm, 0, channels as usize));
    }
    if samples.is_empty() {
        return Ok(None);
    }
    Ok(Some(VqaAudio {
        sample_rate,
        channels: channels as u8,
        samples,
    }))
}

/// Walk an IFF-style chunk list. Handles the optional `FORM`/`WVQA`
/// container; chunk sizes are big-endian and odd payloads are padded.
fn collect_chunks(bytes: &[u8]) -> Result<(Vec<(&[u8; 4], &[u8])>, usize), VqaError> {
    let (mut pos, limit) = if bytes.len() >= 12 && &bytes[0..4] == b"FORM" {
        if &bytes[8..12] != b"WVQA" {
            return Err(VqaError::BadMagic);
        }
        let declared = u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
        (12usize, (8 + declared).min(bytes.len()))
    } else {
        (0usize, bytes.len())
    };
    let mut out = Vec::new();
    while pos + 8 <= limit {
        let tag: &[u8; 4] = bytes[pos..pos + 4].try_into().unwrap();
        let size = u32::from_be_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]) as usize;
        let start = pos + 8;
        if start + size > limit {
            return Err(VqaError::Truncated);
        }
        out.push((tag, &bytes[start..start + size]));
        pos = start + size + (size & 1);
    }
    Ok((out, limit))
}

/// Format80 RLE, as used by VQA frames and codebooks.
fn format80(src: &[u8], dest: &mut [u8], check_full: bool) -> Result<(), VqaError> {
    let mut relative = false;
    let mut si = 0usize;
    if !src.is_empty() && src[0] == 0 {
        relative = true;
        si = 1;
    }
    let start = si;
    let mut di = 0usize;
    while si - start < src.len() && si < src.len() {
        let op = src[si];
        si += 1;
        if op == 0x80 {
            break;
        }
        match op {
            0xFF => {
                if si + 4 > src.len() {
                    return Err(VqaError::Truncated);
                }
                let count = u16::from_le_bytes([src[si], src[si + 1]]) as usize;
                si += 2;
                let mut pos = u16::from_le_bytes([src[si], src[si + 1]]) as usize;
                si += 2;
                if relative {
                    pos = di.wrapping_sub(pos);
                }
                if di + count > dest.len() || pos + count > dest.len() {
                    return Err(VqaError::Truncated);
                }
                for i in 0..count {
                    dest[di + i] = dest[pos + i];
                }
                di += count;
            }
            0xFE => {
                if si + 3 > src.len() {
                    return Err(VqaError::Truncated);
                }
                let count = u16::from_le_bytes([src[si], src[si + 1]]) as usize;
                let color = src[si + 2];
                si += 3;
                if di + count > dest.len() {
                    return Err(VqaError::Truncated);
                }
                dest[di..di + count].fill(color);
                di += count;
            }
            op if op & 0xC0 == 0xC0 => {
                if si + 2 > src.len() {
                    return Err(VqaError::Truncated);
                }
                let count = (op & 0x3F) as usize + 3;
                let mut pos = u16::from_le_bytes([src[si], src[si + 1]]) as usize;
                si += 2;
                if relative {
                    pos = di.wrapping_sub(pos);
                }
                if di + count > dest.len() || pos + count > dest.len() {
                    return Err(VqaError::Truncated);
                }
                for i in 0..count {
                    dest[di + i] = dest[pos + i];
                }
                di += count;
            }
            op if op > 0x80 => {
                let count = (op & 0x3F) as usize;
                if si + count > src.len() || di + count > dest.len() {
                    return Err(VqaError::Truncated);
                }
                dest[di..di + count].copy_from_slice(&src[si..si + count]);
                si += count;
                di += count;
            }
            op => {
                let count = ((op & 0x70) >> 4) as usize + 3;
                if si >= src.len() {
                    return Err(VqaError::Truncated);
                }
                let pos = src[si] as usize | (((op & 0x0F) as usize) << 8);
                si += 1;
                if pos > di || di + count > dest.len() {
                    return Err(VqaError::Truncated);
                }
                for i in 0..count {
                    if di + i >= dest.len() {
                        return Err(VqaError::Truncated);
                    }
                    dest[di + i] = dest[di - pos + i];
                }
                di += count;
            }
        }
        if di > FORMAT80_STEP_LIMIT.max(dest.len()) {
            return Err(VqaError::Truncated);
        }
    }
    if check_full && di < dest.len() {
        // The reference decoder displays what it has and zero-fills the rest.
        dest[di..].fill(0);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// WSA
// ---------------------------------------------------------------------------

/// Decode a WSA animation. Palettes are expanded from 6-bit to 8-bit when
/// present; otherwise the caller renders with the theater `.PAL`.
pub fn decode_wsa(bytes: &[u8]) -> Result<Animation, VqaError> {
    if bytes.len() < 16 {
        return Err(VqaError::Truncated);
    }
    let frames = u16::from_le_bytes([bytes[0], bytes[1]]) as usize;
    let width = u16::from_le_bytes([bytes[6], bytes[7]]) as usize;
    let height = u16::from_le_bytes([bytes[8], bytes[9]]) as usize;
    let flags = u16::from_le_bytes([bytes[12], bytes[13]]);
    if frames == 0 || width == 0 || height == 0 {
        return Err(VqaError::BadMagic);
    }
    if width.saturating_mul(height) > 16_000_000 {
        return Err(VqaError::Unsupported(format!(
            "frame {width}x{height} exceeds 16M pixels"
        )));
    }
    check_total_budget(frames, width * height)?;
    let table = 14usize;
    let n_offsets = frames + 2;
    if table + n_offsets * 4 > bytes.len() {
        return Err(VqaError::Truncated);
    }
    let mut offsets = Vec::with_capacity(n_offsets);
    for i in 0..n_offsets {
        let o = table + i * 4;
        offsets.push(u32::from_le_bytes([
            bytes[o],
            bytes[o + 1],
            bytes[o + 2],
            bytes[o + 3],
        ]) as usize);
    }
    let mut palette = None;
    let mut palette_offset = 0usize;
    if flags & 0x01 != 0 {
        let pstart = table + n_offsets * 4;
        if pstart + 768 > bytes.len() {
            return Err(VqaError::Truncated);
        }
        let mut pal = [0u8; 768];
        for i in 0..768 {
            let v = bytes[pstart + i] & 0x3F;
            pal[i] = (v << 2) | ((v << 2) >> 6);
        }
        palette = Some(pal);
        palette_offset = 768;
    }

    let mut buffer = vec![0u8; width * height];
    let mut out = Vec::with_capacity(frames);
    for i in 0..frames {
        let start = offsets[i] + palette_offset;
        let end = offsets[i + 1] + palette_offset;
        if start == palette_offset && i == 0 && offsets[0] == 0 {
            // No initial state: this frame builds on a cleared buffer.
        }
        if start >= end || end > bytes.len() {
            return Err(VqaError::Truncated);
        }
        let mut delta = vec![0u8; width * height * 2 + 1024];
        let written = cnc_lcw_decode::uncompress(&bytes[start..end], &mut delta)
            .map_err(|_| VqaError::Truncated)?;
        delta.truncate(written);
        xor_delta(&delta, &mut buffer)?;
        out.push(buffer.clone());
    }
    Ok(Animation {
        width: width as u32,
        height: height as u32,
        fps: 15.0,
        frames: out,
        palette,
        frame_palettes: vec![palette; frames],
    })
}

/// Apply Westwood XOR-delta commands (Format 40) to `dest`.
fn xor_delta(src: &[u8], dest: &mut [u8]) -> Result<(), VqaError> {
    let mut sp = 0usize;
    let mut dp = 0usize;
    loop {
        if sp >= src.len() {
            break;
        }
        let op = src[sp];
        sp += 1;
        if op & 0x80 != 0 {
            if op != 0x80 {
                dp = dp.saturating_add((op & 0x7F) as usize);
            } else {
                if sp + 2 > src.len() {
                    return Err(VqaError::Truncated);
                }
                let raw = u16::from_le_bytes([src[sp], src[sp + 1]]);
                sp += 2;
                if raw == 0 {
                    break;
                }
                let kind = raw >> 14;
                let count = (raw & 0x3FFF) as usize;
                match kind {
                    0 | 1 => dp = dp.saturating_add(count),
                    2 => {
                        for _ in 0..count {
                            if dp >= dest.len() || sp >= src.len() {
                                return Err(VqaError::Truncated);
                            }
                            dest[dp] ^= src[sp];
                            dp += 1;
                            sp += 1;
                        }
                    }
                    3 => {
                        if sp >= src.len() {
                            return Err(VqaError::Truncated);
                        }
                        let value = src[sp];
                        sp += 1;
                        for _ in 0..count {
                            if dp >= dest.len() {
                                return Err(VqaError::Truncated);
                            }
                            dest[dp] ^= value;
                            dp += 1;
                        }
                    }
                    _ => unreachable!(),
                }
            }
        } else if op == 0 {
            if sp + 2 > src.len() {
                return Err(VqaError::Truncated);
            }
            let count = src[sp] as usize;
            let value = src[sp + 1];
            sp += 2;
            for _ in 0..count {
                if dp >= dest.len() {
                    return Err(VqaError::Truncated);
                }
                dest[dp] ^= value;
                dp += 1;
            }
        } else {
            let count = op as usize;
            for _ in 0..count {
                if dp >= dest.len() || sp >= src.len() {
                    return Err(VqaError::Truncated);
                }
                dest[dp] ^= src[sp];
                dp += 1;
                sp += 1;
            }
        }
        if dp > dest.len() {
            return Err(VqaError::Truncated);
        }
    }
    Ok(())
}

// Unused but kept for the documented vector bound.
const _: usize = MAX_VECTORS;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn total_budget_helpers_bound() {
        assert!(check_total_budget(16, 16_000_000).is_ok());
        assert!(matches!(
            check_total_budget(17, 16_000_000),
            Err(VqaError::Unsupported(_))
        ));
        assert_eq!(add_frame_pixels(0, 16_000_000).unwrap(), 16_000_000);
        assert_eq!(
            add_frame_pixels(MAX_TOTAL_PIXELS - 1, 1).unwrap(),
            MAX_TOTAL_PIXELS
        );
        assert!(matches!(
            add_frame_pixels(MAX_TOTAL_PIXELS, 1),
            Err(VqaError::Unsupported(_))
        ));
    }

    #[test]
    fn wsa_many_large_frames_rejected_without_decoding() {
        // 17 frames x 16M pixels = 272M > 256M budget. Header+table only.
        let frames = 17u16;
        let mut bytes = vec![0u8; 14 + (frames as usize + 2) * 4];
        bytes[0..2].copy_from_slice(&frames.to_le_bytes());
        bytes[6..8].copy_from_slice(&4000u16.to_le_bytes());
        bytes[8..10].copy_from_slice(&4000u16.to_le_bytes());
        assert!(matches!(
            decode_wsa(&bytes),
            Err(VqaError::Unsupported(_))
        ));
    }
}
