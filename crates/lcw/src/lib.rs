//! Bounds-checked Westwood LCW (Format80) decoder.
//!
//! Semantics match the game's `LCW_Uncomp` routine, but every source read and
//! destination write is checked: malformed assets return `LcwError` instead of
//! reading/writing out of bounds.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LcwError {
    /// Source stream ended mid-command.
    Truncated,
    /// A command would write past the destination buffer.
    OutputOverflow,
    /// A copy reads from outside the destination buffer.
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

/// Decompress `src` into `dest`, returning the number of bytes written.
///
/// The buffer is zero-filled first so forward references into not-yet-written
/// areas are deterministic (the reference decoder read uninitialized memory).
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
            if start + count > dest.len() || dp + count > dest.len() {
                return Err(LcwError::BadBackReference);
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
                    if offset >= dest.len() || offset + count > dest.len() || dp + count > dest.len() {
                        return Err(LcwError::BadBackReference);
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
                    if offset >= dest.len() || offset + count > dest.len() || dp + count > dest.len() {
                        return Err(LcwError::BadBackReference);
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
        let n = uncompress(&[0x82, b'A', b'B', 0xFF, 0x03, 0x00, 0x00, 0x00, 0x80], &mut out).unwrap();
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
        assert_eq!(uncompress(&[0x85, 1, 2, 3, 4, 5], &mut out), Err(LcwError::OutputOverflow));
        assert_eq!(uncompress(&[0x00, 0x09, 0x80], &mut out), Err(LcwError::BadBackReference));
    }
}
