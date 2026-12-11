//! Westwood AUD audio decoder.
//!
//! File layout (Command & Conquer / Red Alert, matched against shipped
//! Remastered `AUD.MIX` entries): a 12-byte header —
//! `u16 sample_rate`, `i32 data_size` (compressed bytes),
//! `i32 output_size` (decoded bytes), `u8 flags` (bit 0 stereo, bit 1
//! 16-bit), `u8 codec` — followed by `data_size` bytes of chunks.
//! Each chunk is `u16 compressed_size`, `u16 output_size`,
//! `u32 0xDEAF`, payload.
//!
//! Codecs: `1` Westwood delta ADPCM (2- and 4-bit runs, see
//! [`westwood_sample`]), `99` IMA ADPCM (low nibble first, predictor and
//! step index persist across chunks), `0` raw PCM. Other codec ids return
//! [`AudError::UnsupportedCompression`].
//!
//! Decoded output is interleaved 16-bit PCM. 8-bit sources are widened as
//! `(sample - 128) << 8`.
//!
//! Encoding: [`encode_pcm`] writes codec `0` (raw 16-bit PCM),
//! [`encode_westwood`] writes codec `1` (literal-only Westwood runs,
//! lossless), and [`encode_ima`] writes codec `99` (IMA ADPCM, lossy).
//! PCM chunks hold at most [`PCM_CHUNK_SAMPLES`] interleaved samples
//! each. Empty audio encodes as a header plus one zero-size chunk and
//! decodes back to empty audio. Round-trips here are synthetic only;
//! bit-exact compatibility with the game's own encoder is unverified.

#[derive(Debug)]
pub enum AudError {
    Truncated,
    UnsupportedCompression(u32),
    DecodeError(&'static str),
    EncodeError(&'static str),
}

impl std::fmt::Display for AudError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AudError::Truncated => write!(f, "truncated AUD data"),
            AudError::UnsupportedCompression(c) => {
                write!(f, "unsupported AUD codec {c}")
            }
            AudError::DecodeError(s) => write!(f, "AUD decode error: {s}"),
            AudError::EncodeError(s) => write!(f, "AUD encode error: {s}"),
        }
    }
}

impl std::error::Error for AudError {}

pub struct Audio {
    pub sample_rate: u32,
    pub channels: u8,
    pub samples: Vec<i16>,
}

/// The fixed AUD header.
#[derive(Debug, Clone, Copy)]
pub struct AudHeader {
    pub sample_rate: u16,
    pub data_size: u32,
    pub output_size: u32,
    pub flags: u8,
    pub codec: u8,
}

impl AudHeader {
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, AudError> {
        if bytes.len() < 12 {
            return Err(AudError::Truncated);
        }
        Ok(AudHeader {
            sample_rate: u16::from_le_bytes([bytes[0], bytes[1]]),
            data_size: u32::from_le_bytes([bytes[2], bytes[3], bytes[4], bytes[5]]),
            output_size: u32::from_le_bytes([bytes[6], bytes[7], bytes[8], bytes[9]]),
            flags: bytes[10],
            codec: bytes[11],
        })
    }

    pub fn channels(&self) -> u8 {
        if self.flags & 0x01 != 0 {
            2
        } else {
            1
        }
    }

    pub fn bits(&self) -> u8 {
        if self.flags & 0x02 != 0 {
            16
        } else {
            8
        }
    }
}

const CHUNK_MAGIC: u32 = 0xDEAF;

impl Audio {
    pub fn new(sample_rate: u32, channels: u8, samples: Vec<i16>) -> Self {
        Audio {
            sample_rate,
            channels,
            samples,
        }
    }

    /// Decode AUD bytes into 16-bit PCM samples.
    pub fn decode(bytes: &[u8]) -> Result<Self, AudError> {
        let header = AudHeader::from_bytes(bytes)?;
        if header.data_size as usize > bytes.len().saturating_sub(12) {
            return Err(AudError::DecodeError("data size exceeds file"));
        }
        let channels = header.channels();
        let data = &bytes[12..];
        let chunks = parse_chunks(data, header.data_size as usize)?;
        let channel_count = channels.max(1) as usize;
        let samples: Vec<i16> = match header.codec {
            1 => {
                let mut out = Vec::new();
                for (payload, out_len) in &chunks {
                    let decoded = westwood_sample(payload, *out_len);
                    if header.bits() == 16 {
                        for pair in decoded.chunks_exact(2) {
                            out.push(i16::from_le_bytes([pair[0], pair[1]]));
                        }
                    } else {
                        for &b in &decoded {
                            out.push(((b as i16) - 128) << 8);
                        }
                    }
                }
                out
            }
            99 => {
                let mut stream = Vec::new();
                for (payload, _) in &chunks {
                    stream.extend_from_slice(payload);
                }
                let mut decoded = ima::decode_blocks(&stream, 0, channel_count);
                // Header is always present in AUD (12-byte header parsed
                // above); its output_size is the unpadded decoded byte
                // count (samples * 2), so truncate any IMA padding sample
                // (odd frame counts pad one sample per channel in the
                // nibble stream). Per-chunk output sizes are not used
                // here: the concatenated stream decodes with persistent
                // state, and the header total is authoritative.
                decoded.truncate((header.output_size as usize) / 2);
                decoded
            }
            0 => {
                let mut out = Vec::new();
                for (payload, _) in &chunks {
                    if header.bits() == 16 {
                        for pair in payload.chunks_exact(2) {
                            out.push(i16::from_le_bytes([pair[0], pair[1]]));
                        }
                    } else {
                        for &b in *payload {
                            out.push(((b as i16) - 128) << 8);
                        }
                    }
                }
                out
            }
            other => return Err(AudError::UnsupportedCompression(other as u32)),
        };
        Ok(Audio {
            sample_rate: header.sample_rate as u32,
            channels,
            samples,
        })
    }
}

/// Split the chunked data section. Returns `(payload, output_size)` pairs.
fn parse_chunks(data: &[u8], data_size: usize) -> Result<Vec<(&[u8], usize)>, AudError> {
    let mut pos = 0usize;
    let mut remaining = data_size.min(data.len());
    let mut out = Vec::new();
    while remaining >= 8 && pos + 8 <= data.len() {
        let compressed = u16::from_le_bytes([data[pos], data[pos + 1]]) as usize;
        let output = u16::from_le_bytes([data[pos + 2], data[pos + 3]]) as usize;
        let magic =
            u32::from_le_bytes([data[pos + 4], data[pos + 5], data[pos + 6], data[pos + 7]]);
        if magic != CHUNK_MAGIC {
            return Err(AudError::DecodeError("bad AUD chunk magic"));
        }
        pos += 8;
        if pos + compressed > data.len() {
            return Err(AudError::Truncated);
        }
        out.push((&data[pos..pos + compressed], output));
        pos += compressed;
        remaining = remaining.saturating_sub(8 + compressed);
    }
    if out.is_empty() {
        return Err(AudError::Truncated);
    }
    Ok(out)
}

/// Westwood delta ADPCM sample expansion (2-bit and 4-bit runs).
///
/// Commands are a 2-bit type in the top bits of a count byte, with
/// count + 1 repetitions: type 0 = 2-bit deltas (4 samples/byte),
/// type 1 = 4-bit deltas (2 samples/byte), type 2 = literal copy
/// (or a single signed byte step when `count & 0x20`), type 3 = repeat
/// the current sample value.
pub fn westwood_sample(input: &[u8], output_len: usize) -> Vec<u8> {
    if input.len() == output_len {
        return input.to_vec();
    }
    const STEP2: [i32; 4] = [-2, -1, 0, 1];
    const STEP4: [i32; 16] = [-9, -8, -6, -5, -4, -3, -2, -1, 0, 1, 2, 3, 4, 5, 6, 8];
    let mut out = Vec::with_capacity(output_len);
    let mut sample: i32 = 0x80;
    let mut r = 0usize;
    while r < input.len() && out.len() < output_len {
        let op = input[r];
        r += 1;
        let count = (op & 0x3F) as usize;
        match op >> 6 {
            0 => {
                for _ in 0..=count {
                    if r >= input.len() {
                        break;
                    }
                    let code = input[r];
                    r += 1;
                    for shift in [0, 2, 4, 6] {
                        let delta = STEP2[((code >> shift) & 0x03) as usize];
                        sample = (sample + delta).clamp(0, 255);
                        if out.len() < output_len {
                            out.push(sample as u8);
                        }
                    }
                }
            }
            1 => {
                for _ in 0..=count {
                    if r >= input.len() {
                        break;
                    }
                    let code = input[r];
                    r += 1;
                    for shift in [0, 4] {
                        let delta = STEP4[((code >> shift) & 0x0F) as usize];
                        sample = (sample + delta).clamp(0, 255);
                        if out.len() < output_len {
                            out.push(sample as u8);
                        }
                    }
                }
            }
            2 if count & 0x20 != 0 => {
                let delta = ((count as i32) << 24 >> 24) << 3 >> 3;
                sample = (sample + delta).clamp(0, 255);
                if out.len() < output_len {
                    out.push(sample as u8);
                }
            }
            2 => {
                for _ in 0..=count {
                    if r >= input.len() {
                        break;
                    }
                    if out.len() < output_len {
                        out.push(input[r]);
                    }
                    r += 1;
                }
                sample = input[r.saturating_sub(1)] as i32;
            }
            _ => {
                for _ in 0..=count {
                    if out.len() < output_len {
                        out.push(sample as u8);
                    }
                }
            }
        }
    }
    out
}

pub mod ima {
    /// Standard IMA ADPCM step table (89 entries).
    const STEP_TABLE: [i32; 89] = [
        7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60,
        66, 73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371,
        408, 449, 494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878,
        2066, 2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845,
        8630, 9493, 10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086,
        29794, 32767,
    ];
    /// Nibble -> step-index delta.
    const INDEX_TABLE: [i32; 16] = [-1, -1, -1, -1, 2, 4, 6, 8, -1, -1, -1, -1, 2, 4, 6, 8];

    /// Decode a raw IMA ADPCM nibble stream into interleaved `i16` samples.
    ///
    /// `channels` channels share one byte per sample pair, low nibble first.
    /// `block_align` is accepted for API compatibility; Westwood streams have
    /// no per-block headers, so pass `0`. Per-channel predictor/step state
    /// persists across the whole stream.
    pub fn decode_blocks(data: &[u8], _block_align: usize, channels: usize) -> Vec<i16> {
        decode_nibbles(data, channels, 0, 0)
    }

    /// Decode with an explicit initial predictor and step index.
    pub fn decode_nibbles(data: &[u8], channels: usize, predictor: i16, index: i32) -> Vec<i16> {
        let ch = channels.max(1);
        let mut state: Vec<(i32, i32)> = vec![(predictor as i32, index.clamp(0, 88)); ch];
        let mut out = Vec::with_capacity(data.len() * 2);
        let frames = data.len() / ch;
        for i in 0..frames {
            for c in 0..ch {
                let byte = data[i * ch + c];
                let st = &mut state[c];
                out.push(expand(st, byte & 0x0F));
                out.push(expand(st, byte >> 4));
            }
        }
        out
    }

    fn expand(state: &mut (i32, i32), nibble: u8) -> i16 {
        let step = STEP_TABLE[state.1 as usize];
        let delta = (nibble & 0x07) as i32;
        // Combined multiply then shift, matching the reference decoder's
        // rounding ((2*delta+1)*step >> 3), not per-bit shifted sums.
        let diff = (step * (2 * delta + 1)) >> 3;
        if nibble & 8 != 0 {
            state.0 -= diff;
        } else {
            state.0 += diff;
        }
        state.0 = state.0.clamp(-32768, 32767);
        state.1 = (state.1 + INDEX_TABLE[nibble as usize]).clamp(0, 88);
        state.0 as i16
    }

    /// Greedy nibble choice: the nibble whose [`expand`] result is
    /// closest to `target` (ties keep the smaller nibble).
    fn choose_nibble(state: (i32, i32), target: i32) -> u8 {
        let step = STEP_TABLE[state.1 as usize];
        let mut best: u8 = 0;
        let mut best_err = i32::MAX;
        for nibble in 0..16u8 {
            let diff = (step * (2 * (nibble & 0x07) as i32 + 1)) >> 3;
            let predicted = if nibble & 8 != 0 {
                state.0 - diff
            } else {
                state.0 + diff
            }
            .clamp(-32768, 32767);
            let err = (predicted - target).abs();
            if err < best_err {
                best_err = err;
                best = nibble;
            }
        }
        best
    }

    /// Encode `i16` samples as a raw IMA nibble stream, mirroring
    /// [`decode_blocks`] exactly: it consumes one byte per channel per
    /// sample pair (low nibble first) and emits both nibbles for a
    /// channel before moving to the next channel, so sample positions
    /// follow that emission order (`(pair * channels + c) * 2 + nibble`),
    /// with per-channel state starting at predictor 0 / step index 0
    /// and persisting across the stream.
    ///
    /// `samples.len()` must be a whole number of frames. An odd frame
    /// count is padded by repeating the final samples, so decoding
    /// yields one extra sample per channel beyond the input.
    pub(crate) fn encode_blocks(samples: &[i16], channels: usize) -> Vec<u8> {
        let ch = channels.max(1);
        let frames = samples.len() / ch;
        let bytes_per_channel = frames.div_ceil(2);
        let padded_len = bytes_per_channel * ch * 2;
        let mut padded: Vec<i16> = samples.to_vec();
        while padded.len() < padded_len {
            let idx = padded.len() - ch;
            padded.push(padded[idx]);
        }
        let mut state: Vec<(i32, i32)> = vec![(0, 0); ch];
        let mut out = vec![0u8; bytes_per_channel * ch];
        for i in 0..bytes_per_channel {
            for c in 0..ch {
                let low_idx = (i * ch + c) * 2;
                let lo = choose_nibble(state[c], padded[low_idx] as i32);
                expand(&mut state[c], lo);
                let hi = choose_nibble(state[c], padded[low_idx + 1] as i32);
                expand(&mut state[c], hi);
                out[i * ch + c] = lo | (hi << 4);
            }
        }
        out
    }
}

pub fn wav_bytes(audio: &Audio) -> Vec<u8> {
    let data_len = audio.samples.len().saturating_mul(2);
    let mut wav = Vec::with_capacity(44usize.saturating_add(data_len));
    let data_size = u32::try_from(data_len).unwrap_or(u32::MAX);

    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&36u32.saturating_add(data_size).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&(audio.channels as u16).to_le_bytes());
    wav.extend_from_slice(&audio.sample_rate.to_le_bytes());
    let byte_rate = audio
        .sample_rate
        .checked_mul(audio.channels as u32)
        .and_then(|r| r.checked_mul(2))
        .unwrap_or(u32::MAX);
    wav.extend_from_slice(&byte_rate.to_le_bytes());
    let block_align = u16::try_from((audio.channels as u32).saturating_mul(2)).unwrap_or(u16::MAX);
    wav.extend_from_slice(&block_align.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_size.to_le_bytes());
    for &sample in &audio.samples {
        wav.extend_from_slice(&sample.to_le_bytes());
    }
    wav
}

pub fn write_wav(path: &std::path::Path, audio: &Audio) -> std::io::Result<()> {
    std::fs::write(path, wav_bytes(audio))
}

/// Decode a 16-bit PCM WAV file as written by [`wav_bytes`].
///
/// Accepts only RIFF/WAVE with a PCM `fmt ` chunk (format 1, 1 or 2
/// channels, non-zero sample rate, 16 bits per sample) and a `data`
/// chunk holding a whole number of frames. Unknown chunks are skipped
/// (honouring the odd-size pad byte). Anything else — truncated input,
/// non-PCM format, 8-bit samples, missing chunks — is a named
/// [`AudError`], never a panic or a silent mis-decode.
pub fn decode_wav(bytes: &[u8]) -> Result<Audio, AudError> {
    if bytes.len() < 12 {
        return Err(AudError::Truncated);
    }
    if &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(AudError::DecodeError("not a RIFF/WAVE file"));
    }
    let mut fmt: Option<(u16, u32, u16)> = None;
    let mut data: Option<&[u8]> = None;
    let mut pos = 12usize;
    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = u32::from_le_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]) as usize;
        let start = pos + 8;
        let end = start.checked_add(size).ok_or(AudError::Truncated)?;
        if end > bytes.len() {
            return Err(AudError::Truncated);
        }
        let payload = &bytes[start..end];
        if id == b"fmt " {
            if size < 16 {
                return Err(AudError::DecodeError("WAV fmt chunk too short"));
            }
            let format = u16::from_le_bytes([payload[0], payload[1]]);
            let channels = u16::from_le_bytes([payload[2], payload[3]]);
            let sample_rate = u32::from_le_bytes([payload[4], payload[5], payload[6], payload[7]]);
            let bits = u16::from_le_bytes([payload[14], payload[15]]);
            if format != 1 {
                return Err(AudError::DecodeError("WAV format is not PCM"));
            }
            if channels != 1 && channels != 2 {
                return Err(AudError::DecodeError("WAV channels must be 1 or 2"));
            }
            if sample_rate == 0 {
                return Err(AudError::DecodeError("WAV sample rate is zero"));
            }
            if bits != 16 {
                return Err(AudError::DecodeError("WAV bits per sample must be 16"));
            }
            fmt = Some((channels, sample_rate, bits));
        } else if id == b"data" {
            data = Some(payload);
        }
        pos = end + (size % 2);
    }
    let (channels, sample_rate, _) = fmt.ok_or(AudError::DecodeError("WAV missing fmt chunk"))?;
    let data = data.ok_or(AudError::DecodeError("WAV missing data chunk"))?;
    if data.len() % 2 != 0 {
        return Err(AudError::DecodeError("WAV data chunk has odd byte length"));
    }
    if data.len() % (channels as usize * 2) != 0 {
        return Err(AudError::DecodeError(
            "WAV data is not a whole number of frames",
        ));
    }
    let samples: Vec<i16> = data
        .chunks_exact(2)
        .map(|p| i16::from_le_bytes([p[0], p[1]]))
        .collect();
    Ok(Audio {
        sample_rate,
        channels: channels as u8,
        samples,
    })
}

/// Maximum interleaved samples per chunk written by [`encode_pcm`].
pub const PCM_CHUNK_SAMPLES: usize = 4096;

/// Encode `audio` as AUD bytes with codec `0` (raw 16-bit PCM).
///
/// Header flags set bit 1 (16-bit) always and bit 0 (stereo) when
/// `audio.channels == 2`. Each chunk carries at most
/// [`PCM_CHUNK_SAMPLES`] interleaved samples; chunk `compressed_size`
/// and `output_size` both equal the chunk payload byte length.
///
/// Empty audio (`samples` empty) encodes as a header plus one
/// zero-size chunk, which [`Audio::decode`] reads back as empty audio.
///
/// ADPCM encoding lives in [`encode_westwood`] (codec `1`, lossless
/// literal-only) and [`encode_ima`] (codec `99`, lossy).
///
/// # Errors
/// Returns [`AudError::EncodeError`] when `channels` is not 1 or 2,
/// `sample_rate` is zero or exceeds `u16::MAX`, `samples` is not a
/// whole number of frames, or the encoded sizes exceed `u32`.
pub fn encode_pcm(audio: &Audio) -> Result<Vec<u8>, AudError> {
    if audio.channels != 1 && audio.channels != 2 {
        return Err(AudError::EncodeError("channels must be 1 or 2"));
    }
    if audio.sample_rate == 0 || audio.sample_rate > u32::from(u16::MAX) {
        return Err(AudError::EncodeError(
            "sample rate out of range for AUD header",
        ));
    }
    if audio.samples.len() % audio.channels as usize != 0 {
        return Err(AudError::EncodeError(
            "sample count is not a whole number of frames",
        ));
    }
    let output_size = audio
        .samples
        .len()
        .checked_mul(2)
        .ok_or(AudError::EncodeError("audio too large"))?;
    let chunk_count = if audio.samples.is_empty() {
        1
    } else {
        audio.samples.len().div_ceil(PCM_CHUNK_SAMPLES)
    };
    let data_size = chunk_count
        .checked_mul(8)
        .and_then(|h| h.checked_add(output_size))
        .ok_or(AudError::EncodeError("audio too large"))?;
    if output_size > u32::MAX as usize || data_size > u32::MAX as usize {
        return Err(AudError::EncodeError("audio too large"));
    }
    let flags = 0x02 | if audio.channels == 2 { 0x01 } else { 0 };
    let mut out = Vec::with_capacity(12 + data_size);
    out.extend_from_slice(&(audio.sample_rate as u16).to_le_bytes());
    out.extend_from_slice(&(data_size as u32).to_le_bytes());
    out.extend_from_slice(&(output_size as u32).to_le_bytes());
    out.push(flags);
    out.push(0);
    if audio.samples.is_empty() {
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&CHUNK_MAGIC.to_le_bytes());
        return Ok(out);
    }
    for chunk in audio.samples.chunks(PCM_CHUNK_SAMPLES) {
        let payload_size = (chunk.len() * 2) as u16;
        out.extend_from_slice(&payload_size.to_le_bytes());
        out.extend_from_slice(&payload_size.to_le_bytes());
        out.extend_from_slice(&CHUNK_MAGIC.to_le_bytes());
        for &sample in chunk {
            out.extend_from_slice(&sample.to_le_bytes());
        }
    }
    Ok(out)
}

/// Maximum frames per chunk written by [`encode_ima`].
pub const IMA_CHUNK_FRAMES: usize = 4096;

/// Maximum interleaved samples per chunk written by [`encode_westwood`].
pub const WESTWOOD_CHUNK_SAMPLES: usize = 4096;

/// Validate `audio` for encoding; returns the frame count.
fn validate_encode(audio: &Audio) -> Result<usize, AudError> {
    if audio.channels != 1 && audio.channels != 2 {
        return Err(AudError::EncodeError("channels must be 1 or 2"));
    }
    if audio.sample_rate == 0 || audio.sample_rate > u32::from(u16::MAX) {
        return Err(AudError::EncodeError(
            "sample rate out of range for AUD header",
        ));
    }
    if audio.samples.len() % audio.channels as usize != 0 {
        return Err(AudError::EncodeError(
            "sample count is not a whole number of frames",
        ));
    }
    Ok(audio.samples.len() / audio.channels as usize)
}

/// Frame `chunks` (`(payload, output_bytes)` pairs) under a codec header.
/// Header `output_size` is the unpadded decoded size (`samples * 2`).
fn encode_chunked(
    audio: &Audio,
    codec: u8,
    chunks: &[(Vec<u8>, usize)],
) -> Result<Vec<u8>, AudError> {
    let output_size = audio
        .samples
        .len()
        .checked_mul(2)
        .ok_or(AudError::EncodeError("audio too large"))?;
    let mut data_size = 0usize;
    for (payload, output_bytes) in chunks {
        if payload.len() > u16::MAX as usize || *output_bytes > u16::MAX as usize {
            return Err(AudError::EncodeError("chunk too large for AUD header"));
        }
        data_size = data_size
            .checked_add(8 + payload.len())
            .ok_or(AudError::EncodeError("audio too large"))?;
    }
    if output_size > u32::MAX as usize || data_size > u32::MAX as usize {
        return Err(AudError::EncodeError("audio too large"));
    }
    let flags = 0x02 | if audio.channels == 2 { 0x01 } else { 0 };
    let mut out = Vec::with_capacity(12 + data_size);
    out.extend_from_slice(&(audio.sample_rate as u16).to_le_bytes());
    out.extend_from_slice(&(data_size as u32).to_le_bytes());
    out.extend_from_slice(&(output_size as u32).to_le_bytes());
    out.push(flags);
    out.push(codec);
    for (payload, output_bytes) in chunks {
        out.extend_from_slice(&(payload.len() as u16).to_le_bytes());
        out.extend_from_slice(&(*output_bytes as u16).to_le_bytes());
        out.extend_from_slice(&CHUNK_MAGIC.to_le_bytes());
        out.extend_from_slice(payload);
    }
    Ok(out)
}

/// Encode `audio` as AUD bytes with codec `99` (IMA ADPCM, lossy).
///
/// One concatenated nibble stream (predictor/step state persists across
/// chunks, matching the decoder) is split into chunks of at most
/// [`IMA_CHUNK_FRAMES`] frames. Each sample greedily picks the nibble
/// whose decoded value is closest to the target, simulating the
/// decoder's step table, predictor clamp, and index clamp exactly.
///
/// Lossy tolerance: adjacent achievable diffs at a given step differ by
/// `(2 * step) >> 3` (about `step / 4`), so a reachable target is
/// reproduced within about `step / 8`; targets beyond the largest
/// achievable diff saturate and error is bounded by the overshoot.
/// An odd frame count pads one sample per channel in the nibble stream;
/// header `output_size` stays unpadded and [`Audio::decode`] truncates
/// decoded samples to `output_size / 2`, so length round-trips exactly.
///
/// Empty audio encodes as a header plus one zero-size chunk and decodes
/// back to empty audio. Bit-exact compatibility with the game's own
/// IMA encoder is unverified; only synthetic round-trip is proven.
///
/// # Errors
/// Returns [`AudError::EncodeError`] for the same invalid audio as
/// [`encode_pcm`].
pub fn encode_ima(audio: &Audio) -> Result<Vec<u8>, AudError> {
    let frames = validate_encode(audio)?;
    if frames == 0 {
        return encode_chunked(audio, 99, &[(Vec::new(), 0)]);
    }
    let channels = audio.channels as usize;
    let stream = ima::encode_blocks(&audio.samples, channels);
    let payload_per_chunk = (IMA_CHUNK_FRAMES / 2) * channels;
    let mut chunks = Vec::new();
    let mut offset_frames = 0usize;
    for payload in stream.chunks(payload_per_chunk) {
        let this_frames = (frames - offset_frames).min(IMA_CHUNK_FRAMES);
        chunks.push((payload.to_vec(), this_frames * channels * 2));
        offset_frames += this_frames;
    }
    encode_chunked(audio, 99, &chunks)
}

/// Encode `audio` as AUD bytes with codec `1` (Westwood ADPCM).
///
/// Literal-only: payload is the little-endian `i16` sample bytes wrapped
/// in type-2 literal-copy runs of at most 32 bytes (`0x80 | (run - 1)`
/// followed by the literal bytes). No delta/repeat runs are emitted, so
/// decoding is exact (lossless). Size note: each chunk payload is its
/// decoded byte length plus one command byte per 32 literal bytes,
/// which also guarantees payload length never equals output length
/// (the decoder's raw-copy shortcut in [`westwood_sample`]) for
/// non-empty chunks. Chunks hold at most [`WESTWOOD_CHUNK_SAMPLES`]
/// interleaved samples.
///
/// Empty audio encodes as a header plus one zero-size chunk and decodes
/// back to empty audio. Bit-exact compatibility with the game's own
/// Westwood encoder is unverified; only synthetic round-trip is proven.
///
/// # Errors
/// Returns [`AudError::EncodeError`] for the same invalid audio as
/// [`encode_pcm`].
pub fn encode_westwood(audio: &Audio) -> Result<Vec<u8>, AudError> {
    let frames = validate_encode(audio)?;
    if frames == 0 {
        return encode_chunked(audio, 1, &[(Vec::new(), 0)]);
    }
    let mut chunks = Vec::new();
    for chunk in audio.samples.chunks(WESTWOOD_CHUNK_SAMPLES) {
        let mut payload = Vec::with_capacity(chunk.len() * 2 + chunk.len() * 2 / 32 + 1);
        let mut run = [0u8; 32];
        let mut run_len = 0usize;
        for &sample in chunk {
            for byte in sample.to_le_bytes() {
                run[run_len] = byte;
                run_len += 1;
                if run_len == 32 {
                    payload.push(0x80 | 31);
                    payload.extend_from_slice(&run);
                    run_len = 0;
                }
            }
        }
        if run_len > 0 {
            payload.push(0x80 | (run_len - 1) as u8);
            payload.extend_from_slice(&run[..run_len]);
        }
        chunks.push((payload, chunk.len() * 2));
    }
    encode_chunked(audio, 1, &chunks)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav_field(b: &[u8], off: usize, len: usize) -> u32 {
        let mut v = 0u32;
        for (i, byte) in b[off..off + len].iter().enumerate() {
            v |= (*byte as u32) << (8 * i);
        }
        v
    }

    #[test]
    fn header_layout_matches_shipped_aud() {
        // "A8DDCBB2" from TD CD1 AUD.MIX: rate 22050, IMA codec.
        let mut h = [0u8; 12];
        h[0..2].copy_from_slice(&22050u16.to_le_bytes());
        h[2..6].copy_from_slice(&100u32.to_le_bytes());
        h[6..10].copy_from_slice(&200u32.to_le_bytes());
        h[10] = 0x02;
        h[11] = 99;
        let parsed = AudHeader::from_bytes(&h).unwrap();
        assert_eq!(parsed.sample_rate, 22050);
        assert_eq!(parsed.data_size, 100);
        assert_eq!(parsed.output_size, 200);
        assert_eq!(parsed.channels(), 1);
        assert_eq!(parsed.bits(), 16);
        assert_eq!(parsed.codec, 99);
    }

    #[test]
    fn wav_has_correct_chunk_offsets() {
        let audio = Audio::new(22050, 1, vec![1, -1, 2, -2]);
        let wav = wav_bytes(&audio);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(wav_field(&wav, 4, 4) as usize, wav.len() - 8);
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(wav_field(&wav, 16, 4), 16);
        assert_eq!(wav_field(&wav, 20, 2), 1); // PCM
        assert_eq!(wav_field(&wav, 22, 2), 1); // channels
        assert_eq!(wav_field(&wav, 24, 4), 22050);
        assert_eq!(wav_field(&wav, 28, 4), 44100);
        assert_eq!(wav_field(&wav, 32, 2), 2);
        assert_eq!(wav_field(&wav, 34, 2), 16);
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(wav_field(&wav, 40, 4) as usize, audio.samples.len() * 2);
        assert_eq!(wav.len(), 44 + audio.samples.len() * 2);
    }

    #[test]
    fn ima_known_samples() {
        // Zero state: nibble 0 adds 0, then nibble 7 adds (7*15)>>3 = 13.
        let s = ima::decode_blocks(&[0x70], 0, 1);
        assert_eq!(s, vec![0, 13]);
        // 0x8F: nibble 15 -> negative diff (8*15)>>3 = 15, then +.0
        let s = ima::decode_blocks(&[0x8F], 0, 1);
        assert_eq!(s[0], -13);
    }

    #[test]
    fn ima_state_persists_across_calls_is_caller_duty() {
        // Two concatenated bytes decode as one stream, not two resets.
        let one = ima::decode_blocks(&[0x11], 0, 1);
        let two = ima::decode_blocks(&[0x11, 0x11], 0, 1);
        assert_ne!(one[0], two[2]);
        assert_eq!(one[0], two[0]);
    }

    #[test]
    fn westwood_passthrough_when_lengths_match() {
        let input = [1u8, 2, 3, 4];
        assert_eq!(westwood_sample(&input, 4), input.to_vec());
    }

    #[test]
    fn westwood_literal_copy_command() {
        // type 2, count=1 -> two literal bytes.
        let out = westwood_sample(&[0x81, 0x10, 0x20], 2);
        assert_eq!(out, vec![0x10, 0x20]);
    }

    #[test]
    fn chunk_magic_rejected() {
        let mut bytes = vec![0u8; 12];
        bytes[0..2].copy_from_slice(&22050u16.to_le_bytes());
        bytes[2..6].copy_from_slice(&16u32.to_le_bytes());
        bytes[11] = 99;
        bytes.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0]);
        assert!(matches!(
            Audio::decode(&bytes),
            Err(AudError::DecodeError(_))
        ));
    }

    #[test]
    fn encode_pcm_roundtrip_mono() {
        let audio = Audio::new(22050, 1, vec![0, 1, -1, 32767, -32768, 12345]);
        let bytes = encode_pcm(&audio).unwrap();
        let header = AudHeader::from_bytes(&bytes).unwrap();
        assert_eq!(header.codec, 0);
        assert_eq!(header.flags, 0x02);
        assert_eq!(header.data_size as usize, bytes.len() - 12);
        assert_eq!(header.output_size as usize, audio.samples.len() * 2);
        let decoded = Audio::decode(&bytes).unwrap();
        assert_eq!(decoded.sample_rate, audio.sample_rate);
        assert_eq!(decoded.channels, audio.channels);
        assert_eq!(decoded.samples, audio.samples);
    }

    #[test]
    fn encode_pcm_roundtrip_stereo_multi_chunk() {
        // 5000 frames = 10000 interleaved samples, spanning multiple chunks.
        let samples: Vec<i16> = (0..10_000).map(|i| (i - 5000) as i16).collect();
        let audio = Audio::new(44100, 2, samples);
        let bytes = encode_pcm(&audio).unwrap();
        let header = AudHeader::from_bytes(&bytes).unwrap();
        assert_eq!(header.codec, 0);
        assert_eq!(header.flags, 0x03);
        let decoded = Audio::decode(&bytes).unwrap();
        assert_eq!(decoded.sample_rate, audio.sample_rate);
        assert_eq!(decoded.channels, audio.channels);
        assert_eq!(decoded.samples, audio.samples);
    }

    #[test]
    fn encode_pcm_empty_roundtrip() {
        let audio = Audio::new(22050, 1, Vec::new());
        let bytes = encode_pcm(&audio).unwrap();
        assert_eq!(bytes.len(), 12 + 8);
        let decoded = Audio::decode(&bytes).unwrap();
        assert_eq!(decoded.sample_rate, audio.sample_rate);
        assert_eq!(decoded.channels, audio.channels);
        assert!(decoded.samples.is_empty());
    }

    #[test]
    fn encode_pcm_rejects_invalid_audio() {
        assert!(matches!(
            encode_pcm(&Audio::new(22050, 3, vec![1, 2, 3])),
            Err(AudError::EncodeError(_))
        ));
        assert!(matches!(
            encode_pcm(&Audio::new(22050, 0, Vec::new())),
            Err(AudError::EncodeError(_))
        ));
        assert!(matches!(
            encode_pcm(&Audio::new(0, 1, vec![1])),
            Err(AudError::EncodeError(_))
        ));
        assert!(matches!(
            encode_pcm(&Audio::new(70_000, 1, vec![1])),
            Err(AudError::EncodeError(_))
        ));
        assert!(matches!(
            encode_pcm(&Audio::new(22050, 2, vec![1, 2, 3])),
            Err(AudError::EncodeError(_))
        ));
    }
    #[test]
    fn decode_wav_roundtrip_and_rejects() {
        let audio = Audio::new(22050, 2, vec![1, -2, 3, -4]);
        let wav = wav_bytes(&audio);
        let back = decode_wav(&wav).unwrap();
        assert_eq!(back.sample_rate, 22050);
        assert_eq!(back.channels, 2);
        assert_eq!(back.samples, audio.samples);
        assert!(matches!(decode_wav(b"nope"), Err(AudError::Truncated)));
        let mut bad = wav.clone();
        bad[34] = 8; // bits per sample
        assert!(matches!(decode_wav(&bad), Err(AudError::DecodeError(_))));
        let mut bad2 = wav.clone();
        bad2[20] = 3; // float format
        assert!(matches!(decode_wav(&bad2), Err(AudError::DecodeError(_))));
        assert!(matches!(decode_wav(&wav[..20]), Err(AudError::Truncated)));
    }

    fn sine(amp: f64, period: f64, phase: f64, n: usize) -> Vec<i16> {
        (0..n)
            .map(|i| {
                (amp * (2.0 * std::f64::consts::PI * i as f64 / period + phase).sin()).round()
                    as i16
            })
            .collect()
    }

    fn max_abs_err(a: &[i16], b: &[i16]) -> i32 {
        a.iter()
            .zip(b)
            .map(|(x, y)| (*x as i32 - *y as i32).abs())
            .max()
            .unwrap_or(0)
    }

    // IMA tolerance bound: greedy picks the closest achievable diff, and
    // adjacent achievable diffs differ by (2*step)>>3 ~= step/4, so a
    // reachable target errs by <= ~step/8 <= 32767/8 ~= 4096 (max step).
    // Test signals start at the initial predictor (0) and slope-limit
    // saturation transients (max slope ~785 samples/sample), keeping
    // every sample within that reachable-target bound.
    const IMA_TEST_BOUND: i32 = 4096;

    #[test]
    fn encode_ima_roundtrip_mono_sine_and_step() {
        let mut samples = sine(8000.0, 64.0, 0.0, 256);
        samples.extend(std::iter::repeat(1000i16).take(256));
        let audio = Audio::new(22050, 1, samples);
        let bytes = encode_ima(&audio).unwrap();
        let header = AudHeader::from_bytes(&bytes).unwrap();
        assert_eq!(header.codec, 99);
        assert_eq!(header.flags, 0x02);
        assert_eq!(header.output_size as usize, audio.samples.len() * 2);
        let decoded = Audio::decode(&bytes).unwrap();
        assert_eq!(decoded.sample_rate, 22050);
        assert_eq!(decoded.channels, 1);
        assert_eq!(decoded.samples.len(), audio.samples.len());
        let err = max_abs_err(&decoded.samples, &audio.samples);
        assert!(err <= IMA_TEST_BOUND, "max err {err} exceeds bound");
    }

    #[test]
    fn encode_ima_roundtrip_stereo() {
        let left = sine(6000.0, 64.0, 0.0, 512);
        let right = sine(6000.0, 48.0, 0.0, 512);
        let mut samples = Vec::with_capacity(1024);
        for (l, r) in left.iter().zip(&right) {
            samples.push(*l);
            samples.push(*r);
        }
        let audio = Audio::new(44100, 2, samples);
        let bytes = encode_ima(&audio).unwrap();
        let header = AudHeader::from_bytes(&bytes).unwrap();
        assert_eq!(header.codec, 99);
        assert_eq!(header.flags, 0x03);
        let decoded = Audio::decode(&bytes).unwrap();
        assert_eq!(decoded.channels, 2);
        assert_eq!(decoded.samples.len(), audio.samples.len());
        let err = max_abs_err(&decoded.samples, &audio.samples);
        assert!(err <= IMA_TEST_BOUND, "max err {err} exceeds bound");
    }

    #[test]
    fn encode_ima_odd_frames_truncates_padding() {
        let audio = Audio::new(22050, 1, vec![0, 100, -100, 500, -500]);
        let bytes = encode_ima(&audio).unwrap();
        let header = AudHeader::from_bytes(&bytes).unwrap();
        assert_eq!(header.output_size as usize, 10);
        let decoded = Audio::decode(&bytes).unwrap();
        assert_eq!(decoded.samples.len(), 5);
        let err = max_abs_err(&decoded.samples, &audio.samples);
        assert!(err <= IMA_TEST_BOUND, "max err {err} exceeds bound");
    }

    #[test]
    fn encode_ima_empty_roundtrip() {
        let audio = Audio::new(22050, 1, Vec::new());
        let bytes = encode_ima(&audio).unwrap();
        assert_eq!(bytes.len(), 12 + 8);
        assert_eq!(AudHeader::from_bytes(&bytes).unwrap().codec, 99);
        let decoded = Audio::decode(&bytes).unwrap();
        assert!(decoded.samples.is_empty());
        assert_eq!(decoded.channels, 1);
    }

    #[test]
    fn encode_westwood_roundtrip_exact_mono() {
        let audio = Audio::new(22050, 1, vec![0, 1, -1, 32767, -32768, 12345, -22222, 42]);
        let bytes = encode_westwood(&audio).unwrap();
        let header = AudHeader::from_bytes(&bytes).unwrap();
        assert_eq!(header.codec, 1);
        assert_eq!(header.flags, 0x02);
        assert_eq!(header.output_size as usize, audio.samples.len() * 2);
        // 16 output bytes in one literal run: payload 17 != output 16,
        // so the decoder raw-copy shortcut must not trigger.
        assert_eq!(bytes.len(), 12 + 8 + 17);
        let decoded = Audio::decode(&bytes).unwrap();
        assert_eq!(decoded.samples, audio.samples);
    }

    #[test]
    fn encode_westwood_roundtrip_exact_stereo_multi_chunk() {
        // 5000 frames = 10000 interleaved samples, spanning chunks and
        // many 32-byte literal runs.
        let samples: Vec<i16> = (0..10_000)
            .map(|i| (i * 37 % 65536 - 32768) as i16)
            .collect();
        let audio = Audio::new(44100, 2, samples);
        let bytes = encode_westwood(&audio).unwrap();
        let header = AudHeader::from_bytes(&bytes).unwrap();
        assert_eq!(header.codec, 1);
        assert_eq!(header.flags, 0x03);
        let decoded = Audio::decode(&bytes).unwrap();
        assert_eq!(decoded.sample_rate, 44100);
        assert_eq!(decoded.channels, 2);
        assert_eq!(decoded.samples, audio.samples);
    }

    #[test]
    fn encode_westwood_empty_roundtrip() {
        let audio = Audio::new(22050, 2, Vec::new());
        let bytes = encode_westwood(&audio).unwrap();
        assert_eq!(bytes.len(), 12 + 8);
        assert_eq!(AudHeader::from_bytes(&bytes).unwrap().codec, 1);
        let decoded = Audio::decode(&bytes).unwrap();
        assert!(decoded.samples.is_empty());
        assert_eq!(decoded.channels, 2);
    }

    #[test]
    fn encode_adpcm_rejects_invalid_audio() {
        for bad in [
            Audio::new(22050, 3, vec![1, 2, 3]),
            Audio::new(22050, 0, Vec::new()),
            Audio::new(0, 1, vec![1]),
            Audio::new(70_000, 1, vec![1]),
            Audio::new(22050, 2, vec![1, 2, 3]),
        ] {
            assert!(matches!(encode_ima(&bad), Err(AudError::EncodeError(_))));
            assert!(matches!(
                encode_westwood(&bad),
                Err(AudError::EncodeError(_))
            ));
        }
    }

    #[test]
    fn wav_bytes_saturates_byte_rate_on_overflow() {
        let audio = Audio::new(u32::MAX, 2, vec![0; 4]);
        let wav = wav_bytes(&audio);
        assert_eq!(wav.len(), 44 + 8);
        assert_eq!(
            u32::from_le_bytes(wav[28..32].try_into().unwrap()),
            u32::MAX
        );
        assert_eq!(u32::from_le_bytes(wav[40..44].try_into().unwrap()), 8);
        assert_eq!(u32::from_le_bytes(wav[4..8].try_into().unwrap()), 36 + 8);
    }
}
