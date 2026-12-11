//! Bounds-checked Westwood LCW (Format80) decoder and encoder.
//!
//! Semantics match the game's `LCW_Uncomp` routine, but every source read and
//! destination write is checked: malformed assets return `LcwError` instead of
//! reading/writing out of bounds.
//!
//! [`compress`] is a greedy hash-chain LZ encoder. It emits literal runs for
//! unmatched bytes and back-references for matches of at least 3 bytes:
//! short backward copies (2 bytes, length 3..=10, offset 1..=4095), absolute
//! copies `0xC0..=0xFD` (3 bytes, length 3..=64, absolute offset <= 65535),
//! and absolute copies `0xFF` (5 bytes, length up to 65535, absolute offset
//! <= 65535). Overlapping matches (offset < length) are used, matching the
//! decoder's byte-by-byte copy. The `0xFE` fill command is not emitted;
//! runs are encoded as overlapping offset-1 copies. Repetitive input
//! compresses well; incompressible input falls back to literals and expands
//! slightly (one opcode byte per 63 input bytes, plus the terminator).
//! Output is always a valid LCW stream accepted by [`uncompress`].

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LcwError {
    /// Source stream ended mid-command.
    Truncated,
    /// A command would write past the destination buffer (`dp + count > dest.len()`).
    OutputOverflow,
    /// A copy reads from outside the destination buffer (source offset/range
    /// beyond produced output or beyond `dest.len()`).
    BadBackReference,
}

impl std::fmt::Display for LcwError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LcwError::Truncated => write!(f, "truncated LCW stream"),
            LcwError::OutputOverflow => write!(f, "LCW output exceeds buffer"),
            LcwError::BadBackReference => write!(f, "LCW back-reference out of range"),
        }
    }
}

impl std::error::Error for LcwError {}

/// Minimum match length the encoder will emit as a back-reference.
const MIN_MATCH: usize = 3;
/// Hash-chain table size (power of two) for 3-byte match candidates.
const HASH_BITS: u32 = 15;
const HASH_SIZE: usize = 1 << HASH_BITS;
/// Maximum chain candidates examined per position (deterministic bound).
const MAX_CHAIN: usize = 64;
/// Short backward copy max length: count field is 3 bits (`op < 0x80`).
const SHORT_MAX: usize = 10;
/// Absolute `0xC0..=0xFD` copy max length (`0xFE`/`0xFF` are other commands).
const MID_MAX: usize = 64;

fn hash3(b0: u8, b1: u8, b2: u8) -> usize {
    let v = ((b0 as u32) << 16) | ((b1 as u32) << 8) | b2 as u32;
    (v.wrapping_mul(0x9E37_79B1) >> (32 - HASH_BITS)) as usize
}

fn insert_pos(src: &[u8], table: &mut [usize], prev: &mut [usize], p: usize) {
    if p + 2 >= src.len() {
        return;
    }
    let h = hash3(src[p], src[p + 1], src[p + 2]);
    prev[p] = table[h];
    table[h] = p;
}

/// Longest match starting at `start` (for position `pos`) that the encoder
/// can represent. Absolute copies need `start <= 65535` and length <= 65535
/// per command; short backward copies need offset <= 4095 and can be chained
/// in 10-byte chunks, so a near match has no length cap beyond the input.
fn encodable_cap(pos: usize, start: usize) -> usize {
    let offset = pos - start;
    if offset == 0 {
        0
    } else if start <= 0xFFFF && offset > 4095 {
        0xFFFF
    } else if offset <= 4095 {
        usize::MAX
    } else {
        0
    }
}

/// Encoded byte cost of a match, or `None` if it cannot be represented.
fn copy_cost(pos: usize, start: usize, len: usize) -> Option<usize> {
    let offset = pos - start;
    if offset == 0 || len < MIN_MATCH {
        return None;
    }
    if offset <= 4095 && len <= SHORT_MAX {
        Some(2)
    } else if start <= 0xFFFF && len <= MID_MAX {
        Some(3)
    } else if start <= 0xFFFF && len <= 0xFFFF {
        Some(5)
    } else if offset <= 4095 {
        // Short-copy chunks of at most 10 bytes (2 bytes each), preceded by
        // one `0xFF` chunk when the absolute form is available.
        if start <= 0xFFFF {
            Some(5 + 2 * (len - 0xFFFF).div_ceil(SHORT_MAX))
        } else {
            Some(2 * len.div_ceil(SHORT_MAX))
        }
    } else {
        None
    }
}

fn emit_literals(dest: &mut Vec<u8>, lit: &[u8]) {
    for chunk in lit.chunks(63) {
        dest.push(0x80 | chunk.len() as u8);
        dest.extend_from_slice(chunk);
    }
}

/// Emit one match (`src[pos..pos+len]` equals the bytes at `start`, with
/// overlap allowed). Splits long matches so every chunk is representable
/// and at least [`MIN_MATCH`] long; any unrepresentable tail (unreachable
/// for matcher-capped matches) falls back to literals.
fn emit_copy(src: &[u8], dest: &mut Vec<u8>, pos: usize, start: usize, len: usize) {
    let mut consumed = 0usize;
    while consumed < len {
        let remaining = len - consumed;
        let cur_start = start + consumed;
        let cur_pos = pos + consumed;
        let offset = cur_pos - cur_start;
        if remaining <= SHORT_MAX && (1..=4095).contains(&offset) {
            dest.push((((remaining - 3) as u8) << 4) | ((offset >> 8) as u8 & 0x0F));
            dest.push((offset & 0xFF) as u8);
            consumed += remaining;
        } else if remaining <= MID_MAX && cur_start <= 0xFFFF {
            dest.push(0xC0 | ((remaining - 3) as u8));
            dest.push((cur_start & 0xFF) as u8);
            dest.push((cur_start >> 8) as u8);
            consumed += remaining;
        } else if remaining > MID_MAX && cur_start <= 0xFFFF {
            let mut chunk = remaining.min(0xFFFF);
            let after = remaining - chunk;
            if (1..=2).contains(&after) {
                chunk -= 3 - after;
            }
            dest.push(0xFF);
            dest.push((chunk & 0xFF) as u8);
            dest.push((chunk >> 8) as u8);
            dest.push((cur_start & 0xFF) as u8);
            dest.push((cur_start >> 8) as u8);
            consumed += chunk;
        } else if (1..=4095).contains(&offset) {
            let mut chunk = remaining.min(SHORT_MAX);
            let after = remaining - chunk;
            if (1..=2).contains(&after) {
                chunk -= 3 - after;
            }
            dest.push((((chunk - 3) as u8) << 4) | ((offset >> 8) as u8 & 0x0F));
            dest.push((offset & 0xFF) as u8);
            consumed += chunk;
        } else {
            emit_literals(dest, &src[cur_pos..pos + len]);
            consumed = len;
        }
    }
}

/// Compress `src` into `dest` as an LCW stream with back-references.
///
/// `dest` is cleared first, mirroring [`uncompress`] overwriting its output
/// buffer. Greedy hash-chain matching (see module docs for the command
/// forms and limits) with a literal-only fallback for unmatched bytes, so
/// incompressible input expands by at most one opcode byte per 63 bytes
/// plus the `0x80` terminator. This never fails for any input, but returns
/// `Result` for symmetry with [`uncompress`].
pub fn compress(src: &[u8], dest: &mut Vec<u8>) -> Result<(), LcwError> {
    dest.clear();
    let n = src.len();
    dest.reserve(n + n / 63 + 1);
    if n == 0 {
        dest.push(0x80);
        return Ok(());
    }
    let mut table = vec![usize::MAX; HASH_SIZE];
    let mut prev = vec![usize::MAX; n];
    let mut pos = 0usize;
    let mut lit_start = 0usize;
    while pos < n {
        let mut best: Option<(usize, usize, usize)> = None; // (start, len, cost)
        if pos + MIN_MATCH <= n {
            let h = hash3(src[pos], src[pos + 1], src[pos + 2]);
            let mut cand = table[h];
            let mut examined = 0usize;
            while cand != usize::MAX && examined < MAX_CHAIN {
                examined += 1;
                if cand < pos {
                    let cap = encodable_cap(pos, cand).min(n - pos);
                    if cap >= MIN_MATCH {
                        let mut len = 0usize;
                        while len < cap && src[pos + len] == src[cand + len] {
                            len += 1;
                        }
                        if len >= MIN_MATCH {
                            if let Some(cost) = copy_cost(pos, cand, len) {
                                let better = match best {
                                    None => true,
                                    Some((_, blen, bcost)) => {
                                        len - cost > blen - bcost
                                            || (len - cost == blen - bcost && len > blen)
                                    }
                                };
                                if better {
                                    best = Some((cand, len, cost));
                                }
                            }
                        }
                    }
                }
                cand = prev[cand];
            }
        }
        // Accept only matches that are strictly cheaper than literals.
        if let Some((start, len, _cost)) = best.filter(|&(_, len, cost)| len > cost) {
            emit_literals(dest, &src[lit_start..pos]);
            emit_copy(src, dest, pos, start, len);
            for p in pos..pos + len {
                insert_pos(src, &mut table, &mut prev, p);
            }
            pos += len;
            lit_start = pos;
        } else {
            insert_pos(src, &mut table, &mut prev, pos);
            pos += 1;
        }
    }
    emit_literals(dest, &src[lit_start..n]);
    dest.push(0x80);
    Ok(())
}

/// Decompress `src` into `dest`, returning the number of bytes written.
///
/// The buffer is zero-filled first so forward references into not-yet-written
/// areas are deterministic (the reference decoder read uninitialized memory).
///
/// Error naming: source-range failures (back-reference offset/range outside
/// the destination buffer) return [`LcwError::BadBackReference`]; dest-range
/// failures (`dp + count > dest.len()`) return [`LcwError::OutputOverflow`].
///
/// Preserved quirk (spec-unverified): offset 0 and count 0 are accepted
/// inconsistently across command forms — e.g. a fill or absolute copy with
/// count 0 is a no-op, an absolute copy with offset 0 reads from the start
/// of the (zero-filled) buffer, and a backward copy with offset 0 copies
/// from `dp` itself, while an absolute offset equal to `dest.len()` is
/// rejected even with count 0. This matches the reference decoder's
/// observed acceptance and is intentionally not tightened here.
pub fn uncompress(src: &[u8], dest: &mut [u8]) -> Result<usize, LcwError> {
    dest.fill(0);
    let mut sp = 0usize;
    let mut dp = 0usize;
    loop {
        let op = *src.get(sp).ok_or(LcwError::Truncated)?;
        sp += 1;
        if op & 0x80 == 0 {
            // Backward copy: count = (op >> 4) + 3, offset = next byte + ((op & 0xF) << 8).
            let count = ((op >> 4) as usize) + 3;
            let low = *src.get(sp).ok_or(LcwError::Truncated)? as usize;
            sp += 1;
            let offset = low + (((op & 0x0F) as usize) << 8);
            let start = dp.checked_sub(offset).ok_or(LcwError::BadBackReference)?;
            if start
                .checked_add(count)
                .map_or(true, |end| end > dest.len())
            {
                return Err(LcwError::BadBackReference);
            }
            if dp.checked_add(count).map_or(true, |end| end > dest.len()) {
                return Err(LcwError::OutputOverflow);
            }
            for i in 0..count {
                dest[dp + i] = dest[start + i];
            }
            dp += count;
        } else if op & 0x40 == 0 {
            if op == 0x80 {
                return Ok(dp);
            }
            let count = (op & 0x3F) as usize;
            if sp + count > src.len() {
                return Err(LcwError::Truncated);
            }
            if dp + count > dest.len() {
                return Err(LcwError::OutputOverflow);
            }
            dest[dp..dp + count].copy_from_slice(&src[sp..sp + count]);
            sp += count;
            dp += count;
        } else {
            match op {
                0xFE => {
                    if sp + 3 > src.len() {
                        return Err(LcwError::Truncated);
                    }
                    let count = src[sp] as usize | ((src[sp + 1] as usize) << 8);
                    let value = src[sp + 2];
                    sp += 3;
                    if dp + count > dest.len() {
                        return Err(LcwError::OutputOverflow);
                    }
                    dest[dp..dp + count].fill(value);
                    dp += count;
                }
                0xFF => {
                    if sp + 4 > src.len() {
                        return Err(LcwError::Truncated);
                    }
                    let count = src[sp] as usize | ((src[sp + 1] as usize) << 8);
                    let offset = src[sp + 2] as usize | ((src[sp + 3] as usize) << 8);
                    sp += 4;
                    if offset >= dest.len()
                        || offset
                            .checked_add(count)
                            .map_or(true, |end| end > dest.len())
                    {
                        return Err(LcwError::BadBackReference);
                    }
                    if dp.checked_add(count).map_or(true, |end| end > dest.len()) {
                        return Err(LcwError::OutputOverflow);
                    }
                    for i in 0..count {
                        dest[dp + i] = dest[offset + i];
                    }
                    dp += count;
                }
                _ => {
                    // 0xC0..=0xFD: count = (op & 0x3F) + 3, 16-bit offset follows.
                    if sp + 2 > src.len() {
                        return Err(LcwError::Truncated);
                    }
                    let count = ((op & 0x3F) as usize) + 3;
                    let offset = src[sp] as usize | ((src[sp + 1] as usize) << 8);
                    sp += 2;
                    if offset >= dest.len()
                        || offset
                            .checked_add(count)
                            .map_or(true, |end| end > dest.len())
                    {
                        return Err(LcwError::BadBackReference);
                    }
                    if dp.checked_add(count).map_or(true, |end| end > dest.len()) {
                        return Err(LcwError::OutputOverflow);
                    }
                    for i in 0..count {
                        dest[dp + i] = dest[offset + i];
                    }
                    dp += count;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literals_and_end() {
        let mut out = [0u8; 8];
        let n = uncompress(&[0x83, b'A', b'B', b'C', 0x80], &mut out).unwrap();
        assert_eq!(n, 3);
        assert_eq!(&out[..3], b"ABC");
    }

    #[test]
    fn backward_copy() {
        let mut out = [0u8; 8];
        // "AB", then copy 3 bytes from dest-2 => A B A
        let n = uncompress(&[0x82, b'A', b'B', 0x00, 0x02, 0x80], &mut out).unwrap();
        assert_eq!(n, 5);
        assert_eq!(&out[..5], b"ABABA");
    }

    #[test]
    fn fill_command() {
        let mut out = [0u8; 8];
        let n = uncompress(&[0xFE, 0x05, 0x00, 0x7A, 0x80], &mut out).unwrap();
        assert_eq!(n, 5);
        assert!(out[..5].iter().all(|&b| b == 0x7A));
    }

    #[test]
    fn forward_copy_ff() {
        let mut out = [0u8; 8];
        let n = uncompress(
            &[0x82, b'A', b'B', 0xFF, 0x03, 0x00, 0x00, 0x00, 0x80],
            &mut out,
        )
        .unwrap();
        assert_eq!(n, 5);
        assert_eq!(&out[..5], b"ABABA");
    }

    #[test]
    fn short_forward_copy() {
        let mut out = [0u8; 8];
        let n = uncompress(&[0x82, b'A', b'B', 0xC0, 0x00, 0x00, 0x80], &mut out).unwrap();
        assert_eq!(n, 5);
        assert_eq!(&out[..5], b"ABABA");
    }

    #[test]
    fn malformed_is_an_error() {
        let mut out = [0u8; 2];
        assert_eq!(uncompress(&[0x85], &mut out), Err(LcwError::Truncated));
        assert_eq!(
            uncompress(&[0x85, 1, 2, 3, 4, 5], &mut out),
            Err(LcwError::OutputOverflow)
        );
        assert_eq!(
            uncompress(&[0x00, 0x09, 0x80], &mut out),
            Err(LcwError::BadBackReference)
        );
    }

    #[test]
    fn copy_dest_overflow_is_output_overflow() {
        // Valid source range, but dp + count exceeds dest.len() (4).
        let mut out = [0u8; 4];
        // Backward: "AB" (dp=2), copy 3 from offset 2 (start 0, source fits).
        assert_eq!(
            uncompress(&[0x82, b'A', b'B', 0x00, 0x02, 0x80], &mut out),
            Err(LcwError::OutputOverflow)
        );
        // 0xFF absolute: copy 3 from offset 0 after "AB".
        assert_eq!(
            uncompress(
                &[0x82, b'A', b'B', 0xFF, 0x03, 0x00, 0x00, 0x00, 0x80],
                &mut out
            ),
            Err(LcwError::OutputOverflow)
        );
        // 0xC0 absolute: copy 3 from offset 0 after "AB".
        assert_eq!(
            uncompress(&[0x82, b'A', b'B', 0xC0, 0x00, 0x00, 0x80], &mut out),
            Err(LcwError::OutputOverflow)
        );
    }

    #[test]
    fn copy_source_overflow_is_bad_back_reference() {
        let mut out = [0u8; 4];
        // 0xFF: offset 3 + count 3 exceeds dest.len(), dp + count fits.
        assert_eq!(
            uncompress(&[0xFF, 0x03, 0x00, 0x03, 0x00, 0x80], &mut out),
            Err(LcwError::BadBackReference)
        );
        // 0xFF: offset == dest.len() rejected even though dp + count fits.
        assert_eq!(
            uncompress(&[0xFF, 0x03, 0x00, 0x04, 0x00, 0x80], &mut out),
            Err(LcwError::BadBackReference)
        );
        // 0xC0: offset 3 + count 3 exceeds dest.len(), dp + count fits.
        assert_eq!(
            uncompress(&[0xC0, 0x03, 0x00, 0x80], &mut out),
            Err(LcwError::BadBackReference)
        );
    }

    #[test]
    fn offset_zero_and_count_zero_acceptance_preserved() {
        // Spec-unverified quirk, preserved intentionally (see `uncompress` docs).
        let mut out = [0u8; 4];
        // Fill with count 0: no-op.
        assert_eq!(uncompress(&[0xFE, 0x00, 0x00, 0x7A, 0x80], &mut out), Ok(0));
        // 0xFF copy with count 0, offset 0: no-op.
        assert_eq!(
            uncompress(&[0xFF, 0x00, 0x00, 0x00, 0x00, 0x80], &mut out),
            Ok(0)
        );
        // Backward copy with offset 0 copies from dp (zero-filled): accepted.
        assert_eq!(uncompress(&[0x00, 0x00, 0x80], &mut out), Ok(3));
    }

    fn roundtrip(src: &[u8]) {
        let mut comp = Vec::new();
        compress(src, &mut comp).unwrap();
        let mut out = vec![0u8; src.len()];
        let n = uncompress(&comp, &mut out).unwrap();
        assert_eq!(n, src.len());
        assert_eq!(out, src);
    }

    fn pseudo_random(len: usize, mut state: u32) -> Vec<u8> {
        // Deterministic xorshift32; synthetic fixture, no external crates.
        let mut v = Vec::with_capacity(len);
        for _ in 0..len {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            v.push((state >> 24) as u8);
        }
        v
    }

    #[test]
    fn compress_exact_encoding() {
        let mut comp = vec![0xAA, 0xBB];
        compress(b"ABC", &mut comp).unwrap();
        assert_eq!(comp, [0x83, b'A', b'B', b'C', 0x80]);
    }

    #[test]
    fn compress_empty_and_one_byte() {
        let mut comp = Vec::new();
        compress(b"", &mut comp).unwrap();
        assert_eq!(comp, [0x80]);
        roundtrip(b"");
        roundtrip(b"X");
        roundtrip(&[0x00]);
        roundtrip(&[0xFF]);
    }

    #[test]
    fn compress_chunk_boundaries() {
        for len in [62usize, 63, 64, 65, 126, 127, 128] {
            roundtrip(&pseudo_random(len, 0x1234_5678));
        }
    }

    #[test]
    fn compress_random_roundtrip() {
        roundtrip(&pseudo_random(10_000, 0xDEAD_BEEF));
    }

    #[test]
    fn compress_repetitive_roundtrip() {
        roundtrip(&vec![0x5Au8; 5_000]);
        let mut patterned = Vec::new();
        while patterned.len() < 5_000 {
            patterned.extend_from_slice(b"ABRACADABRA");
        }
        roundtrip(&patterned);
    }

    #[test]
    fn compress_over_64kib_roundtrip() {
        let mut data = pseudo_random(70_000, 0x0BAD_F00D);
        // Mix in a repetitive tail past the 64 KiB boundary.
        data.resize(data.len() + 5_000, 0x7E);
        assert!(data.len() > 64 * 1024);
        roundtrip(&data);
    }

    fn compressed_len(src: &[u8]) -> usize {
        let mut comp = Vec::new();
        compress(src, &mut comp).unwrap();
        comp.len()
    }

    #[test]
    fn compress_repetitive_ratio() {
        // Highly repetitive 10k: back-references must beat literal-only
        // size (src + src/63 + 1) by a wide margin.
        let run = vec![0x5Au8; 10_000];
        let run_len = compressed_len(&run);
        assert!(run_len < run.len() / 2, "run: {run_len} vs {}", run.len());
        let mut patterned = Vec::new();
        while patterned.len() < 10_000 {
            patterned.extend_from_slice(b"ABRACADABRA");
        }
        patterned.truncate(10_000);
        let pat_len = compressed_len(&patterned);
        assert!(
            pat_len < patterned.len() / 2,
            "pattern: {pat_len} vs {}",
            patterned.len()
        );
        roundtrip(&run);
        roundtrip(&patterned);
    }

    #[test]
    fn compress_random_not_worse_than_literal_only() {
        // Incompressible input: literal fallback bounds expansion to one
        // opcode per 63 bytes plus terminator (accepted matches only help).
        let src = pseudo_random(10_000, 0xDEAD_BEEF);
        let literal_only = src.len() + src.len().div_ceil(63) + 1;
        let len = compressed_len(&src);
        assert!(
            len <= literal_only,
            "random: {len} > literal-only {literal_only}"
        );
    }

    #[test]
    fn compress_run_boundaries_roundtrip() {
        for len in [2usize, 3, 4, 17, 18, 19, 20, 65, 66, 67, 68, 255, 256] {
            roundtrip(&vec![0xA5u8; len]);
        }
        // Short-period patterns crossing the 18/66 copy-length limits.
        for period in [1usize, 2, 3, 7, 18, 66, 67] {
            let mut data = Vec::new();
            while data.len() < 5_000 {
                data.extend((0..period).map(|i| i as u8));
            }
            roundtrip(&data);
        }
    }

    #[test]
    fn compress_structured_over_64kib_roundtrip() {
        // Structured records repeated past 64 KiB: positions exceed the
        // u16 absolute-offset range, exercising short backward copies.
        let mut data = Vec::new();
        while data.len() < 80_000 {
            data.extend_from_slice(b"CNCDATA\x00\x10\x00\x00\x00HDR!");
        }
        assert!(data.len() > 64 * 1024);
        roundtrip(&data);
        let len = compressed_len(&data);
        assert!(len < data.len() / 2, "structured: {len} vs {}", data.len());
    }

    #[test]
    fn compress_far_absolute_match_roundtrip() {
        // Head repeated after 70k random bytes: offset > 4095 but absolute
        // start <= 65535, so the `0xFF`/`0xC0` forms must carry it.
        let mut data = pseudo_random(70_000, 0x0BAD_F00D);
        let head: Vec<u8> = data[..200].to_vec();
        data.extend_from_slice(&head);
        roundtrip(&data);
    }
}
