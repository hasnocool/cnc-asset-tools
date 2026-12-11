//! `PaletteClass` from `REDALERT/PALETTEC.CPP` / `PALETTEC.H`, together with the
//! `RGBClass::Set` and `HSVClass::Set` methods that depend on it.
//!
//! `RGBClass::Set(color)` writes the colour into `CurrentPalette[color]`, and
//! `HSVClass::Set` is that through an `RGBClass` conversion. Both were dropped
//! when `cnc_rgb` and `cnc_hsv` were migrated, because `PaletteClass` was not
//! part of those closures. This module supplies it.
//!
//! The closure is two translation units (`palettec.cpp`, `rgb.cpp`), and it
//! needs no part of `function.h`: `PaletteClass` is inheritance-free -- an
//! `RGBClass[256]` with inline indexing and a handful of adjusting routines.
//! That is why it was reachable when the rest of the OO core was not.
//!
//! One method is deliberately absent: `PaletteClass::Set(time, callback)`, which
//! fades through the game's timer and pushes the result through DirectDraw.
//! Both live in the `function.h` core. It is removed at the source level with
//! the reason recorded there, and the wrapper's `set()` documents the gap rather
//! than returning a wrong answer.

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

    // The generated fields are private to this module, so the C ABI builds a
    // colour through this constructor rather than reaching in.
    impl RGBClass {
        pub fn from_gun(red: u8, green: u8, blue: u8) -> Self {
            Self {
                Red: red,
                Green: green,
                Blue: blue,
            }
        }
    }
}

/// How many colour indices a palette holds.
pub const COLOR_COUNT: usize = 256;

/// An RGB colour in the machine-dependent 0..63 gun scale.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct Rgb {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

impl Rgb {
    /// The colour's 8-bit red component.
    pub fn red_component(&self) -> i32 {
        ((self.red as i32) << 2) | ((self.red as i32) >> 6)
    }

    /// The colour's 8-bit green component.
    pub fn green_component(&self) -> i32 {
        ((self.green as i32) << 2) | ((self.green as i32) >> 6)
    }

    /// The colour's 8-bit blue component.
    pub fn blue_component(&self) -> i32 {
        ((self.blue as i32) << 2) | ((self.blue as i32) >> 6)
    }

    /// `RGBClass::Set`: registers this colour at `index` in the current palette.
    ///
    /// `Rgb` is `#[repr(C)]` with the same three fields in the same order as
    /// the generated `RGBClass`, so the cast is a layout-preserving one.
    pub fn set(&self, index: usize) {
        unsafe {
            generated::RGBClass::Set(
                (self as *const Rgb).cast::<generated::RGBClass>(),
                index as i32,
            );
        }
    }

    /// A view of this colour as the generated type, for the C ABI and internal
    /// use.
    pub(crate) fn as_raw(&self) -> &generated::RGBClass {
        unsafe { &*(self as *const Rgb).cast::<generated::RGBClass>() }
    }

    /// Read a generated colour back into a safe one.
    pub(crate) unsafe fn from_raw(raw: &generated::RGBClass) -> Self {
        *(raw as *const generated::RGBClass).cast::<Rgb>()
    }
}

/// 256 palette entries, indexable modulo the count as the original's
/// `operator[]` does.
pub struct Palette {
    raw: generated::PaletteClass,
}

impl Palette {
    /// An all-black palette, which is what the original's
    /// `PaletteClass(const RGBClass &)` produces from black.
    pub fn new() -> Self {
        Self::filled(&Rgb {
            red: 0,
            green: 0,
            blue: 0,
        })
    }

    /// A palette whose every entry is `rgb`, from
    /// `PaletteClass::PaletteClass(RGBClass const &)`.
    pub fn filled(rgb: &Rgb) -> Self {
        let mut raw = unsafe { std::mem::zeroed() };
        unsafe {
            generated::PaletteClass::construct_1(
                &mut raw,
                rgb.as_raw() as *const generated::RGBClass,
            );
        }
        Self { raw }
    }

    /// The entry at `index`, wrapping as the original does.
    pub fn get(&self, index: usize) -> Rgb {
        unsafe {
            Rgb::from_raw(&*generated::PaletteClass::operator_index_4(
                &self.raw,
                index as u32,
            ))
        }
    }

    /// A mutable reference to the entry at `index`, wrapping as the original
    /// does.
    pub fn get_mut(&mut self, index: usize) -> &mut Rgb {
        unsafe {
            &mut *(generated::PaletteClass::operator_index_3(&mut self.raw, index as u32)
                as *mut Rgb)
        }
    }

    /// `PaletteClass::Adjust(ratio)`: fade every entry toward black.
    pub fn adjust(&mut self, ratio: i32) {
        unsafe { generated::PaletteClass::Adjust_10(&mut self.raw, ratio) }
    }

    /// `PaletteClass::Adjust(ratio, palette)`: fade toward another palette.
    pub fn adjust_toward(&mut self, ratio: i32, other: &Palette) {
        unsafe { generated::PaletteClass::Adjust_11(&mut self.raw, ratio, &other.raw) }
    }

    /// `PaletteClass::Partial_Adjust(ratio, lut)`: fade only the entries the
    /// lookup table selects.
    pub fn partial_adjust(&mut self, ratio: i32, lut: &[u8; COLOR_COUNT]) {
        unsafe {
            generated::PaletteClass::Partial_Adjust_12(
                &mut self.raw,
                ratio,
                lut.as_ptr() as *mut std::ffi::c_char,
            )
        }
    }

    /// `PaletteClass::Partial_Adjust(ratio, palette, lut)`.
    pub fn partial_adjust_toward(&mut self, ratio: i32, other: &Palette, lut: &[u8; COLOR_COUNT]) {
        unsafe {
            generated::PaletteClass::Partial_Adjust_13(
                &mut self.raw,
                ratio,
                &other.raw,
                lut.as_ptr() as *mut std::ffi::c_char,
            )
        }
    }

    /// `PaletteClass::Closest_Color(rgb)`: the index of the nearest entry.
    pub fn closest_color(&self, rgb: &Rgb) -> i32 {
        unsafe {
            generated::PaletteClass::Closest_Color(
                &self.raw,
                rgb.as_raw() as *const generated::RGBClass,
            )
        }
    }

    /// `PaletteClass::Get_Data()`: the raw palette bytes.
    pub fn data(&self) -> &[u8] {
        unsafe {
            std::slice::from_raw_parts(
                generated::PaletteClass::Get_Data_8(&self.raw) as *const u8,
                COLOR_COUNT * std::mem::size_of::<Rgb>(),
            )
        }
    }

    /// `PaletteClass::operator==`.
    pub fn equals(&self, other: &Palette) -> bool {
        unsafe { generated::PaletteClass::operator_eq(&self.raw, &other.raw) != 0 }
    }

    /// `PaletteClass::operator!=`.
    pub fn differs(&self, other: &Palette) -> bool {
        unsafe { generated::PaletteClass::operator_ne(&self.raw, &other.raw) != 0 }
    }

    /// `RGBClass::Set`: registers `rgb` at `index` in this palette.
    ///
    /// This is the operation that was missing when `cnc_rgb` was migrated, and
    /// it is why this crate exists.
    pub fn set_entry(&mut self, index: usize, rgb: &Rgb) {
        *self.get_mut(index) = *rgb;
    }
}

impl Default for Palette {
    fn default() -> Self {
        Self::new()
    }
}

impl PartialEq for Palette {
    fn eq(&self, other: &Self) -> bool {
        self.equals(other)
    }
}

impl Drop for Palette {
    fn drop(&mut self) {
        // `PaletteClass` owns nothing: `Palette` is a fixed array of `RGBClass`.
        // The generated `Default` uses `zeroed`, so there is nothing to release.
    }
}

// ---------------------------------------------------------------------------
// The current palette.
//
// In the original this is `PaletteClass::CurrentPalette`, a reference to a
// `PaletteClass` whose storage is the `CurrentPalette[]` byte array declared in
// `pal.asm` and provided by the caller. The Rust crate owns that storage, so
// the reference becomes a process-global.
// ---------------------------------------------------------------------------

use std::sync::OnceLock;

static CURRENT: OnceLock<std::sync::Mutex<Palette>> = OnceLock::new();

fn current() -> &'static std::sync::Mutex<Palette> {
    CURRENT.get_or_init(|| std::sync::Mutex::new(Palette::new()))
}

/// `PaletteClass::CurrentPalette`.
pub fn current_palette() -> std::sync::MutexGuard<'static, Palette> {
    current().lock().unwrap_or_else(|e| e.into_inner())
}

/// `RGBClass::Set(color)` against the current palette.
pub fn set_palette_entry(index: usize, rgb: &Rgb) {
    let mut palette = current_palette();
    palette.set_entry(index, rgb);
}

/// `RGBClass::Set` for the sibling crates (`cnc_rgb`, `cnc_hsv`): registers the
/// colour given as its three gun values at `index` in the current palette.
///
/// The original writes through `PaletteClass::CurrentPalette`, the byte array
/// declared in `pal.asm`; this crate owns that storage now, so the write funnels
/// through here.
pub fn set_index(index: i32, red: u8, green: u8, blue: u8) {
    let rgb = Rgb { red, green, blue };
    set_palette_entry(index as usize, &rgb);
}

/// The entry at `index` in the current palette.
pub fn current_palette_entry(index: usize) -> Rgb {
    current_palette().get(index)
}

/// `RGBClass::Set(color)` against the current palette.
///
/// This is the entry point the generated `RGBClass::Set` calls: it registers the
/// colour pointed at by `this` at index `color` in the current palette.
pub(crate) unsafe fn palette_set_entry(color: i32, this: *const generated::RGBClass) {
    let rgb = Rgb::from_raw(&*this);
    set_palette_entry(color as usize, &rgb);
}

// ---------------------------------------------------------------------------
// C ABI boundary for the C++ side of the hybrid build.
// ---------------------------------------------------------------------------

/// Create a palette.
#[no_mangle]
/// # Safety
/// Every pointer argument must be non-null (unless the description above says otherwise), valid for the accesses this function performs, and valid for the duration of the call; lengths and counts must match the pointed-to storage.
pub unsafe extern "C" fn cnc_palette_create() -> *mut Palette {
    Box::into_raw(Box::new(Palette::new()))
}

/// Create a palette filled with one colour (`PaletteClass(RGBClass const &)`).
#[no_mangle]
/// # Safety
/// Every pointer argument must be non-null (unless the description above says otherwise), valid for the accesses this function performs, and valid for the duration of the call; lengths and counts must match the pointed-to storage.
pub unsafe extern "C" fn cnc_palette_create_from(red: u8, green: u8, blue: u8) -> *mut Palette {
    Box::into_raw(Box::new(Palette::filled(&Rgb { red, green, blue })))
}

/// Destroy a palette.
///
/// # Safety
/// `handle` must be a live palette, or null.
#[no_mangle]
pub unsafe extern "C" fn cnc_palette_destroy(handle: *mut Palette) {
    if !handle.is_null() {
        drop(Box::from_raw(handle));
    }
}

/// `PaletteClass::operator[]` (mutable).
///
/// # Safety
/// `handle` must be a live palette.
#[no_mangle]
pub unsafe extern "C" fn cnc_palette_entry(handle: *mut Palette, index: u32) -> *mut Rgb {
    match handle.as_mut() {
        Some(p) => p.get_mut(index as usize) as *mut Rgb,
        None => std::ptr::null_mut(),
    }
}

/// `RGBClass::Set`: registers the colour at `index` in the current palette.
///
/// # Safety
/// `handle` must be a live palette.
#[no_mangle]
pub unsafe extern "C" fn cnc_palette_rgb_set(index: i32, red: u8, green: u8, blue: u8) {
    let value = generated::RGBClass::from_gun(red, green, blue);
    generated::RGBClass::Set(&value, index);
}

/// `PaletteClass::Closest_Color`.
///
/// # Safety
/// `handle` must be a live palette.
#[no_mangle]
pub unsafe extern "C" fn cnc_palette_closest_color(
    handle: *const Palette,
    red: u8,
    green: u8,
    blue: u8,
) -> i32 {
    match handle.as_ref() {
        Some(p) => p.closest_color(&Rgb { red, green, blue }),
        None => -1,
    }
}

/// `PaletteClass::Adjust(ratio)`.
///
/// # Safety
/// `handle` must be a live palette.
#[no_mangle]
pub unsafe extern "C" fn cnc_palette_adjust(handle: *mut Palette, ratio: i32) {
    if let Some(p) = handle.as_mut() {
        p.adjust(ratio);
    }
}

/// `PaletteClass::Adjust(ratio, other)`.
///
/// # Safety
/// Both handles must be live palettes.
#[no_mangle]
pub unsafe extern "C" fn cnc_palette_adjust_toward(
    handle: *mut Palette,
    other: *const Palette,
    ratio: i32,
) {
    if let (Some(p), Some(o)) = (handle.as_mut(), other.as_ref()) {
        p.adjust_toward(ratio, o);
    }
}

/// `PaletteClass::Partial_Adjust(ratio, lut)`.
///
/// # Safety
/// `handle` must be a live palette and `lut` readable for 256 bytes.
#[no_mangle]
pub unsafe extern "C" fn cnc_palette_partial_adjust(
    handle: *mut Palette,
    ratio: i32,
    lut: *const u8,
) {
    let p = match handle.as_mut() {
        Some(p) => p,
        None => return,
    };
    let mut table = [0u8; COLOR_COUNT];
    std::ptr::copy_nonoverlapping(lut, table.as_mut_ptr(), COLOR_COUNT);
    p.partial_adjust(ratio, &table);
}

/// Write one entry directly (`((RGBClass &)CurrentPalette[i]) = rgb` without
/// the `Raw_*` calls). The harness seeds palettes through this.
///
/// # Safety
/// `handle` must be a live palette.
#[no_mangle]
pub unsafe extern "C" fn cnc_palette_write_entry(
    handle: *mut Palette,
    index: i32,
    red: u8,
    green: u8,
    blue: u8,
) {
    if let Some(p) = handle.as_mut() {
        p.set_entry(index as u32 as usize, &Rgb { red, green, blue });
    }
}

/// How many bytes a palette's `Get_Data` returns.
#[no_mangle]
/// # Safety
/// The caller must uphold the shipped contract this function wraps: any state it relies on must be initialised first, and no concurrent mutable access to shared state may occur during the call.
pub unsafe extern "C" fn cnc_palette_data_len() -> i32 {
    (COLOR_COUNT * std::mem::size_of::<Rgb>()) as i32
}

/// `PaletteClass::Get_Data`: copy the raw palette bytes into `out`.
///
/// # Safety
/// `handle` must be a live palette and `out` writable for `cnc_palette_data_len`
/// bytes.
#[no_mangle]
pub unsafe extern "C" fn cnc_palette_get_data(handle: *const Palette, out: *mut c_void) -> i32 {
    match handle.as_ref() {
        Some(p) => {
            let data = p.data();
            std::ptr::copy_nonoverlapping(data.as_ptr(), out.cast::<u8>(), data.len());
            data.len() as i32
        }
        None => 0,
    }
}

/// Register a colour at `index` in the current palette (`RGBClass::Set`).
///
/// # Safety
/// `rgb` must point at three bytes.
#[no_mangle]
pub unsafe extern "C" fn cnc_palette_set_current(index: u32, red: u8, green: u8, blue: u8) {
    set_palette_entry(index as usize, &Rgb { red, green, blue });
}

/// Read the entry at `index` in the current palette.
///
/// # Safety
/// `out` must be writable for three bytes.
#[no_mangle]
pub unsafe extern "C" fn cnc_palette_get_current(index: u32, out: *mut c_void) -> i32 {
    let rgb = current_palette_entry(index as usize);
    let bytes = [rgb.red, rgb.green, rgb.blue];
    std::ptr::copy_nonoverlapping(bytes.as_ptr(), out.cast::<u8>(), 3);
    3
}
