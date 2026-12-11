//! `CRCEngine` extracted from `REDALERT/CRC.H` / `REDALERT/CRC.CPP`.
//!
//! The C++ source targets 32-bit Windows, so `long` is 32 bits. The extraction
//! pins it to `int32_t` (`cnc_long`) before cpp2rust runs; otherwise the
//! accumulator and the 4-byte staging union would become 8 bytes on x86_64.
//!
//! Two further fixes are applied to the generated code by
//! `tools/patch_crc_output.py`:
//!
//! * the bulk loop reads 32-bit words from an arbitrary `char *`, so the
//!   translation uses `read_unaligned` instead of a plain dereference;
//! * the accumulator additions use `wrapping_add`, matching 32-bit MSVC
//!   signed overflow instead of Rust's debug-mode panic.
//!
//! See `docs/hybrid-migration.md`.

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

/// Stateful CRC accumulator, mirroring `CRCEngine`.
///
/// The original class calls itself a CRC but is really a rotating additive
/// checksum. The value is kept as `u32` here because callers care about the bit
/// pattern, not signedness.
pub struct CrcEngine {
    raw: generated::CRCEngine,
}

impl CrcEngine {
    /// Create an engine with the given initial accumulator (`CRCEngine(long)`).
    pub fn new(seed: u32) -> Self {
        let mut raw = generated::CRCEngine::default();
        // `default()` already ran the C++ default constructor with 0; run it
        // again with the caller's seed so the translation matches exactly.
        unsafe { generated::CRCEngine::construct(&mut raw, seed as i32) };
        Self { raw }
    }

    /// Submit one byte (`operator()(char)`).
    pub fn update_byte(&mut self, byte: u8) {
        unsafe { generated::CRCEngine::operator_call_3(&mut self.raw, byte as i8) };
    }

    /// Submit a buffer (`operator()(void const *, int)`), returning the current
    /// value just like the C++ function does.
    pub fn update(&mut self, data: &[u8]) -> u32 {
        let value = unsafe {
            generated::CRCEngine::operator_call_4(
                &mut self.raw,
                data.as_ptr().cast(),
                data.len() as i32,
            )
        };
        value as u32
    }

    /// Current value (`operator()()` / `operator long`).
    pub fn value(&self) -> u32 {
        unsafe { generated::CRCEngine::operator_call_2(&self.raw) as u32 }
    }
}

impl Default for CrcEngine {
    fn default() -> Self {
        Self::new(0)
    }
}

// ---------------------------------------------------------------------------
// C ABI boundary for the C++ side of the hybrid build.
// ---------------------------------------------------------------------------

/// Opaque handle passed to C++. C++ only ever sees a pointer to this type.
#[repr(C)]
pub struct CncCrc {
    engine: CrcEngine,
}

/// Create a CRC engine with `seed` as the initial accumulator.
#[no_mangle]
pub extern "C" fn cnc_crc_create(seed: i32) -> *mut CncCrc {
    Box::into_raw(Box::new(CncCrc {
        engine: CrcEngine::new(seed as u32),
    }))
}

/// Destroy an engine created by [`cnc_crc_create`].
///
/// # Safety
/// `handle` must be a pointer returned by [`cnc_crc_create`] that has not
/// already been destroyed.
#[no_mangle]
pub unsafe extern "C" fn cnc_crc_destroy(handle: *mut CncCrc) {
    if !handle.is_null() {
        drop(Box::from_raw(handle));
    }
}

/// Submit one byte.
///
/// # Safety
/// `handle` must be a live pointer from [`cnc_crc_create`].
#[no_mangle]
pub unsafe extern "C" fn cnc_crc_byte(handle: *mut CncCrc, byte: u8) {
    if let Some(crc) = handle.as_mut() {
        crc.engine.update_byte(byte);
    }
}

/// Submit a buffer and return the current value.
///
/// # Safety
/// `handle` must be live, and `data` must point to `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn cnc_crc_buffer(handle: *mut CncCrc, data: *const c_void, len: i32) -> i32 {
    if handle.is_null() || len <= 0 || data.is_null() {
        return handle.as_ref().map_or(0, |crc| crc.engine.value() as i32);
    }
    let bytes = std::slice::from_raw_parts(data.cast::<u8>(), len as usize);
    (*handle).engine.update(bytes) as i32
}

/// Current value.
///
/// # Safety
/// `handle` must be a live pointer from [`cnc_crc_create`], or null.
#[no_mangle]
pub unsafe extern "C" fn cnc_crc_value(handle: *const CncCrc) -> i32 {
    handle.as_ref().map_or(0, |crc| crc.engine.value() as i32)
}

/// One-shot convenience wrapper: CRC of `data` starting from `seed`.
///
/// # Safety
/// `data` must point to `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn cnc_crc_one_shot(seed: i32, data: *const c_void, len: i32) -> i32 {
    let mut engine = CrcEngine::new(seed as u32);
    if data.is_null() || len <= 0 {
        return engine.value() as i32;
    }
    let bytes = std::slice::from_raw_parts(data.cast::<u8>(), len as usize);
    engine.update(bytes) as i32
}
