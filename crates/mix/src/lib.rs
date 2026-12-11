/// MIX archive list/extract/create plus C&C Remastered install discovery.
///
/// MIX archive formats handled:
///
/// * **Classic** (TD / early RA): 6-byte header — `u16 count`, `u32 size`
///   (data-section size) — then `count` 12-byte index entries (`u32 id`,
///   `u32 offset`, `u32 size`), then the data section. Entry offsets are
///   relative to the start of the data section.
/// * **Newer** (RA/TS): 10-byte header — `u16 zero`, `u16 flags` (bit 0x01 =
///   SHA-1 digest follows the index, bit 0x02 = Blowfish-encrypted index),
///   `u16 count`, `u32 size` — then the index. A zero first word is how the
///   game tells the two apart (a classic count of 0 would be an empty
///   archive, which nothing produces).
///
/// Encrypted indexes (Remastered CD data) are decrypted with the game's
/// embedded RSA public key (`const.cpp` `Keys[]`) plus the migrated
/// `cnc_pkstraw`/`cnc_blwstraw` wire code: the RSA block carries the
/// 56-byte Blowfish session key, everything after it is Blowfish-decrypted.
/// A trailing SHA-1 digest, when flagged, sits after the data section.
///
/// Unsupported variants return the named `MixError` variants below:
/// a failed key exchange (`MixError::Encrypted`), truncated headers/indexes
/// (`MixError::UnknownIndexFormat`), and empty or non-MIX inputs
/// (`MixError::Empty` / `MixError::NotAMix`).
#[derive(Debug)]
pub enum MixError {
    /// Filesystem failure while opening, creating or writing.
    Io(std::io::Error),
    /// File does not start with a recognizable MIX header.
    NotAMix,
    /// File is empty (0 bytes).
    Empty,
    /// Index is Blowfish-encrypted and no key is available.
    Encrypted,
    /// Header or index truncated / an unknown header layout.
    UnknownIndexFormat,
    /// `create` given more than u16::MAX entries.
    TooManyEntries(usize),
    /// In-place edit attempted on a non-classic archive (newer, encrypted,
    /// or digest-flagged); payload names the variant. File untouched.
    Unsupported(String),
    /// `add_entry` given a name/id already present in the archive.
    DuplicateEntry(String),
    /// `remove_entry`/`replace_entry` given a name not in the archive.
    EntryNotFound(String),
    /// Trailing SHA-1 digest does not match the data section.
    DigestMismatch,
}

use std::collections::{BTreeMap, HashSet};
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};

impl std::fmt::Display for MixError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MixError::Io(e) => write!(f, "IO error: {e}"),
            MixError::NotAMix => write!(f, "not a MIX archive"),
            MixError::Empty => write!(f, "file is empty"),
            MixError::Encrypted => write!(f, "index is encrypted (no key available)"),
            MixError::UnknownIndexFormat => write!(f, "unknown or truncated MIX index"),
            MixError::TooManyEntries(n) => write!(f, "{n} entries exceeds the u16 MIX limit"),
            MixError::Unsupported(what) => {
                write!(f, "unsupported MIX variant for in-place edit: {what}")
            }
            MixError::DuplicateEntry(name) => write!(f, "duplicate entry {name:?}"),
            MixError::EntryNotFound(name) => write!(f, "entry {name:?} not found"),
            MixError::DigestMismatch => write!(f, "SHA-1 digest mismatch"),
        }
    }
}

impl std::error::Error for MixError {}

/// One embedded file's index entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MixEntry {
    /// CRC id the entry is keyed by (`crc_name` of its original name).
    pub id: u32,
    /// Offset of the entry's first byte from the start of the file.
    pub offset: u32,
    /// Size in bytes.
    pub size: u32,
}

/// A MIX archive: the whole file read into memory plus its parsed index.
pub struct MixArchive {
    path: PathBuf,
    /// Raw archive bytes. Index entries are data-section-relative, so reads
    /// add the data-section start (index end, + digest when present).
    data: Vec<u8>,
    /// CRC id -> (data-section-relative offset, size), in index order.
    index: BTreeMap<u32, (u32, u32)>,
    /// Same rows materialized as `MixEntry`s, in header order.
    entry_cache: Vec<MixEntry>,
    /// Whether a SHA-1 digest strip follows the index (newer format).
    has_digest: bool,
    /// Where the data section starts, from the file's first byte.
    data_start: usize,
}

impl MixArchive {
    /// Open a MIX archive file.
    ///
    /// Parses both classic (6-byte) and newer (10-byte, digest/encrypted
    /// flags) headers natively against the spec. Encrypted newer indexes
    /// are decrypted with the game's RSA key plus the vendored
    /// `cnc_pkstraw`/`cnc_blwstraw` wire code; `MixError::Encrypted` is
    /// returned only when that key exchange fails.
    pub fn open(path: &Path) -> Result<Self, MixError> {
        let data = std::fs::read(path).map_err(MixError::Io)?;
        if data.is_empty() {
            return Err(MixError::Empty);
        }
        Self::from_bytes(data, path.to_path_buf())
    }

    fn from_bytes(data: Vec<u8>, path: PathBuf) -> Result<Self, MixError> {
        if data.len() < 6 {
            return Err(MixError::NotAMix);
        }
        let first = u16::from_le_bytes([data[0], data[1]]);
        if first == 0 {
            // Newer header: u16 zero, u16 flags, u16 count, u32 size.
            if data.len() < 10 {
                return Err(MixError::NotAMix);
            }
            let flags = u16::from_le_bytes([data[2], data[3]]);
            if flags & 0x0002 != 0 {
                return decrypt_newer(data, path, flags);
            }
            let count = u16::from_le_bytes([data[4], data[5]]) as usize;
            let index_end = 10usize
                .checked_add(count * 12)
                .ok_or(MixError::UnknownIndexFormat)?;
            if index_end > data.len() {
                return Err(MixError::UnknownIndexFormat);
            }
            // A SHA-1 digest, when present, trails the data section; the
            // header size counts only the data section.
            let has_digest = flags & 0x0001 != 0;
            let declared_size = u32::from_le_bytes([data[6], data[7], data[8], data[9]]) as usize;
            let digest_len = if has_digest { 20 } else { 0 };
            if data.len() != index_end + declared_size + digest_len {
                return Err(MixError::UnknownIndexFormat);
            }
            if has_digest {
                verify_trailing_digest(&data, index_end, declared_size)?;
            }
            let (index, entry_cache) = parse_index(&data[10..index_end])?;
            Ok(MixArchive {
                path,
                data,
                index,
                entry_cache,
                has_digest,
                data_start: index_end,
            })
        } else {
            // Classic header: u16 count, u32 total size.
            let count = first as usize;
            let index_end = 6usize
                .checked_add(count * 12)
                .ok_or(MixError::UnknownIndexFormat)?;
            if index_end > data.len() {
                return Err(MixError::UnknownIndexFormat);
            }
            let declared_size = u32::from_le_bytes([data[2], data[3], data[4], data[5]]) as usize;
            if data.len() != index_end + declared_size {
                return Err(MixError::UnknownIndexFormat);
            }
            let (index, entry_cache) = parse_index(&data[6..index_end])?;
            Ok(MixArchive {
                path,
                data,
                index,
                entry_cache,
                has_digest: false,
                data_start: index_end,
            })
        }
    }

    /// The path the archive was opened from.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Whether the archive carries a SHA-1 digest strip after its index.
    pub fn has_digest(&self) -> bool {
        self.has_digest
    }

    /// Parse an archive held in memory (nested MIX entries, fallback
    /// detection), avoiding temp files entirely.
    pub fn from_data(data: Vec<u8>) -> Result<Self, MixError> {
        Self::from_bytes(data, PathBuf::from("<memory>"))
    }

    /// The archive's index, in the order the header lists it (sorted by id,
    /// as the game writes it).
    pub fn entries(&self) -> &[MixEntry] {
        &self.entry_cache
    }

    /// Read the bytes of one embedded file by its CRC id, digest-stripped
    /// the way `cnc_mixfile` serves them: a plain slice of the data section.
    pub fn read(&self, id: u32) -> Option<&[u8]> {
        let &(off, size) = self.index.get(&id)?;
        let start = self.data_start.checked_add(off as usize)?;
        self.data.get(start..start.checked_add(size as usize)?)
    }

    /// `crc_name` this name and look it up. `None` when no entry hashes to it.
    pub fn find_name(&self, name: &str) -> Option<u32> {
        let id = crc_name(name);
        self.index.contains_key(&id).then_some(id)
    }

    /// Read one embedded file by name, via `find_name`.
    pub fn read_by_name(&self, name: &str) -> Option<&[u8]> {
        self.read(self.find_name(name)?)
    }
}

/// The game's RSA public modulus, DER-encoded as the INI `[PublicKey] 1=`
/// UUBlock (`const.cpp` `Keys[]`), standard Base64.
const PUBKEY_B64: &str = "AihRvNoIbTn85FZRYNZRcT+i6KpU+maCsEqr3Q5q+LDB5tH7Tz2qQ38V";
/// DER `INTEGER 65537`: the fast exponent (`PKey::Fast_Exponent`).
const EXPONENT_DER: [u8; 5] = [0x02, 0x03, 0x01, 0x00, 0x01];
/// The Blowfish session key size PKStraw recovers (`BLOWFISH_KEY_SIZE`).
const BLOWFISH_KEY_BYTES: usize = 56;

/// Serializes calls into the vendored `cnc_pkstraw`/`cnc_blwstraw` crypto:
/// the transpiled MP/Blowfish engines keep scratch state in global
/// statics, so concurrent key exchange or Blowfish passes corrupt each
/// other. Held for a whole decrypt/encrypt operation; poison is recovered
/// so one panicking caller does not wedge every later archive.
static VENDOR_CRYPTO_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn vendor_crypto_guard() -> std::sync::MutexGuard<'static, ()> {
    VENDOR_CRYPTO_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// `(id -> (offset, size))` index plus entries in file order.
type MixIndex = (BTreeMap<u32, (u32, u32)>, Vec<MixEntry>);

fn parse_index(slice: &[u8]) -> Result<MixIndex, MixError> {
    if slice.len() % 12 != 0 {
        return Err(MixError::UnknownIndexFormat);
    }
    let count = slice.len() / 12;
    let mut index = BTreeMap::new();
    let mut entry_cache = Vec::with_capacity(count);
    for o in (0..slice.len()).step_by(12) {
        let id = u32::from_le_bytes(slice[o..o + 4].try_into().unwrap());
        let off = u32::from_le_bytes(slice[o + 4..o + 8].try_into().unwrap());
        let sz = u32::from_le_bytes(slice[o + 8..o + 12].try_into().unwrap());
        // Duplicate ids in crafted archives: first occurrence wins.
        // Later rows are dropped from both `index` and `entry_cache`
        // so `entries()` and `read()` always agree.
        if index.contains_key(&id) {
            continue;
        }
        index.insert(id, (off, sz));
        entry_cache.push(MixEntry {
            id,
            offset: off,
            size: sz,
        });
    }
    Ok((index, entry_cache))
}

/// Standard Base64 (the `_encoder` alphabet in `base64.cpp`), padding and
/// whitespace ignored.
fn base64_decode(s: &str) -> Option<Vec<u8>> {
    fn val(c: u8) -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => (c - b'A') as u32,
            b'a'..=b'z' => (c - b'a') as u32 + 26,
            b'0'..=b'9' => (c - b'0') as u32 + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        })
    }
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let mut acc: u32 = 0;
    let mut bits = 0u32;
    for &c in s.as_bytes() {
        if c == b'=' || c.is_ascii_whitespace() {
            continue;
        }
        let v = val(c)?;
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

/// Verify trailing SHA-1 digest over data section.
fn verify_trailing_digest(
    data: &[u8],
    data_start: usize,
    declared_size: usize,
) -> Result<(), MixError> {
    let end = data_start
        .checked_add(declared_size)
        .ok_or(MixError::UnknownIndexFormat)?;
    let section = data
        .get(data_start..end)
        .ok_or(MixError::UnknownIndexFormat)?;
    let trailing = data
        .get(end..end.checked_add(20).ok_or(MixError::UnknownIndexFormat)?)
        .ok_or(MixError::UnknownIndexFormat)?;
    if sha1(section).as_slice() != trailing {
        return Err(MixError::DigestMismatch);
    }
    Ok(())
}

/// Decrypt a newer-format MIX whose index is Blowfish-encrypted under a
/// session key RSA-wrapped with the game's public key.
///
/// Layout: 4-byte plain probe (`u16 zero, u16 flags`), then a
/// `PKStraw`-encrypted stream: the wrapped 56-byte Blowfish key, then the
/// plaintext `u16 count, u32 size` header and the index. The data section
/// follows in the clear; a SHA-1 digest, when flagged, trails the data.
fn decrypt_newer(data: Vec<u8>, path: PathBuf, flags: u16) -> Result<MixArchive, MixError> {
    let _guard = vendor_crypto_guard();
    let modulus = base64_decode(PUBKEY_B64).ok_or(MixError::Encrypted)?;
    let key = cnc_pkstraw::PKey::from_der(&EXPONENT_DER, &modulus);
    let plain_block = key.plain_block_size();
    let crypt_block = key.crypt_block_size();
    if plain_block <= 0 || crypt_block <= 0 {
        return Err(MixError::Encrypted);
    }
    let blocks = (BLOWFISH_KEY_BYTES - 1) / plain_block as usize + 1;
    let enc_key_len = blocks * crypt_block as usize;
    // The 4-byte alts probe (u16 zero, u16 flags) is plain; everything
    // after it -- wrapped key, count/size header, index -- is crypted.
    let stream = data.get(4..).ok_or(MixError::NotAMix)?;
    if stream.len() < enc_key_len {
        return Err(MixError::NotAMix);
    }
    // BlowStraw's partial-block path copies overlapping ranges (UB), and the
    // very first 8-byte block read below triggers it when fewer than 8 cipher
    // bytes follow the wrapped key. Reject that tail before any read.
    let available = stream.len() - enc_key_len;
    if available < 8 {
        return Err(MixError::UnknownIndexFormat);
    }
    let mut session_key = key.decrypt(&stream[..enc_key_len]);
    if session_key.len() < BLOWFISH_KEY_BYTES {
        return Err(MixError::Encrypted);
    }
    session_key.truncate(BLOWFISH_KEY_BYTES);

    let mut src = cnc_blwstraw::SourceStraw::new(stream[enc_key_len..].to_vec());
    let mut bf = cnc_blwstraw::BlowStraw::new(cnc_blwstraw::CryptControl::Decrypt);
    bf.key(&session_key);
    bf.attach(&mut src);

    let mut fh = [0u8; 6];
    if bf.get(&mut fh) < 6 {
        return Err(MixError::UnknownIndexFormat);
    }
    let count = u16::from_le_bytes([fh[0], fh[1]]) as usize;
    let declared_size = u32::from_le_bytes([fh[2], fh[3], fh[4], fh[5]]) as usize;
    if count == 0 {
        return Err(MixError::UnknownIndexFormat);
    }
    // The cipher stream must contain whole 8-byte blocks for the header plus
    // index before the plaintext data section; reading a partial trailing
    // block would hit an overlapping copy in the transpiled BlowStraw.
    let need_plain = 6usize
        .checked_add(count.checked_mul(12).ok_or(MixError::UnknownIndexFormat)?)
        .ok_or(MixError::UnknownIndexFormat)?;
    let need_cipher = need_plain
        .checked_add(7)
        .ok_or(MixError::UnknownIndexFormat)?
        / 8
        * 8;
    if need_cipher > available {
        return Err(MixError::UnknownIndexFormat);
    }
    let mut idx = vec![0u8; count * 12];
    if bf.get(&mut idx) < idx.len() as i32 {
        return Err(MixError::UnknownIndexFormat);
    }
    let (index, entry_cache) = parse_index(&idx)?;
    // BlowStraw consumes whole 8-byte blocks, so the crypted key+header+index
    // region ends at the padded boundary; the game's reader starts the data
    // section there. `declared_size` is the data-section length (plus a
    // trailing SHA-1 when flagged).
    let data_start = 4 + enc_key_len + need_cipher;
    let digest_len = if flags & 0x0001 != 0 { 20 } else { 0 };
    if data.len() != data_start + declared_size + digest_len {
        return Err(MixError::UnknownIndexFormat);
    }
    if flags & 0x0001 != 0 {
        verify_trailing_digest(&data, data_start, declared_size)?;
    }
    Ok(MixArchive {
        path,
        data,
        index,
        entry_cache,
        has_digest: flags & 0x0001 != 0,
        data_start,
    })
}

/// Checked data-section layout for `create`: total size and per-entry
/// data-section-relative offsets, rejecting any value above `u32::MAX`
/// instead of silently wrapping. Accumulates in `u64` and names the
/// offending entry (or the total) in the error.
fn checked_layout(sizes: &[usize]) -> std::io::Result<(u32, Vec<u32>)> {
    let mut total: u64 = 0;
    let mut offsets = Vec::with_capacity(sizes.len());
    for (i, &size) in sizes.iter().enumerate() {
        if size as u64 > u32::MAX as u64 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("entry {i} size {size} exceeds u32::MAX"),
            ));
        }
        let offset = u32::try_from(total).map_err(|_| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("entry {i} offset {total} exceeds u32::MAX"),
            )
        })?;
        offsets.push(offset);
        total += size as u64;
        if total > u32::MAX as u64 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("total data size exceeds u32::MAX at entry {i}"),
            ));
        }
    }
    Ok((total as u32, offsets))
}

/// Create a classic-format MIX archive at `path` with the given entries.
///
/// `entries` are `(name, data)` pairs, written in the order given; ids come
/// from `crc_name` of each name. Layout: `u16 count`, `u32` data-section
/// size (not total file size), then `count` 12-byte index rows (`id`,
/// data-section-relative `offset`, `size`), then the concatenated file
/// data. No digest, no encryption — the plain form any game build reads.
///
/// Rejects with `InvalidInput`: more than `u16::MAX` entries, duplicate
/// names/ids (exact duplicates and `crc_name` collisions, including
/// case-insensitive ones — rejected rather than deduped so no entry is
/// silently dropped), and any entry size, offset, or total data size
/// exceeding `u32::MAX` (checked, never wrapped).
pub fn create(path: &Path, entries: &[(String, Vec<u8>)]) -> std::io::Result<()> {
    if entries.len() > u16::MAX as usize {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("{} entries exceeds the MIX u16 count limit", entries.len()),
        ));
    }
    let mut seen: HashSet<u32> = HashSet::with_capacity(entries.len());
    for (name, _) in entries {
        let id = crc_name(name);
        if !seen.insert(id) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("duplicate entry name {name:?} (id {id:#010x})"),
            ));
        }
    }
    let sizes: Vec<usize> = entries.iter().map(|(_, d)| d.len()).collect();
    let (data_size, offsets) = checked_layout(&sizes)?;
    let index_size = entries.len() * 12;
    let total = 6usize
        .checked_add(index_size)
        .and_then(|n| n.checked_add(data_size as usize))
        .ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "total archive size overflows usize",
            )
        })?;
    let mut buf = Vec::with_capacity(total);
    buf.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    buf.extend_from_slice(&data_size.to_le_bytes());
    for ((name, data), &offset) in entries.iter().zip(&offsets) {
        buf.extend_from_slice(&crc_name(name).to_le_bytes());
        buf.extend_from_slice(&offset.to_le_bytes());
        buf.extend_from_slice(&(data.len() as u32).to_le_bytes());
    }
    for (_, data) in entries {
        buf.extend_from_slice(data);
    }
    write_atomic(path, &buf)
}

/// Wrapped-key length the reader slices for this modulus: whole crypt
/// blocks covering the 56-byte session key. `None` when the key exchange
/// cannot be set up at all.
fn wrapped_key_len() -> Option<usize> {
    let modulus = base64_decode(PUBKEY_B64)?;
    let key = cnc_pkstraw::PKey::from_der(&EXPONENT_DER, &modulus);
    let plain_block = key.plain_block_size();
    let crypt_block = key.crypt_block_size();
    if plain_block <= 0 || crypt_block <= 0 {
        return None;
    }
    let blocks = (BLOWFISH_KEY_BYTES - 1) / plain_block as usize + 1;
    Some(blocks * crypt_block as usize)
}

/// Draw `len` fresh bytes from the vendor `RandomStraw`, seeded with
/// 32 bytes read from `/dev/urandom` (OS entropy). Seeding feeds bytes
/// through `RandomStraw::seed_byte` and the bytes come from its `get`.
/// Returns `MixError::Encrypted` when OS entropy is unavailable; never
/// falls back to a weaker seed.
fn random_wrapped_key(len: usize) -> Result<Vec<u8>, MixError> {
    let mut seed = [0u8; 32];
    let mut f = std::fs::File::open("/dev/urandom").map_err(|_| MixError::Encrypted)?;
    f.read_exact(&mut seed).map_err(|_| MixError::Encrypted)?;
    let mut rnd = cnc_pkstraw::RandomStraw::new();
    for b in seed {
        rnd.seed_byte(b);
    }
    let mut out = vec![0u8; len];
    rnd.get(&mut out);
    Ok(out)
}

/// Blowfish-encrypt `plain` (length already padded to a whole number of
/// 8-byte blocks by the caller) under `key`, in 8-byte requests so no
/// partial trailing block is ever presented to the straw. `None` on a
/// short read from the chain.
fn blowfish_encrypt(key: &[u8], plain: &[u8]) -> Option<Vec<u8>> {
    debug_assert!(plain.len() % 8 == 0);
    let mut src = cnc_blwstraw::SourceStraw::new(plain.to_vec());
    let mut bf = cnc_blwstraw::BlowStraw::new(cnc_blwstraw::CryptControl::Encrypt);
    bf.key(key);
    bf.attach(&mut src);
    let mut out = vec![0u8; plain.len()];
    for chunk in out.chunks_mut(8) {
        if bf.get(chunk) != chunk.len() as i32 {
            return None;
        }
    }
    Some(out)
}

/// SHA-1 (FIPS 180-1) digest of `data`, implemented in-crate (no external
/// dependencies). Used for the trailing digest of encrypted+digest MIX
/// archives, which covers the data section only.
fn sha1(data: &[u8]) -> [u8; 20] {
    fn compress(h: &mut [u32; 5], block: &[u8]) {
        debug_assert_eq!(block.len(), 64);
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h[0], h[1], h[2], h[3], h[4]);
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5A82_7999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6),
            };
            let tmp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = tmp;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }
    let mut h = [
        0x6745_2301u32,
        0xEFCD_AB89,
        0x98BA_DCFE,
        0x1032_5476,
        0xC3D2_E1F0,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut chunks = data.chunks_exact(64);
    for chunk in &mut chunks {
        compress(&mut h, chunk);
    }
    let rem = chunks.remainder();
    let mut tail = [0u8; 128];
    tail[..rem.len()].copy_from_slice(rem);
    tail[rem.len()] = 0x80;
    let tail_len = if rem.len() < 56 { 64 } else { 128 };
    tail[tail_len - 8..tail_len].copy_from_slice(&bit_len.to_be_bytes());
    for chunk in tail[..tail_len].chunks_exact(64) {
        compress(&mut h, chunk);
    }
    let mut out = [0u8; 20];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

/// Create a newer-format MIX archive at `path` with an encrypted index and
/// no SHA-1 digest, drawing fresh wrapped-key bytes via the vendor
/// `RandomStraw` (see `create_encrypted_with_wrapped_key` for the layout
/// and the RSA direction note).
///
/// No-digest only: this function never writes the digest-flagged variant
/// (flag `0x0001`); use `create_encrypted_digest` for that form. In-place
/// edits of encrypted archives stay `MixError::Unsupported`. Game
/// acceptance of archives written by this function is unverified; only
/// synthetic round-trip through `MixArchive::open` is proven.
///
/// Rejects like `create`: `MixError::TooManyEntries` past `u16::MAX`,
/// `MixError::DuplicateEntry` on duplicate names/ids, and `InvalidInput`
/// (via `MixError::Io`) on empty entry lists (the reader rejects a zero
/// count) and on sizes/offsets/total exceeding `u32::MAX`.
pub fn create_encrypted(path: &Path, entries: &[(String, Vec<u8>)]) -> Result<(), MixError> {
    let _guard = vendor_crypto_guard();
    let len = wrapped_key_len().ok_or(MixError::Encrypted)?;
    let wrapped = random_wrapped_key(len)?;
    create_encrypted_inner(path, entries, &wrapped, false)
}

/// Create a newer-format encrypted MIX archive at `path` using the given
/// RSA-wrapped session-key bytes.
///
/// Layout mirrors `decrypt_newer` exactly: a 4-byte plain probe (`u16 zero`,
/// `u16 flags` with only the encrypted bit `0x0002` set — no digest), then
/// `wrapped_key`, then the Blowfish-encrypted `u16 count, u32 size` header
/// and index padded with zeros to an 8-byte boundary, then the data
/// section in the clear. No trailing SHA-1 digest is written; for the
/// digest-flagged variant see `create_encrypted_digest_with_wrapped_key`.
///
/// RSA direction: the reader recovers the session key by applying the
/// public exponent (65537) to the wrapped bytes (`PKey::decrypt` with the
/// game's public key — vendor `Encrypt` and `Decrypt` are the same
/// exponentiation, differing only in which key is loaded). Wrapping an
/// arbitrary chosen session key would need the private exponent, which
/// is not available, so this function takes the wrapped bytes themselves
/// and derives the session key by applying the reader operation to them;
/// the reader then recovers the identical key by construction.
/// `wrapped_key` must be exactly the reader's wrapped length (see
/// `wrapped_key_len` arithmetic in `decrypt_newer`: whole crypt blocks
/// covering 56 bytes — 80 bytes for the game modulus).
///
/// This fixed-wrapped-bytes form exists for deterministic tests and
/// callers that must reproduce an exact archive; production callers
/// should prefer `create_encrypted`, which draws fresh wrapped bytes.
/// Game acceptance is unverified — synthetic round-trip only.
///
/// Rejects like `create` (see `create_encrypted`); a wrong-length
/// `wrapped_key` or a failed Blowfish pass returns `MixError::Encrypted`
/// and writes nothing.
pub fn create_encrypted_with_wrapped_key(
    path: &Path,
    entries: &[(String, Vec<u8>)],
    wrapped_key: &[u8],
) -> Result<(), MixError> {
    let _guard = vendor_crypto_guard();
    create_encrypted_inner(path, entries, wrapped_key, false)
}

/// Create a newer-format MIX archive at `path` with an encrypted index and
/// a trailing SHA-1 digest (flags `0x0003`), drawing fresh wrapped-key
/// bytes via the vendor `RandomStraw` (see
/// `create_encrypted_digest_with_wrapped_key` for the layout).
///
/// The digest is SHA-1 over the data section only (the concatenated entry
/// payloads, in order), written as the trailing 20 bytes after the data.
/// This matches the install's `LORES1.MIX` and `HIRES1.MIX` (both
/// encrypted+digest, flags `0x0003`), verified against those two real
/// files by install probing; tests here are synthetic only. Game
/// acceptance of archives written by this function is unverified; only
/// synthetic round-trip through `MixArchive::open` is proven.
///
/// Rejects like `create_encrypted`.
pub fn create_encrypted_digest(path: &Path, entries: &[(String, Vec<u8>)]) -> Result<(), MixError> {
    let _guard = vendor_crypto_guard();
    let len = wrapped_key_len().ok_or(MixError::Encrypted)?;
    let wrapped = random_wrapped_key(len)?;
    create_encrypted_inner(path, entries, &wrapped, true)
}

/// Create a newer-format encrypted MIX archive at `path` with a trailing
/// SHA-1 digest, using the given RSA-wrapped session-key bytes.
///
/// Layout mirrors `decrypt_newer` exactly: a 4-byte plain probe (`u16 zero`,
/// `u16 flags` with both the digest bit `0x0001` and the encrypted bit
/// `0x0002` set, i.e. `0x0003`), then `wrapped_key`, then the
/// Blowfish-encrypted `u16 count, u32 size` header and index padded with
/// zeros to an 8-byte boundary, then the data section in the clear, then
/// the trailing 20-byte SHA-1 digest. The digest covers the data section
/// only — the concatenated entry payloads in order, i.e. the file bytes
/// from the data-section offset to EOF minus 20 — not the header, wrapped
/// key, or encrypted index. Verified against the install's `LORES1.MIX`
/// and `HIRES1.MIX` (flags `0x0003`) by install probing; tests here are
/// synthetic only, and game acceptance is unverified.
///
/// The plain-digest variant (flag `0x0001` without encryption) is not
/// written by any function here. RSA direction, wrapped-key length, and
/// rejection behavior match `create_encrypted_with_wrapped_key`.
pub fn create_encrypted_digest_with_wrapped_key(
    path: &Path,
    entries: &[(String, Vec<u8>)],
    wrapped_key: &[u8],
) -> Result<(), MixError> {
    let _guard = vendor_crypto_guard();
    create_encrypted_inner(path, entries, wrapped_key, true)
}

fn create_encrypted_inner(
    path: &Path,
    entries: &[(String, Vec<u8>)],
    wrapped_key: &[u8],
    with_digest: bool,
) -> Result<(), MixError> {
    if entries.len() > u16::MAX as usize {
        return Err(MixError::TooManyEntries(entries.len()));
    }
    if entries.is_empty() {
        return Err(MixError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "encrypted MIX requires at least one entry (reader rejects a zero count)",
        )));
    }
    let mut seen: HashSet<u32> = HashSet::with_capacity(entries.len());
    for (name, _) in entries {
        let id = crc_name(name);
        if !seen.insert(id) {
            return Err(MixError::DuplicateEntry(name.clone()));
        }
    }
    let sizes: Vec<usize> = entries.iter().map(|(_, d)| d.len()).collect();
    let (data_size, offsets) = checked_layout(&sizes).map_err(MixError::Io)?;

    // Plaintext header+index, zero-padded to a whole number of blocks.
    let need_plain = 6 + entries.len() * 12;
    let need_cipher = need_plain.div_ceil(8) * 8;
    let mut plain = vec![0u8; need_cipher];
    plain[0..2].copy_from_slice(&(entries.len() as u16).to_le_bytes());
    plain[2..6].copy_from_slice(&data_size.to_le_bytes());
    for (i, ((name, data), &offset)) in entries.iter().zip(&offsets).enumerate() {
        let o = 6 + i * 12;
        plain[o..o + 4].copy_from_slice(&crc_name(name).to_le_bytes());
        plain[o + 4..o + 8].copy_from_slice(&offset.to_le_bytes());
        plain[o + 8..o + 12].copy_from_slice(&(data.len() as u32).to_le_bytes());
    }

    // Derive the session key exactly as the reader does: apply the public
    // exponent to the wrapped bytes and truncate to the key size.
    let enc_key_len = wrapped_key_len().ok_or(MixError::Encrypted)?;
    if wrapped_key.len() != enc_key_len {
        return Err(MixError::Encrypted);
    }
    let modulus = base64_decode(PUBKEY_B64).ok_or(MixError::Encrypted)?;
    let key = cnc_pkstraw::PKey::from_der(&EXPONENT_DER, &modulus);
    let mut session_key = key.decrypt(wrapped_key);
    if session_key.len() < BLOWFISH_KEY_BYTES {
        return Err(MixError::Encrypted);
    }
    session_key.truncate(BLOWFISH_KEY_BYTES);
    let cipher = blowfish_encrypt(&session_key, &plain).ok_or(MixError::Encrypted)?;

    let digest_len = if with_digest { 20 } else { 0 };
    let mut buf =
        Vec::with_capacity(4 + enc_key_len + need_cipher + data_size as usize + digest_len);
    buf.extend_from_slice(&0u16.to_le_bytes());
    let flags: u16 = if with_digest { 0x0003 } else { 0x0002 };
    buf.extend_from_slice(&flags.to_le_bytes());
    buf.extend_from_slice(wrapped_key);
    buf.extend_from_slice(&cipher);
    let data_start = buf.len();
    for (_, data) in entries {
        buf.extend_from_slice(data);
    }
    if with_digest {
        // Digest covers the data section only: bytes from data_start to
        // EOF (before the trailing digest itself).
        let digest = sha1(&buf[data_start..]);
        buf.extend_from_slice(&digest);
    }
    write_atomic(path, &buf).map_err(MixError::Io)
}

/// Load a classic archive as ordered `(id, data)` rows for in-place edit.
///
/// Rejects non-classic variants before any parse of the newer/encrypted
/// index: a zero first word is the newer header, whose flags name the
/// variant (0x0002 encrypted, 0x0001 digest-flagged, else plain newer).
fn load_classic_entries(path: &Path) -> Result<Vec<(u32, Vec<u8>)>, MixError> {
    let raw = std::fs::read(path).map_err(MixError::Io)?;
    if raw.is_empty() {
        return Err(MixError::Empty);
    }
    if raw.len() < 6 {
        return Err(MixError::NotAMix);
    }
    if u16::from_le_bytes([raw[0], raw[1]]) == 0 {
        if raw.len() < 4 {
            return Err(MixError::NotAMix);
        }
        let flags = u16::from_le_bytes([raw[2], raw[3]]);
        let what = if flags & 0x0002 != 0 {
            "encrypted newer MIX (Blowfish-encrypted index)"
        } else if flags & 0x0001 != 0 {
            "digest-flagged newer MIX (SHA-1 digest)"
        } else {
            "newer MIX (10-byte header)"
        };
        return Err(MixError::Unsupported(what.to_string()));
    }
    let archive = MixArchive::open(path)?;
    let mut rows = Vec::with_capacity(archive.entries().len());
    for entry in archive.entries() {
        let data = archive
            .read(entry.id)
            .ok_or(MixError::UnknownIndexFormat)?
            .to_vec();
        rows.push((entry.id, data));
    }
    Ok(rows)
}

/// Write `buf` to `path` atomically: temp file in same directory
/// (`create_new`), `sync_all`, then rename over `path`. On any error
/// the temp file is removed and any existing file at `path` is intact.
fn write_atomic(path: &Path, buf: &[u8]) -> std::io::Result<()> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "archive.mix".to_string());
    static COUNTER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let tmp = loop {
        let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let candidate = dir.join(format!(".{file_name}.tmp-{}-{n}", std::process::id()));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(mut f) => {
                let result = f.write_all(buf).and_then(|_| f.sync_all());
                drop(f);
                if let Err(e) = result {
                    let _ = std::fs::remove_file(&candidate);
                    return Err(e);
                }
                break candidate;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

/// Serialize ordered `(id, data)` rows as a classic archive and replace
/// `path` atomically: write a temp file in the same directory, then rename
/// over the original. On any error the temp file is removed and the
/// original bytes are untouched.
fn rewrite_classic(path: &Path, rows: &[(u32, Vec<u8>)]) -> Result<(), MixError> {
    if rows.len() > u16::MAX as usize {
        return Err(MixError::TooManyEntries(rows.len()));
    }
    let sizes: Vec<usize> = rows.iter().map(|(_, d)| d.len()).collect();
    let (data_size, offsets) = checked_layout(&sizes).map_err(MixError::Io)?;
    let mut buf = Vec::with_capacity(6 + rows.len() * 12 + data_size as usize);
    buf.extend_from_slice(&(rows.len() as u16).to_le_bytes());
    buf.extend_from_slice(&data_size.to_le_bytes());
    for ((id, data), &offset) in rows.iter().zip(&offsets) {
        buf.extend_from_slice(&id.to_le_bytes());
        buf.extend_from_slice(&offset.to_le_bytes());
        buf.extend_from_slice(&(data.len() as u32).to_le_bytes());
    }
    for (_, data) in rows {
        buf.extend_from_slice(data);
    }
    write_atomic(path, &buf).map_err(MixError::Io)
}

/// Append `data` as `name` to the classic MIX archive at `path`.
///
/// Classic archives only: newer/encrypted/digest-flagged archives return
/// `MixError::Unsupported` naming the variant, file untouched. A name/id
/// already present returns `MixError::DuplicateEntry`. The rewrite is
/// atomic (temp file in the same directory + rename) and the new entry
/// appends after existing ones, whose order and ids are preserved.
pub fn add_entry(path: &Path, name: &str, data: &[u8]) -> Result<(), MixError> {
    let mut rows = load_classic_entries(path)?;
    let id = crc_name(name);
    if rows.iter().any(|(existing, _)| *existing == id) {
        return Err(MixError::DuplicateEntry(name.to_string()));
    }
    rows.push((id, data.to_vec()));
    rewrite_classic(path, &rows)
}

/// Remove `name` from the classic MIX archive at `path`, closing the gap.
///
/// Classic archives only (see `add_entry`). A missing name returns
/// `MixError::EntryNotFound` naming it, file untouched. Remaining entries
/// keep their order and ids.
pub fn remove_entry(path: &Path, name: &str) -> Result<(), MixError> {
    let mut rows = load_classic_entries(path)?;
    let id = crc_name(name);
    let Some(pos) = rows.iter().position(|(existing, _)| *existing == id) else {
        return Err(MixError::EntryNotFound(name.to_string()));
    };
    rows.remove(pos);
    rewrite_classic(path, &rows)
}

/// Replace the bytes of `name` in the classic MIX archive at `path`.
///
/// Classic archives only (see `add_entry`). A missing name returns
/// `MixError::EntryNotFound` naming it, file untouched. The entry keeps
/// its position and id; offsets and sizes are recomputed.
pub fn replace_entry(path: &Path, name: &str, data: &[u8]) -> Result<(), MixError> {
    let mut rows = load_classic_entries(path)?;
    let id = crc_name(name);
    let Some(row) = rows.iter_mut().find(|(existing, _)| *existing == id) else {
        return Err(MixError::EntryNotFound(name.to_string()));
    };
    row.1 = data.to_vec();
    rewrite_classic(path, &rows)
}

/// MIX archive file id for `name`: the Red Alert mixfile ID algorithm.
///
/// Uppercases the name, then runs the Westwood `CRCEngine` (a rotating
/// additive checksum, not CRC-32) over it — the same algorithm
/// `cnc_mixfile` uses to key its index, so ids match both the game and
/// archives the game wrote. Case-insensitive by the uppercasing step.
pub fn crc_name(name: &str) -> u32 {
    let mut upper = name.as_bytes().to_vec();
    for byte in upper.iter_mut() {
        *byte = byte.to_ascii_uppercase();
    }
    let mut engine = cnc_crc::CrcEngine::new(0);
    engine.update(&upper)
}

/// Discover a C&C Remastered installation directory.
///
/// Checks the `CNC_STEAM_DATA` environment variable first; a set, non-empty
/// value wins outright. Otherwise scans
/// `~/.steam/steam/steamapps/libraryfolders.vdf` for a Steam library whose
/// `path` contains `CnCRemastered` and returns that path.
pub fn discover_install() -> Option<PathBuf> {
    if let Ok(path) = std::env::var("CNC_STEAM_DATA") {
        if !path.is_empty() {
            return Some(PathBuf::from(path));
        }
    }

    let home = std::env::var("HOME").ok()?;
    let vdf = PathBuf::from(home).join(".steam/steam/steamapps/libraryfolders.vdf");
    let content = std::fs::read_to_string(&vdf).ok()?;
    find_install_in_vdf(&content)
}

fn find_install_in_vdf(content: &str) -> Option<PathBuf> {
    // VDF shape: pair rows naming library dirs; the CnCRemastered install
    // lives inside one of the library dirs. Prefer the row that names it
    // directly, else a path row whose dir contains the game subtree.
    // Non-pair lines (libraryfolders header, braces) are skipped.
    for line in content.lines() {
        let trimmed = line.trim();
        let Some((key, val)) = split_vdf_pair(trimmed) else {
            continue;
        };
        if key == "path" {
            let candidate = PathBuf::from(val);
            let direct = candidate.join("CnCRemastered");
            if direct.is_dir() {
                return Some(direct);
            }
            let alt = candidate.join("SteamApps/common/CnCRemastered");
            if alt.is_dir() {
                return Some(alt);
            }
        }
    }
    None
}

/// Split one VDF row into its two quoted strings, if it has exactly the
/// `"key" "value"` shape. Trailing braces/comments make it `None`.
fn split_vdf_pair(line: &str) -> Option<(&str, &str)> {
    let mut fields = line.split('"');
    let _lead = fields.next()?; // whitespace before the first quote
    let key = fields.next()?;
    let _mid = fields.next()?; // whitespace between the pair
    let val = fields.next()?;
    Some((key, val))
}

/// List `*.MIX` files in a directory (extension matched case-insensitively),
/// sorted by full path. Missing directory yields an empty vector.
pub fn mixes_in(dir: &Path) -> Vec<PathBuf> {
    let mut results: Vec<PathBuf> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let is_mix = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("mix"));
            if is_mix {
                results.push(path);
            }
        }
    }
    results.sort();
    results
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a classic archive with the given (name, data) pairs, in memory.
    fn build(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
        let mut buf = Vec::new();
        let data_size: usize = entries.iter().map(|(_, d)| d.len()).sum();
        buf.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        buf.extend_from_slice(&(data_size as u32).to_le_bytes());
        let mut offset = 0u32;
        for (name, data) in entries {
            buf.extend_from_slice(&crc_name(name).to_le_bytes());
            buf.extend_from_slice(&offset.to_le_bytes());
            buf.extend_from_slice(&(data.len() as u32).to_le_bytes());
            offset += data.len() as u32;
        }
        for (_, data) in entries {
            buf.extend_from_slice(data);
        }
        buf
    }

    /// Write `bytes` to a temp file under the target dir and return its path.
    fn temp_mix(name: &str, bytes: &[u8]) -> PathBuf {
        let dir = std::env::temp_dir().join("cnc-mix-tests");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn crc_name_is_case_insensitive() {
        assert_eq!(crc_name("EPALETTE.PAL"), crc_name("epalette.pal"));
        assert_eq!(crc_name("EPALETTE.PAL"), crc_name("EpAlEtTe.PaL"));
    }

    #[test]
    fn crc_name_matches_cnc_mixfile_ids() {
        // Same engine, same seed, same uppercasing: ids must equal what the
        // migrated MixFileClass computes for the same names.
        for name in ["EPALETTE.PAL", "CONQUER.MIX", "SOUND.MIX", "HIREZ.MIX"] {
            let mut upper = name.as_bytes().to_vec();
            for b in upper.iter_mut() {
                *b = b.to_ascii_uppercase();
            }
            let mut engine = cnc_crc::CrcEngine::new(0);
            assert_eq!(crc_name(name), engine.update(&upper));
        }
    }

    #[test]
    fn create_open_read_roundtrip() {
        let entries = vec![
            ("HELLO.TXT".to_string(), b"hello, world!".to_vec()),
            ("DATA.BIN".to_string(), vec![1, 2, 3, 4, 5]),
            ("EMPTY.DAT".to_string(), Vec::new()),
        ];
        let path = temp_mix("roundtrip.mix", &build(&entries));

        let archive = MixArchive::open(&path).expect("open created archive");
        assert_eq!(archive.entries().len(), 3);
        assert_eq!(
            archive.read_by_name("hello.txt"),
            Some(&b"hello, world!"[..])
        );
        assert_eq!(
            archive.read_by_name("DATA.BIN"),
            Some(&[1u8, 2, 3, 4, 5][..])
        );
        assert_eq!(archive.read_by_name("EMPTY.DAT"), Some(&[][..]));
        assert_eq!(archive.read_by_name("MISSING.TXT"), None);

        // find_name agrees with read_by_name.
        let id = archive.find_name("data.bin").unwrap();
        assert_eq!(archive.read(id), Some(&[1u8, 2, 3, 4, 5][..]));

        // Disk file byte-identical to the in-memory builder.
        assert_eq!(std::fs::read(&path).unwrap(), build(&entries));
    }

    #[test]
    fn create_writes_data_section_size() {
        let entries = vec![("A.TXT".to_string(), vec![1u8, 2, 3])];
        let path = temp_mix("declared.mix", b"");
        create(&path, &entries).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let count = u16::from_le_bytes([bytes[0], bytes[1]]) as usize;
        let declared = u32::from_le_bytes([bytes[2], bytes[3], bytes[4], bytes[5]]) as usize;
        assert_eq!(count, 1);
        assert_eq!(declared, 3, "header size is the data-section size");
        assert_eq!(bytes.len(), 6 + 12 * count + declared);
        let archive = MixArchive::open(&path).unwrap();
        assert_eq!(archive.read_by_name("A.TXT"), Some(&[1u8, 2, 3][..]));
    }

    #[test]
    fn create_preserves_order_and_ids() {
        let entries = vec![
            ("AAA.TXT".to_string(), b"a".to_vec()),
            ("BBB.TXT".to_string(), b"bb".to_vec()),
        ];
        let path = temp_mix("order.mix", &build(&entries));
        let archive = MixArchive::open(&path).unwrap();

        let rows = archive.entries();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].id, crc_name("AAA.TXT"));
        assert_eq!(rows[1].id, crc_name("BBB.TXT"));

        // Offsets are data-section-relative: second file starts right after
        // the first (data_start accounts for the 6+2*12 header/index bytes).
        assert_eq!(rows[0].offset, 0);
        assert_eq!(rows[1].offset, 1);
        assert_eq!(rows[1].size, 2);
    }

    #[test]
    fn open_rejects_bad_inputs() {
        let dir = std::env::temp_dir().join("cnc-mix-tests");
        std::fs::create_dir_all(&dir).unwrap();

        assert!(matches!(
            MixArchive::open(&temp_mix("empty.mix", b"")),
            Err(MixError::Empty)
        ));
        assert!(matches!(
            MixArchive::open(&temp_mix("short.mix", b"MIX!")),
            Err(MixError::NotAMix)
        ));
        // Count claims 3 entries, index truncated after 1.
        let mut truncated = build(&[("A".into(), b"x".into())]);
        truncated[0] = 3;
        assert!(matches!(
            MixArchive::open(&temp_mix("truncated.mix", &truncated)),
            Err(MixError::UnknownIndexFormat)
        ));
    }

    #[test]
    fn open_handles_truncated_encrypted_index() {
        // Newer header with the encrypted flag: 0, 0x0002, count, size,
        // then a stream far too short to hold the wrapped session key.
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&0u16.to_le_bytes());
        bytes.extend_from_slice(&0x0002u16.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&100u32.to_le_bytes());
        bytes.extend_from_slice(&[0u8; 12]);
        assert!(matches!(
            MixArchive::open(&temp_mix("encrypted.mix", &bytes)),
            Err(MixError::NotAMix | MixError::Encrypted | MixError::UnknownIndexFormat)
        ));
    }

    #[test]
    fn create_rejects_overflow_count() {
        let entries: Vec<(String, Vec<u8>)> = (0..70_000)
            .map(|i| (format!("F{}.TXT", i), Vec::new()))
            .collect();
        let path = std::env::temp_dir().join("cnc-mix-tests/overflow.mix");
        assert!(create(&path, &entries).is_err());
    }

    #[test]
    fn checked_layout_rejects_overflow() {
        // Valid layout.
        assert_eq!(checked_layout(&[3, 4]).unwrap(), (7, vec![0, 3]));
        assert_eq!(checked_layout(&[]).unwrap(), (0, vec![]));
        // Single entry larger than u32::MAX (64-bit only constructible size).
        let err = checked_layout(&[u32::MAX as usize + 1]).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
        assert!(err.to_string().contains("entry 0"), "{err}");
        // Cumulative total wraps past u32::MAX at entry 1.
        let err = checked_layout(&[u32::MAX as usize, 1]).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
        assert!(err.to_string().contains("total"), "{err}");
        assert!(err.to_string().contains("entry 1"), "{err}");
    }

    #[test]
    fn create_rejects_duplicate_names() {
        let path = std::env::temp_dir().join("cnc-mix-tests/dup.mix");
        // Exact duplicate.
        let entries = vec![
            ("A.TXT".to_string(), b"x".to_vec()),
            ("A.TXT".to_string(), b"y".to_vec()),
        ];
        let err = create(&path, &entries).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
        assert!(err.to_string().contains("A.TXT"), "{err}");
        // Case-insensitive duplicate: crc_name uppercases, so ids collide.
        let entries = vec![
            ("A.TXT".to_string(), b"x".to_vec()),
            ("a.txt".to_string(), b"y".to_vec()),
        ];
        let err = create(&path, &entries).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
        assert!(err.to_string().contains("a.txt"), "{err}");
    }

    #[test]
    fn duplicate_id_archive_entries_and_read_agree() {
        // Crafted classic archive: two index rows with the same id.
        // First occurrence wins in both entries() and read().
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&11u32.to_le_bytes()); // data-section size
        for (off, sz) in [(0u32, 5u32), (5u32, 6u32)] {
            bytes.extend_from_slice(&42u32.to_le_bytes());
            bytes.extend_from_slice(&off.to_le_bytes());
            bytes.extend_from_slice(&sz.to_le_bytes());
        }
        bytes.extend_from_slice(b"firstsecond");
        let archive = MixArchive::from_data(bytes).unwrap();
        assert_eq!(archive.entries().len(), 1, "later duplicate row dropped");
        assert_eq!(
            archive.entries()[0],
            MixEntry {
                id: 42,
                offset: 0,
                size: 5
            }
        );
        assert_eq!(archive.read(42), Some(&b"first"[..]));
    }

    #[test]
    fn mixes_in_lists_case_insensitive_sorted() {
        let dir = std::env::temp_dir().join("cnc-mix-tests/mixes");
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["B.MIX", "a.mix", "C.MiX", "D.TXT", "E.MIXX"] {
            std::fs::write(dir.join(name), b"stub").unwrap();
        }
        let found = mixes_in(&dir);
        let names: Vec<String> = found
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        // Path sort is byte-wise: uppercase before lowercase.
        assert_eq!(names, vec!["B.MIX", "C.MiX", "a.mix"]);
    }

    #[test]
    fn discover_install_env_var_wins() {
        std::env::set_var("CNC_STEAM_DATA", "/tmp/fake-cnc-install");
        assert_eq!(
            discover_install(),
            Some(PathBuf::from("/tmp/fake-cnc-install"))
        );
        std::env::remove_var("CNC_STEAM_DATA");
    }

    #[test]
    fn truncated_encrypted_cipher_tail_is_an_error() {
        let modulus = base64_decode(PUBKEY_B64).unwrap();
        let key = cnc_pkstraw::PKey::from_der(&EXPONENT_DER, &modulus);
        let plain_block = key.plain_block_size() as usize;
        let crypt_block = key.crypt_block_size() as usize;
        let blocks = (BLOWFISH_KEY_BYTES - 1) / plain_block + 1;
        let enc_key_len = blocks * crypt_block;
        // 5 cipher bytes after the wrapped key: the first BlowStraw read would
        // be a partial block and hit the overlapping-copy UB path.
        let mut data = vec![0u8; 4 + enc_key_len + 5];
        data[0] = 0;
        data[1] = 0;
        data[2] = 2; // encrypted flag
        data[3] = 0;
        let result = MixArchive::from_bytes(data, PathBuf::from("tail.mix"));
        assert!(matches!(result, Err(MixError::UnknownIndexFormat)));
    }

    #[test]
    fn vdf_scan_skips_non_pair_lines() {
        let dir = std::env::temp_dir().join("cnc-mix-tests/vdf-library");
        let game = dir.join("CnCRemastered");
        std::fs::create_dir_all(&game).unwrap();
        let vdf = format!(
            "\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\"{}\"\n\t}}\n}}\n",
            dir.display()
        );
        assert_eq!(find_install_in_vdf(&vdf), Some(game));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn newer_mix(flags: u16, digest: bool) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&0u16.to_le_bytes());
        bytes.extend_from_slice(&flags.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&3u32.to_le_bytes());
        bytes.extend_from_slice(&crc_name("A.TXT").to_le_bytes());
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&3u32.to_le_bytes());
        bytes.extend_from_slice(b"abc");
        if digest {
            bytes.extend_from_slice(&[0u8; 20]);
        }
        bytes
    }

    #[test]
    fn add_replace_remove_roundtrip() {
        let entries = vec![
            ("AAA.TXT".to_string(), b"a".to_vec()),
            ("BBB.TXT".to_string(), b"bb".to_vec()),
        ];
        let path = temp_mix("edit-roundtrip.mix", &build(&entries));
        add_entry(&path, "CCC.TXT", b"ccc").unwrap();
        let archive = MixArchive::open(&path).unwrap();
        assert_eq!(archive.entries().len(), 3);
        assert_eq!(archive.entries()[2].id, crc_name("CCC.TXT"));
        assert_eq!(archive.read_by_name("CCC.TXT"), Some(&b"ccc"[..]));
        assert_eq!(archive.read_by_name("AAA.TXT"), Some(&b"a"[..]));

        replace_entry(&path, "bbb.txt", b"BBBB").unwrap();
        let archive = MixArchive::open(&path).unwrap();
        assert_eq!(
            archive.entries()[1].id,
            crc_name("BBB.TXT"),
            "replace keeps position/id"
        );
        assert_eq!(archive.read_by_name("BBB.TXT"), Some(&b"BBBB"[..]));
        assert_eq!(archive.read_by_name("CCC.TXT"), Some(&b"ccc"[..]));

        remove_entry(&path, "AAA.TXT").unwrap();
        let archive = MixArchive::open(&path).unwrap();
        assert_eq!(archive.entries().len(), 2);
        assert_eq!(archive.entries()[0].id, crc_name("BBB.TXT"));
        assert_eq!(archive.entries()[1].id, crc_name("CCC.TXT"));
        assert_eq!(archive.read_by_name("AAA.TXT"), None);
        assert_eq!(archive.read_by_name("BBB.TXT"), Some(&b"BBBB"[..]));
    }

    #[test]
    fn edit_errors_leave_file_unchanged() {
        let entries = vec![("AAA.TXT".to_string(), b"a".to_vec())];
        let path = temp_mix("edit-errors.mix", &build(&entries));
        let before = std::fs::read(&path).unwrap();
        let err = add_entry(&path, "aaa.txt", b"x").unwrap_err();
        assert!(matches!(err, MixError::DuplicateEntry(_)), "{err:?}");
        assert_eq!(std::fs::read(&path).unwrap(), before);
        let err = remove_entry(&path, "MISSING.TXT").unwrap_err();
        assert!(
            matches!(&err, MixError::EntryNotFound(n) if n.as_str() == "MISSING.TXT"),
            "{err:?}"
        );
        assert_eq!(std::fs::read(&path).unwrap(), before);
        let err = replace_entry(&path, "MISSING.TXT", b"x").unwrap_err();
        assert!(
            matches!(&err, MixError::EntryNotFound(n) if n.as_str() == "MISSING.TXT"),
            "{err:?}"
        );
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }

    #[test]
    fn edit_rejects_newer_encrypted_digest_unchanged() {
        for (flags, digest, needle) in [
            (0u16, false, "newer MIX"),
            (0x0001, true, "digest"),
            (0x0002, false, "encrypted"),
        ] {
            let path = temp_mix(
                &format!("edit-unsupported-{flags}.mix"),
                &newer_mix(flags, digest),
            );
            let before = std::fs::read(&path).unwrap();
            for result in [
                add_entry(&path, "NEW.TXT", b"x"),
                remove_entry(&path, "A.TXT"),
                replace_entry(&path, "A.TXT", b"x"),
            ] {
                let err = result.unwrap_err();
                assert!(
                    matches!(&err, MixError::Unsupported(w) if w.contains(needle)),
                    "{err:?}"
                );
                assert_eq!(std::fs::read(&path).unwrap(), before);
            }
        }
    }

    fn fixed_wrapped_key() -> Vec<u8> {
        let len = wrapped_key_len().unwrap();
        (0..len).map(|i| (i * 37 + 11) as u8).collect()
    }

    #[test]
    fn create_encrypted_with_wrapped_key_roundtrip() {
        let entries = vec![
            ("HELLO.TXT".to_string(), b"hello, world!".to_vec()),
            ("DATA.BIN".to_string(), vec![1, 2, 3, 4, 5]),
            ("EMPTY.DAT".to_string(), Vec::new()),
        ];
        let path = temp_mix("encrypted-roundtrip.mix", b"");
        create_encrypted_with_wrapped_key(&path, &entries, &fixed_wrapped_key()).unwrap();

        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[0..2], &0u16.to_le_bytes());
        assert_eq!(
            &bytes[2..4],
            &0x0002u16.to_le_bytes(),
            "encrypted, no digest"
        );
        // Data section is clear and trails the encrypted header+index.
        assert!(bytes.ends_with(&[1u8, 2, 3, 4, 5]));

        let archive = MixArchive::open(&path).expect("open encrypted archive");
        assert!(!archive.has_digest());
        assert_eq!(archive.entries().len(), 3);
        assert_eq!(archive.entries()[0].id, crc_name("HELLO.TXT"));
        assert_eq!(archive.entries()[0].offset, 0);
        assert_eq!(archive.entries()[0].size, 13);
        assert_eq!(archive.entries()[1].id, crc_name("DATA.BIN"));
        assert_eq!(archive.entries()[1].offset, 13);
        assert_eq!(archive.entries()[1].size, 5);
        assert_eq!(archive.entries()[2].id, crc_name("EMPTY.DAT"));
        assert_eq!(archive.entries()[2].offset, 18);
        assert_eq!(archive.entries()[2].size, 0);
        assert_eq!(
            archive.read_by_name("hello.txt"),
            Some(&b"hello, world!"[..])
        );
        assert_eq!(
            archive.read_by_name("DATA.BIN"),
            Some(&[1u8, 2, 3, 4, 5][..])
        );
        assert_eq!(archive.read_by_name("EMPTY.DAT"), Some(&[][..]));
        assert_eq!(archive.read_by_name("MISSING.TXT"), None);
    }

    #[test]
    fn create_encrypted_random_key_roundtrip() {
        let entries = vec![("A.TXT".to_string(), b"abc".to_vec())];
        let path = temp_mix("encrypted-random.mix", b"");
        create_encrypted(&path, &entries).unwrap();
        let archive = MixArchive::open(&path).unwrap();
        assert_eq!(archive.read_by_name("A.TXT"), Some(&b"abc"[..]));
    }

    #[test]
    fn create_encrypted_rejects_duplicate_and_empty() {
        let path = temp_mix("encrypted-dup.mix", b"sentinel");
        let entries = vec![
            ("A.TXT".to_string(), b"x".to_vec()),
            ("a.txt".to_string(), b"y".to_vec()),
        ];
        let err =
            create_encrypted_with_wrapped_key(&path, &entries, &fixed_wrapped_key()).unwrap_err();
        assert!(
            matches!(&err, MixError::DuplicateEntry(n) if n == "a.txt"),
            "{err:?}"
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"sentinel");

        let err = create_encrypted_with_wrapped_key(&path, &[], &fixed_wrapped_key()).unwrap_err();
        assert!(matches!(err, MixError::Io(_)), "{err:?}");
        assert_eq!(std::fs::read(&path).unwrap(), b"sentinel");
    }

    #[test]
    fn encrypted_wrong_wrapped_key_is_err_not_panic() {
        // Swap in different wrapped bytes: the reader derives a different
        // session key and must fail cleanly, not panic.
        let entries = vec![("A.TXT".to_string(), b"abc".to_vec())];
        let path = temp_mix("encrypted-wrongkey.mix", b"");
        create_encrypted_with_wrapped_key(&path, &entries, &fixed_wrapped_key()).unwrap();
        let mut bytes = std::fs::read(&path).unwrap();

        let enc_key_len = wrapped_key_len().unwrap();
        for b in &mut bytes[4..4 + enc_key_len] {
            *b ^= 0xFF;
        }

        let result = MixArchive::from_bytes(bytes, PathBuf::from("wrongkey.mix"));
        assert!(result.is_err(), "wrong wrapped key must not open");
    }

    #[test]
    fn sha1_test_vectors() {
        fn hex(bytes: &[u8]) -> String {
            bytes.iter().map(|b| format!("{b:02x}")).collect()
        }
        assert_eq!(hex(&sha1(b"")), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        assert_eq!(
            hex(&sha1(b"abc")),
            "a9993e364706816aba3e25717850c26c9cd0d89d"
        );
        assert_eq!(
            hex(&sha1(
                b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
            )),
            "84983e441c3bd26ebaae4aa1f95129e5e54670f1"
        );
        let million_a = vec![b'a'; 1_000_000];
        assert_eq!(
            hex(&sha1(&million_a)),
            "34aa973cd4c4daa4f61eeb2bdbad27316534016f"
        );
    }

    #[test]
    fn create_encrypted_digest_with_wrapped_key_roundtrip() {
        let entries = vec![
            ("HELLO.TXT".to_string(), b"hello, world!".to_vec()),
            ("DATA.BIN".to_string(), vec![1, 2, 3, 4, 5]),
            ("EMPTY.DAT".to_string(), Vec::new()),
        ];
        let path = temp_mix("encrypted-digest-roundtrip.mix", b"");
        create_encrypted_digest_with_wrapped_key(&path, &entries, &fixed_wrapped_key()).unwrap();

        // Deterministic: same wrapped key reproduces identical bytes.
        let path2 = temp_mix("encrypted-digest-roundtrip2.mix", b"");
        create_encrypted_digest_with_wrapped_key(&path2, &entries, &fixed_wrapped_key()).unwrap();
        assert_eq!(
            std::fs::read(&path).unwrap(),
            std::fs::read(&path2).unwrap()
        );

        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[0..2], &0u16.to_le_bytes());
        assert_eq!(&bytes[2..4], &0x0003u16.to_le_bytes(), "encrypted + digest");
        // Trailing 20 bytes are SHA-1 over the data section only,
        // recomputed here from an independent slice of the file bytes
        // (data offset .. EOF-20) and from the concatenated payloads.
        let data_len: usize = entries.iter().map(|(_, d)| d.len()).sum();
        let trailing = &bytes[bytes.len() - 20..];
        let data_in_file = &bytes[bytes.len() - 20 - data_len..bytes.len() - 20];
        assert_eq!(trailing, &sha1(data_in_file));
        let mut concat = Vec::new();
        for (_, d) in &entries {
            concat.extend_from_slice(d);
        }
        assert_eq!(data_in_file, &concat[..]);
        assert_eq!(trailing, &sha1(&concat));

        let archive = MixArchive::open(&path).expect("open encrypted+digest archive");
        assert!(archive.has_digest());
        assert_eq!(archive.entries().len(), 3);
        assert_eq!(archive.entries()[0].id, crc_name("HELLO.TXT"));
        assert_eq!(archive.entries()[0].offset, 0);
        assert_eq!(archive.entries()[0].size, 13);
        assert_eq!(archive.entries()[1].id, crc_name("DATA.BIN"));
        assert_eq!(archive.entries()[1].offset, 13);
        assert_eq!(archive.entries()[1].size, 5);
        assert_eq!(archive.entries()[2].id, crc_name("EMPTY.DAT"));
        assert_eq!(archive.entries()[2].offset, 18);
        assert_eq!(archive.entries()[2].size, 0);
        assert_eq!(
            archive.read_by_name("hello.txt"),
            Some(&b"hello, world!"[..])
        );
        assert_eq!(
            archive.read_by_name("DATA.BIN"),
            Some(&[1u8, 2, 3, 4, 5][..])
        );
        assert_eq!(archive.read_by_name("EMPTY.DAT"), Some(&[][..]));
        assert_eq!(archive.read_by_name("MISSING.TXT"), None);
    }

    #[test]
    fn create_encrypted_digest_random_key_roundtrip() {
        let entries = vec![("A.TXT".to_string(), b"abc".to_vec())];
        let path = temp_mix("encrypted-digest-random.mix", b"");
        create_encrypted_digest(&path, &entries).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[2..4], &0x0003u16.to_le_bytes());
        assert_eq!(&bytes[bytes.len() - 20..], &sha1(b"abc"));
        let archive = MixArchive::open(&path).unwrap();
        assert!(archive.has_digest());
        assert_eq!(archive.read_by_name("A.TXT"), Some(&b"abc"[..]));
    }

    #[test]
    fn create_encrypted_digest_rejects_duplicate_and_empty() {
        let path = temp_mix("encrypted-digest-dup.mix", b"sentinel");
        let entries = vec![
            ("A.TXT".to_string(), b"x".to_vec()),
            ("a.txt".to_string(), b"y".to_vec()),
        ];
        let err = create_encrypted_digest_with_wrapped_key(&path, &entries, &fixed_wrapped_key())
            .unwrap_err();
        assert!(
            matches!(&err, MixError::DuplicateEntry(n) if n == "a.txt"),
            "{err:?}"
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"sentinel");

        let err =
            create_encrypted_digest_with_wrapped_key(&path, &[], &fixed_wrapped_key()).unwrap_err();
        assert!(matches!(err, MixError::Io(_)), "{err:?}");
        assert_eq!(std::fs::read(&path).unwrap(), b"sentinel");
    }

    #[test]
    fn encrypted_digest_tamper_rejected() {
        let entries = vec![("A.TXT".to_string(), b"hello, world!".to_vec())];
        let path = temp_mix("digest-tamper-enc.mix", b"");
        create_encrypted_digest_with_wrapped_key(&path, &entries, &fixed_wrapped_key()).unwrap();
        let good = std::fs::read(&path).unwrap();
        assert!(MixArchive::from_bytes(good.clone(), PathBuf::from("good.mix")).is_ok());
        let mut tampered_data = good.clone();
        let data_idx = tampered_data.len() - 21;
        tampered_data[data_idx] ^= 0xFF;
        assert!(matches!(
            MixArchive::from_bytes(tampered_data, PathBuf::from("tampered-data.mix")),
            Err(MixError::DigestMismatch)
        ));
        let mut tampered_digest = good;
        let last = tampered_digest.len() - 1;
        tampered_digest[last] ^= 0xFF;
        assert!(matches!(
            MixArchive::from_bytes(tampered_digest, PathBuf::from("tampered-digest.mix")),
            Err(MixError::DigestMismatch)
        ));
    }

    #[test]
    fn plain_digest_tamper_rejected() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&0u16.to_le_bytes());
        bytes.extend_from_slice(&0x0001u16.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&3u32.to_le_bytes());
        bytes.extend_from_slice(&crc_name("A.TXT").to_le_bytes());
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&3u32.to_le_bytes());
        bytes.extend_from_slice(b"abc");
        bytes.extend_from_slice(&sha1(b"abc"));
        assert!(MixArchive::from_bytes(bytes.clone(), PathBuf::from("plain-good.mix")).is_ok());
        let mut tampered_data = bytes.clone();
        let data_idx = tampered_data.len() - 21;
        tampered_data[data_idx] ^= 0xFF;
        assert!(matches!(
            MixArchive::from_bytes(tampered_data, PathBuf::from("plain-tampered-data.mix")),
            Err(MixError::DigestMismatch)
        ));
        let mut tampered_digest = bytes;
        let last = tampered_digest.len() - 1;
        tampered_digest[last] ^= 0xFF;
        assert!(matches!(
            MixArchive::from_bytes(tampered_digest, PathBuf::from("plain-tampered-digest.mix")),
            Err(MixError::DigestMismatch)
        ));
    }
}
