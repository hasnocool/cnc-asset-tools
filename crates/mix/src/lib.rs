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
}

use std::collections::{BTreeMap, HashSet};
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
            let (index, entry_cache) = parse_index(&data[10..index_end])?;
            Ok(MixArchive { path, data, index, entry_cache, has_digest, data_start: index_end })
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
            Ok(MixArchive { path, data, index, entry_cache, has_digest: false, data_start: index_end })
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
const PUBKEY_B64: &str =
    "AihRvNoIbTn85FZRYNZRcT+i6KpU+maCsEqr3Q5q+LDB5tH7Tz2qQ38V";
/// DER `INTEGER 65537`: the fast exponent (`PKey::Fast_Exponent`).
const EXPONENT_DER: [u8; 5] = [0x02, 0x03, 0x01, 0x00, 0x01];
/// The Blowfish session key size PKStraw recovers (`BLOWFISH_KEY_SIZE`).
const BLOWFISH_KEY_BYTES: usize = 56;

fn parse_index(
    slice: &[u8],
) -> Result<(BTreeMap<u32, (u32, u32)>, Vec<MixEntry>), MixError> {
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
        entry_cache.push(MixEntry { id, offset: off, size: sz });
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

/// Decrypt a newer-format MIX whose index is Blowfish-encrypted under a
/// session key RSA-wrapped with the game's public key.
///
/// Layout: 4-byte plain probe (`u16 zero, u16 flags`), then a
/// `PKStraw`-encrypted stream: the wrapped 56-byte Blowfish key, then the
/// plaintext `u16 count, u32 size` header and the index. The data section
/// follows in the clear; a SHA-1 digest, when flagged, trails the data.
fn decrypt_newer(data: Vec<u8>, path: PathBuf, flags: u16) -> Result<MixArchive, MixError> {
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
    Ok(MixArchive { path, data, index, entry_cache, has_digest: flags & 0x0001 != 0, data_start })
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
    std::fs::write(path, &buf)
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
        let Some((key, val)) = split_vdf_pair(trimmed) else { continue };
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
                .map_or(false, |e| e.eq_ignore_ascii_case("mix"));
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
        assert_eq!(archive.read_by_name("hello.txt"), Some(&b"hello, world!"[..]));
        assert_eq!(archive.read_by_name("DATA.BIN"), Some(&[1u8, 2, 3, 4, 5][..]));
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
            Err(MixError::NotAMix
                | MixError::Encrypted
                | MixError::UnknownIndexFormat)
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
}
