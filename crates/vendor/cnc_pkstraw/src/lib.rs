//! `PKStraw` and `PKey` from `REDALERT/PKSTRAW.CPP` / `PKSTRAW.H` and
//! `REDALERT/PK.CPP` / `PK.H`.
//!
//! The public-key half of the pipe family, and the reason the `pk` closure is
//! nine translation units: `PKStraw` pulls a blowfish key encrypted with the
//! public key through the chain on its first `Get`, hands it to its embedded
//! `BlowStraw` member, and from then on the data flows through blowfish with
//! the public key used once, for the session key only. That is exactly how the
//! original protects the network stream: RSA is far too slow for the payload,
//! so it wraps a fast symmetric key instead.
//!
//! `PKey` is the RSA half: `Encrypt`/`Decrypt` walk the block protocol the
//! `Int`/`BigInt` long-precision engine in `MP.CPP` provides, which is why
//! `mp.cpp` is in the closure too.
//!
//! The closure is nine translation units (`pkstraw.cpp`, `pk.cpp`, `mp.cpp`,
//! `blowfish.cpp`, `sha.cpp`, `rndstraw.cpp`, `random.cpp`, `blwstraw.cpp`,
//! `straw.cpp`), which is why the generated module is by far the largest one:
//! the key machinery is all inside it, and `random.cpp`'s translation unit is
//! the only place `RandomClass::operator()` is defined for the segment.
//!
//! Dispatch note: `Straw::Get` is virtual and the chain links segments through
//! base-class pointers, so `patch_pipe_dispatch.py` gives the base a `Kind`
//! tag and routes calls through `straw_dispatch_Get`.

use std::ffi::c_void;

pub use cnc_support::postfix;

#[allow(
    unused_parens,
    unused_mut,
    unused_unsafe,
    unused_labels,
    unused_variables,
    unused_assignments,
    unused_must_use,
    redundant_semicolons,
    unreachable_code,
    non_upper_case_globals,
    non_snake_case,
    non_camel_case_types,
    dead_code,
    private_interfaces,
    while_true,
    unused_imports,
    unreachable_patterns,
    static_mut_refs,
    path_statements,
    unconditional_recursion,
    repeated_reprs,
    clippy::all
)]
mod generated {
    use crate::postfix::*;
    use cnc_support::libcshim::*;
    include!("generated.rs");
}

/// Which direction the straw crypts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CryptControl {
    Encrypt,
    Decrypt,
}

// ---------------------------------------------------------------------------
// PKey: the RSA half.
// ---------------------------------------------------------------------------

/// A public or private key, and the block cipher that goes with it.
pub struct PKey {
    raw: generated::PKey,
}

impl PKey {
    /// Build a key from its DER-encoded exponent and modulus -- the shape the
    /// original's `PKey(void const * exponent, void const * modulus)` takes,
    /// and the shape a serialized key arrives in.
    pub fn from_der(exponent: &[u8], modulus: &[u8]) -> Self {
        let mut raw = unsafe { std::mem::zeroed() };
        unsafe {
            generated::PKey::construct_1(
                &mut raw,
                exponent.as_ptr().cast(),
                modulus.as_ptr().cast(),
            );
        }
        Self { raw }
    }

    /// `PKey::Plain_Block_Size`: the plaintext block size this key supports.
    pub fn plain_block_size(&self) -> i32 {
        unsafe { generated::PKey::Plain_Block_Size(&self.raw) }
    }

    /// `PKey::Crypt_Block_Size`: the ciphertext block size (one byte larger).
    pub fn crypt_block_size(&self) -> i32 {
        unsafe { generated::PKey::Crypt_Block_Size(&self.raw) }
    }

    /// `PKey::Encrypt`: encrypt `source`, returning the ciphertext. The
    /// ciphertext is padded to a whole block, so it can be longer than the
    /// input.
    pub fn encrypt(&self, source: &[u8]) -> Vec<u8> {
        let mut dest = vec![0_u8; source.len() + self.crypt_block_size() as usize];
        let n = unsafe {
            generated::PKey::Encrypt(
                &self.raw,
                source.as_ptr().cast(),
                source.len() as i32,
                dest.as_mut_ptr().cast(),
            )
        };
        dest.truncate(n.max(0) as usize);
        dest
    }

    /// `PKey::Decrypt`: decrypt `source`, returning the plaintext.
    pub fn decrypt(&self, source: &[u8]) -> Vec<u8> {
        let mut dest = vec![0_u8; source.len() + self.crypt_block_size() as usize];
        let n = unsafe {
            generated::PKey::Decrypt(
                &self.raw,
                source.as_ptr().cast(),
                source.len() as i32,
                dest.as_mut_ptr().cast(),
            )
        };
        dest.truncate(n.max(0) as usize);
        dest
    }
}

// ---------------------------------------------------------------------------
// RandomStraw: the segment the encryption side draws its session key from.
// ---------------------------------------------------------------------------

/// The seed buffer length in bytes (the original's `Random[32]`).
pub const SEED_BUFFER_BYTES: usize = 32;

/// A random-data straw segment. Only used by the encrypting side, which draws
/// the blowfish session key from it.
pub struct RandomStraw {
    raw: generated::RandomStraw,
}

impl RandomStraw {
    /// Create a segment in the cleared state (`RandomStraw()`).
    pub fn new() -> Self {
        let mut raw = unsafe { std::mem::zeroed() };
        unsafe {
            generated::RandomStraw::Reset(&mut raw);
        }
        Self { raw }
    }

    /// `RandomStraw::Reset`: drop the accumulated seed.
    pub fn reset(&mut self) {
        unsafe { generated::RandomStraw::Reset(&mut self.raw) }
    }

    /// `RandomStraw::Seed_Bits_Needed`: how many seed bits are still missing.
    pub fn seed_bits_needed(&self) -> i32 {
        unsafe { generated::RandomStraw::Seed_Bits_Needed(&self.raw) }
    }

    /// `RandomStraw::Seed_Byte`: feed eight seed bits, low bit first.
    pub fn seed_byte(&mut self, byte: u8) {
        unsafe { generated::RandomStraw::Seed_Byte(&mut self.raw, byte as std::ffi::c_char) }
    }

    /// `RandomStraw::Get`: fill `out` with the next random bytes. The segment
    /// never runs out, so this fills the whole slice.
    pub fn get(&mut self, out: &mut [u8]) -> i32 {
        unsafe {
            generated::RandomStraw::Get(&mut self.raw, out.as_mut_ptr().cast(), out.len() as i32)
        }
    }

    /// The shuffled seed buffer, which is what `Get` serves.
    pub fn seed_buffer(&self) -> [u8; SEED_BUFFER_BYTES] {
        // `Random` is an array of 32 `RandomClass` seeds, each an 8-byte
        // buffer in this use; the whole array is the seed buffer.
        unsafe {
            let ptr = generated::RandomStraw::random_access(&self.raw);
            std::ptr::read(ptr.cast())
        }
    }
}

impl Default for RandomStraw {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// PKStraw: the wrapping filter.
// ---------------------------------------------------------------------------

/// A public-key straw segment.
///
/// The `RandomStraw` it is built with must outlive the segment, exactly as the
/// C++ reference member it is lowered from does.
pub struct PKStraw {
    raw: generated::PKStraw,
    _rnd: *mut generated::RandomStraw,
}

impl PKStraw {
    /// Create a segment in the given direction, drawing its session key from
    /// `rnd` (`PKStraw::PKStraw`).
    pub fn new(control: CryptControl, rnd: &mut RandomStraw) -> Self {
        let mut raw = unsafe { std::mem::zeroed() };
        unsafe {
            let value = match control {
                CryptControl::Encrypt => generated::PKStraw_CryptControl_ENCRYPT,
                CryptControl::Decrypt => generated::PKStraw_CryptControl_DECRYPT,
            };
            generated::PKStraw::construct(&mut raw, value, &mut rnd.raw);
        }
        Self {
            raw,
            _rnd: &mut rnd.raw,
        }
    }

    /// Submit the key that wraps the session key (`PKStraw::Key`).
    ///
    /// The segment stores the pointer, exactly as the C++ object does, so the
    /// key must outlive it -- which is what `PKey const * CipherKey` means.
    pub fn key(&mut self, key: &PKey) {
        unsafe { generated::PKStraw::Key(&mut self.raw, &key.raw) }
    }

    /// Drop the submitted key: the segment becomes a pass-through.
    pub fn clear_key(&mut self) {
        unsafe { generated::PKStraw::Key(&mut self.raw, std::ptr::null()) }
    }

    /// Link this segment in front of `next` (`Straw::Get_From`).
    ///
    /// Any segment sharing the `Straw` prefix works, which is what the C++
    /// base-class call does.
    pub fn attach<T>(&mut self, next: &mut T) {
        unsafe {
            let next_straw: *mut generated::Straw = (next as *mut T).cast();
            generated::PKStraw::Get_From_2(&mut self.raw, next_straw);
        }
    }

    /// Same link, on a raw base pointer. Used where the target is only
    /// borrowed: the chain writes through the pointer, and the C++ `Straw *`
    /// the base class takes is a raw pointer for exactly that reason.
    ///
    /// # Safety
    /// `next` must be null or a live segment sharing the `Straw` prefix.
    pub unsafe fn attach_raw(&mut self, next: *mut generated::Straw) {
        unsafe { generated::PKStraw::Get_From_2(&mut self.raw, next) }
    }

    /// Detach this segment from the chain.
    pub fn detach(&mut self) {
        unsafe { generated::PKStraw::Get_From_2(&mut self.raw, std::ptr::null_mut()) }
    }

    /// `PKStraw::Get`: pull `dest.len()` bytes through the chain. The first
    /// `Crypt_Block_Size` bytes are the wrapped session key when a key is set;
    /// everything after them is blowfish-crypted payload.
    pub fn get(&mut self, dest: &mut [u8]) -> i32 {
        unsafe {
            generated::PKStraw::Get_shim(&mut self.raw, dest.as_mut_ptr().cast(), dest.len() as i32)
        }
    }
}

impl Drop for PKStraw {
    fn drop(&mut self) {
        // The C++ destructor deletes the blowfish engine; the translation keeps
        // the raw allocation, so it is released here.
        unsafe {
            generated::PKStraw::destroy_shim(&mut self.raw);
        }
    }
}

// ---------------------------------------------------------------------------
// A source straw.
//
// `Straw::Get` returns 0 when `ChainTo` is null, and this closure contains no
// straw that *supplies* data. Every filter's own behaviour -- including
// PKStraw's key exchange and its blowfish payload -- is therefore unobservable
// without one, so the crate provides it. It is ordinary API, not migrated code:
// a `Straw` whose `Kind` is `Source` and whose `Source` field points at an
// owned buffer, with `straw_dispatch_Get` routing to it like any other segment.
// ---------------------------------------------------------------------------

/// The state a source straw serves from. Shared with the segment through a raw
/// pointer, so it is refcounted: the segment outlives any single borrow.
struct SourceState {
    data: Box<[u8]>,
    offset: usize,
}

/// Dispatch target for `StrawKind::Source`.
///
/// # Safety
/// `p` must point at a live segment whose `Source` is a live `Rc<SourceState>`.
pub(crate) unsafe fn source_get(p: *mut generated::Straw, dest: *mut c_void, len: i32) -> i32 {
    unsafe {
        if (*p).Source.is_null() || len <= 0 {
            return 0;
        }
        let state = &mut *(*p).Source.cast::<SourceState>();
        if state.offset >= state.data.len() {
            return 0;
        }
        let take = std::cmp::min(len as usize, state.data.len() - state.offset);
        std::ptr::copy_nonoverlapping(
            state.data.as_ptr().add(state.offset),
            dest.cast::<u8>(),
            take,
        );
        state.offset += take;
        take as i32
    }
}

/// A straw that serves a fixed buffer, then reports end-of-stream.
///
/// `#[repr(C)]` matters: the segment is handed to the chain as a `*mut Straw`
/// via a prefix cast, so `raw` must be the first field at a known offset.
#[repr(C)]
pub struct SourceStraw {
    pub(crate) raw: generated::Straw,
    state: std::rc::Rc<SourceState>,
}

impl SourceStraw {
    /// Serve `data` once, from the beginning.
    pub fn new(data: Vec<u8>) -> Self {
        let mut raw: generated::Straw = unsafe { std::mem::zeroed() };
        let state = std::rc::Rc::new(SourceState {
            data: data.into(),
            offset: 0,
        });

        // The segment holds the second reference; the struct holds the
        // first, so the state lives exactly as long as the segment chain.
        raw.Source = (std::rc::Rc::into_raw(state.clone()) as *mut SourceState).cast::<c_void>();
        raw.Kind = generated::StrawKind::Source;

        Self { raw, state }
    }

    /// Everything not yet served.
    pub fn remaining(&self) -> usize {
        self.state.data.len() - self.state.offset
    }

    /// Serve the next bytes this source holds (`Straw::Get` through the
    /// dispatch) -- which is how the chain reaches it in the first place.
    pub fn get(&mut self, dest: &mut [u8]) -> i32 {
        unsafe {
            generated::straw_dispatch_Get(
                &mut self.raw as *mut generated::Straw,
                dest.as_mut_ptr().cast(),
                dest.len() as i32,
            )
        }
    }
}

impl Drop for SourceStraw {
    fn drop(&mut self) {
        if !self.raw.Source.is_null() {
            // Release the segment's reference; the struct's own `Rc` keeps the
            // state alive until this drop finishes.
            unsafe {
                std::rc::Rc::decrement_strong_count(self.raw.Source.cast::<SourceState>());
            }
            self.raw.Source = std::ptr::null_mut();
        }
    }
}

// ---------------------------------------------------------------------------
// C ABI boundary for the C++ side of the hybrid build.
// ---------------------------------------------------------------------------

#[no_mangle]
/// # Safety
/// Every pointer argument must be non-null (unless the description above says otherwise), valid for the accesses this function performs, and valid for the duration of the call; lengths and counts must match the pointed-to storage.
pub unsafe extern "C" fn cnc_pkstraw_create_encrypt(rnd: *mut RandomStraw) -> *mut PKStraw {
    match rnd.as_mut() {
        Some(r) => Box::into_raw(Box::new(PKStraw::new(CryptControl::Encrypt, r))),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
/// # Safety
/// Every pointer argument must be non-null (unless the description above says otherwise), valid for the accesses this function performs, and valid for the duration of the call; lengths and counts must match the pointed-to storage.
pub unsafe extern "C" fn cnc_pkstraw_create_decrypt(rnd: *mut RandomStraw) -> *mut PKStraw {
    match rnd.as_mut() {
        Some(r) => Box::into_raw(Box::new(PKStraw::new(CryptControl::Decrypt, r))),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
/// # Safety
/// Every pointer argument must be non-null (unless the description above says otherwise), valid for the accesses this function performs, and valid for the duration of the call; lengths and counts must match the pointed-to storage.
pub unsafe extern "C" fn cnc_pkstraw_destroy(handle: *mut PKStraw) {
    if !handle.is_null() {
        drop(Box::from_raw(handle));
    }
}

/// `PKStraw::Key`.
///
/// # Safety
/// `handle` must be live and `key` a live `PKey`, or null to detach the key.
#[no_mangle]
pub unsafe extern "C" fn cnc_pkstraw_key(handle: *mut PKStraw, key: *mut PKey) {
    if let Some(s) = handle.as_mut() {
        match key.as_ref() {
            Some(k) => s.key(k),
            None => s.clear_key(),
        }
    }
}

/// `PKStraw::Get`.
///
/// # Safety
/// `handle` must be live and `buffer` writable for `slen` bytes.
#[no_mangle]
pub unsafe extern "C" fn cnc_pkstraw_get(
    handle: *mut PKStraw,
    buffer: *mut c_void,
    slen: i32,
) -> i32 {
    match handle.as_mut() {
        Some(s) => {
            let bytes = std::slice::from_raw_parts_mut(buffer.cast::<u8>(), slen as usize);
            s.get(bytes)
        }
        None => 0,
    }
}

/// Create a source straw serving `data` (copied).
///
/// # Safety
/// `data` must be readable for `length` bytes.
#[no_mangle]
pub unsafe extern "C" fn cnc_pkstraw_source_create(
    data: *const c_void,
    length: i32,
) -> *mut SourceStraw {
    let bytes = if data.is_null() || length <= 0 {
        Vec::new()
    } else {
        std::slice::from_raw_parts(data.cast::<u8>(), length as usize).to_vec()
    };
    Box::into_raw(Box::new(SourceStraw::new(bytes)))
}

/// Bytes a source straw has not served yet.
///
/// # Safety
/// `handle` must be a live source straw, or null.
#[no_mangle]
pub unsafe extern "C" fn cnc_pkstraw_source_remaining(handle: *const SourceStraw) -> i32 {
    handle.as_ref().map_or(0, |s| s.remaining() as i32)
}

/// Link a straw in front of a source straw.
///
/// # Safety
/// Both handles must be live.
#[no_mangle]
pub unsafe extern "C" fn cnc_pkstraw_attach_source(handle: *mut PKStraw, source: *mut SourceStraw) {
    if let (Some(s), Some(src)) = (handle.as_mut(), source.as_ref()) {
        // Both segments share the `Straw` prefix, so the link is made on the
        // base -- exactly what `Straw::Get_From` does.
        let src_straw: *mut generated::Straw = (&src.raw as *const generated::Straw).cast_mut();
        unsafe { s.attach_raw(src_straw) };
    }
}

/// Link `this` in front of another straw segment of any type derived from or
/// equal to `Straw` (`Straw::Get_From`). This is what makes a chain of more
/// than one filter possible, so the C++ side can build the same shape it builds
/// natively.
///
/// # Safety
/// Both handles must be live straw segments.
#[no_mangle]
pub unsafe extern "C" fn cnc_pkstraw_attach_segment(handle: *mut PKStraw, other: *mut c_void) {
    if let Some(s) = handle.as_mut() {
        s.attach(&mut *(other.cast::<u8>()));
    }
}

#[no_mangle]
/// # Safety
/// Every pointer argument must be non-null (unless the description above says otherwise), valid for the accesses this function performs, and valid for the duration of the call; lengths and counts must match the pointed-to storage.
pub unsafe extern "C" fn cnc_pkstraw_rnd_create() -> *mut RandomStraw {
    Box::into_raw(Box::new(RandomStraw::new()))
}

#[no_mangle]
/// # Safety
/// Every pointer argument must be non-null (unless the description above says otherwise), valid for the accesses this function performs, and valid for the duration of the call; lengths and counts must match the pointed-to storage.
pub unsafe extern "C" fn cnc_pkstraw_rnd_destroy(handle: *mut RandomStraw) {
    if !handle.is_null() {
        drop(Box::from_raw(handle));
    }
}

/// `RandomStraw::Seed_Byte`.
///
/// # Safety
/// `handle` must be live.
#[no_mangle]
pub unsafe extern "C" fn cnc_pkstraw_rnd_seed_byte(handle: *mut RandomStraw, byte: u8) {
    if let Some(r) = handle.as_mut() {
        r.seed_byte(byte);
    }
}

/// `RandomStraw::Seed_Bits_Needed`.
///
/// # Safety
/// `handle` must be live.
#[no_mangle]
pub unsafe extern "C" fn cnc_pkstraw_rnd_seed_bits_needed(handle: *const RandomStraw) -> i32 {
    handle.as_ref().map_or(0, |r| r.seed_bits_needed())
}

/// Build a key from its DER-encoded exponent and modulus.
///
/// # Safety
/// Both buffers must be readable for their lengths.
#[no_mangle]
pub unsafe extern "C" fn cnc_pkstraw_pkey_create(
    exponent: *const c_void,
    exponent_len: i32,
    modulus: *const c_void,
    modulus_len: i32,
) -> *mut PKey {
    let exp = std::slice::from_raw_parts(exponent.cast::<u8>(), exponent_len as usize);
    let mod_ = std::slice::from_raw_parts(modulus.cast::<u8>(), modulus_len as usize);
    Box::into_raw(Box::new(PKey::from_der(exp, mod_)))
}

#[no_mangle]
/// # Safety
/// Every pointer argument must be non-null (unless the description above says otherwise), valid for the accesses this function performs, and valid for the duration of the call; lengths and counts must match the pointed-to storage.
pub unsafe extern "C" fn cnc_pkstraw_pkey_destroy(handle: *mut PKey) {
    if !handle.is_null() {
        drop(Box::from_raw(handle));
    }
}

/// `PKey::Plain_Block_Size`.
///
/// # Safety
/// `handle` must be live.
#[no_mangle]
pub unsafe extern "C" fn cnc_pkstraw_pkey_plain_block_size(handle: *const PKey) -> i32 {
    handle.as_ref().map_or(0, |k| k.plain_block_size())
}

/// `PKey::Crypt_Block_Size`.
///
/// # Safety
/// `handle` must be live.
#[no_mangle]
pub unsafe extern "C" fn cnc_pkstraw_pkey_crypt_block_size(handle: *const PKey) -> i32 {
    handle.as_ref().map_or(0, |k| k.crypt_block_size())
}

/// `PKey::Encrypt`.
///
/// # Safety
/// `handle` must be live, `source` readable for `slen` bytes and `dest`
/// writable for the ciphertext (`slen` rounded up to the block size).
#[no_mangle]
pub unsafe extern "C" fn cnc_pkstraw_pkey_encrypt(
    handle: *const PKey,
    source: *const c_void,
    slen: i32,
    dest: *mut c_void,
) -> i32 {
    match handle.as_ref() {
        Some(k) => {
            let src = std::slice::from_raw_parts(source.cast::<u8>(), slen as usize);
            let out = k.encrypt(src);
            let n = out.len();
            std::ptr::copy_nonoverlapping(out.as_ptr(), dest.cast::<u8>(), n);
            n as i32
        }
        None => 0,
    }
}

/// `PKey::Decrypt`.
///
/// # Safety
/// `handle` must be live, `source` readable for `slen` bytes and `dest`
/// writable for the plaintext.
#[no_mangle]
pub unsafe extern "C" fn cnc_pkstraw_pkey_decrypt(
    handle: *const PKey,
    source: *const c_void,
    slen: i32,
    dest: *mut c_void,
) -> i32 {
    match handle.as_ref() {
        Some(k) => {
            let src = std::slice::from_raw_parts(source.cast::<u8>(), slen as usize);
            let out = k.decrypt(src);
            let n = out.len();
            std::ptr::copy_nonoverlapping(out.as_ptr(), dest.cast::<u8>(), n);
            n as i32
        }
        None => 0,
    }
}
