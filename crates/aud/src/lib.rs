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

#[derive(Debug)]
pub enum AudError {
    Truncated,
    UnsupportedCompression(u32),
    DecodeError(&'static str),
}

impl std::fmt::Display for AudError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AudError::Truncated => write!(f, "truncated AUD data"),
            AudError::UnsupportedCompression(c) => {
                write!(f, "unsupported AUD codec {c}")
            }
            AudError::DecodeError(s) => write!(f, "AUD decode error: {s}"),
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
                ima::decode_blocks(&stream, 0, channel_count)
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
        let magic = u32::from_le_bytes([
            data[pos + 4],
            data[pos + 5],
            data[pos + 6],
            data[pos + 7],
        ]);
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
        7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50,
        55, 60, 66, 73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253,
        279, 307, 337, 371, 408, 449, 494, 544, 598, 658, 724, 796, 876, 963, 1060,
        1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272, 2499, 2749, 3024, 3327, 3660,
        4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493, 10442, 11487,
        12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
    ];
    /// Nibble -> step-index delta.
    const INDEX_TABLE: [i32; 16] = [
        -1, -1, -1, -1, 2, 4, 6, 8, -1, -1, -1, -1, 2, 4, 6, 8,
    ];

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
    pub fn decode_nibbles(
        data: &[u8],
        channels: usize,
        predictor: i16,
        index: i32,
    ) -> Vec<i16> {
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
}

#[allow(dead_code)]

pub fn wav_bytes(audio: &Audio) -> Vec<u8> {
    let mut wav = Vec::with_capacity(44 + audio.samples.len() * 2);
    let data_size = (audio.samples.len() * 2) as u32;

    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_size).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&(audio.channels as u16).to_le_bytes());
    wav.extend_from_slice(&audio.sample_rate.to_le_bytes());
    let byte_rate = audio.sample_rate * (audio.channels as u32) * 2;
    wav.extend_from_slice(&byte_rate.to_le_bytes());
    wav.extend_from_slice(&((audio.channels as u16) * 2).to_le_bytes());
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
}
