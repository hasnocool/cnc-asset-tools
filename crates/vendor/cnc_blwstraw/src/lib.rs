//! `BlowStraw` from `REDALERT/BLWSTRAW.CPP` / `BLWSTRAW.H`.
//!
//! A `Straw` filter that encrypts or decrypts the data stream with Blowfish in
//! 8-byte blocks. Until `Key` is called the engine is null and the data passes
//! through unchanged; after that, full blocks are transformed and a trailing
//! partial block is passed through untouched (the original's behaviour).
//!
//! The closure is three translation units (`blwstraw.cpp`, `blowfish.cpp`,
//! `straw.cpp`).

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
    include!("generated.rs");
}

/// Which direction the filter crypts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CryptControl {
    Encrypt,
    Decrypt,
}

/// A Blowfish-crypting straw segment.
pub struct BlowStraw {
    raw: generated::BlowStraw,
}

impl BlowStraw {
    /// Create a segment with no key submitted (pass-through).
    pub fn new(control: CryptControl) -> Self {
        let mut raw = unsafe { std::mem::zeroed() };
        unsafe {
            let value = match control {
                CryptControl::Encrypt => generated::BlowStraw_CryptControl_ENCRYPT,
                CryptControl::Decrypt => generated::BlowStraw_CryptControl_DECRYPT,
            };
            generated::BlowStraw::construct(&mut raw, value);
        }
        Self { raw }
    }

    /// Submit the key that drives the engine (`BlowStraw::Key`).
    pub fn key(&mut self, key: &[u8]) {
        unsafe {
            generated::BlowStraw::key_shim(&mut self.raw, key.as_ptr().cast(), key.len() as i32)
        }
    }

    /// Link this segment in front of `next` (`Straw::Get_From`).
    pub fn get_from(&mut self, next: &mut BlowStraw) {
        unsafe {
            generated::BlowStraw::get_from_shim(&mut self.raw, &mut next.raw);
        }
    }

    /// Detach this segment from the chain.
    pub fn get_off(&mut self) {
        unsafe {
            generated::BlowStraw::get_from_shim(&mut self.raw, std::ptr::null_mut());
        }
    }

    /// Link this segment in front of `source`, which need not be another
    /// `BlowStraw` -- any segment with the `Straw` prefix works, which is what
    /// `Straw::Get_From` does in C++.
    pub fn attach<T>(&mut self, source: &mut T) {
        unsafe {
            let src_straw: *mut generated::Straw =
                (source as *mut T as *mut generated::Straw).cast();
            generated::BlowStraw::get_from_base_shim(
                &mut self.raw as *mut generated::BlowStraw,
                src_straw,
            );
        }
    }

    /// Fetch `slen` bytes through the chain and crypt them. Returns how many
    /// bytes were actually produced.
    pub fn get(&mut self, dest: &mut [u8]) -> i32 {
        unsafe {
            generated::BlowStraw::Get_shim(
                &mut self.raw,
                dest.as_mut_ptr().cast(),
                dest.len() as i32,
            )
        }
    }
}

impl Default for BlowStraw {
    fn default() -> Self {
        Self::new(CryptControl::Encrypt)
    }
}

impl Drop for BlowStraw {
    fn drop(&mut self) {
        // The C++ destructor deletes the engine; the translation keeps the raw
        // allocation, so it is released here.
        unsafe {
            generated::BlowStraw::destroy_shim(&mut self.raw);
        }
    }
}

// ---------------------------------------------------------------------------
// A source straw.
//
// `Straw::Get` returns 0 when `ChainTo` is null, and this closure contains no
// straw that *supplies* data. Every filter's own behaviour -- including
// BlowStraw's crypto -- is therefore unobservable without one, so the crate
// provides it. It is ordinary API, not migrated code: a `Straw` whose `Kind`
// is `Source` and whose `Source` field points at an owned buffer, and
// `straw_dispatch_Get` routes to it like any other segment.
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
pub unsafe extern "C" fn cnc_blwstraw_create_encrypt() -> *mut BlowStraw {
    Box::into_raw(Box::new(BlowStraw::new(CryptControl::Encrypt)))
}

#[no_mangle]
/// # Safety
/// Every pointer argument must be non-null (unless the description above says otherwise), valid for the accesses this function performs, and valid for the duration of the call; lengths and counts must match the pointed-to storage.
pub unsafe extern "C" fn cnc_blwstraw_create_decrypt() -> *mut BlowStraw {
    Box::into_raw(Box::new(BlowStraw::new(CryptControl::Decrypt)))
}

#[no_mangle]
/// # Safety
/// Every pointer argument must be non-null (unless the description above says otherwise), valid for the accesses this function performs, and valid for the duration of the call; lengths and counts must match the pointed-to storage.
pub unsafe extern "C" fn cnc_blwstraw_destroy(handle: *mut BlowStraw) {
    if !handle.is_null() {
        drop(Box::from_raw(handle));
    }
}

/// `BlowStraw::Key`.
///
/// # Safety
/// `handle` must be live and `key` readable for `length` bytes.
#[no_mangle]
pub unsafe extern "C" fn cnc_blwstraw_key(handle: *mut BlowStraw, key: *const c_void, length: i32) {
    if let Some(s) = handle.as_mut() {
        let bytes = std::slice::from_raw_parts(key.cast::<u8>(), length as usize);
        s.key(bytes);
    }
}

/// `BlowStraw::Get`.
///
/// # Safety
/// `handle` must be live and `buffer` writable for `slen` bytes.
#[no_mangle]
pub unsafe extern "C" fn cnc_blwstraw_get(
    handle: *mut BlowStraw,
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
pub unsafe extern "C" fn cnc_blwstraw_source_create(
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
pub unsafe extern "C" fn cnc_blwstraw_source_remaining(handle: *const SourceStraw) -> i32 {
    handle.as_ref().map_or(0, |s| s.remaining() as i32)
}

/// Link a straw in front of a source straw.
///
/// # Safety
/// Both handles must be live.
#[no_mangle]
pub unsafe extern "C" fn cnc_blwstraw_attach_source(
    handle: *mut BlowStraw,
    source: *mut SourceStraw,
) {
    if let (Some(s), Some(src)) = (handle.as_mut(), source.as_ref()) {
        // Both segments share the `Straw` prefix, so the link is made on the
        // base -- exactly what `Straw::Get_From` does.
        let src_straw: *mut generated::Straw = (&src.raw as *const generated::Straw).cast_mut();
        unsafe {
            generated::BlowStraw::get_from_base_shim(
                &mut s.raw as *mut generated::BlowStraw,
                src_straw,
            );
        }
    }
}

/// Link `this` in front of another straw segment of any type derived from or
/// equal to `Straw` (`Straw::Get_From`). This is what makes a chain of more than
/// one filter possible, so the C++ side can build the same shape it builds
/// natively.
///
/// # Safety
/// Both handles must be live straw segments.
#[no_mangle]
pub unsafe extern "C" fn cnc_blwstraw_attach_segment(handle: *mut BlowStraw, other: *mut c_void) {
    if let Some(s) = handle.as_mut() {
        s.attach(&mut *(other.cast::<u8>()));
    }
}
