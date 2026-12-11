//! Minimal replacements for the C library functions cpp2rust emits calls to.
//!
//! Translated modules must stay dependency-free, so instead of linking `libc`
//! the normaliser renames the generated `<fn>_NN()` wrappers to these. Only the
//! small subset the CnC modules need is provided; `cnc_sprintf` supports the
//! conversion specifiers those modules actually use.

use std::ffi::{c_char, c_void, CStr};

/// One argument of a `cnc_sprintf` call.
#[derive(Clone, Copy)]
pub enum CrtArg {
    Signed(i64),
    Unsigned(u64),
    Str(*const c_char),
}

macro_rules! from_int {
    ($($t:ty),*) => {$(
        impl From<$t> for CrtArg {
            fn from(value: $t) -> Self {
                #[allow(clippy::cast_lossless)]
                CrtArg::Signed(value as i64)
            }
        }
    )*};
}
macro_rules! from_uint {
    ($($t:ty),*) => {$(
        impl From<$t> for CrtArg {
            fn from(value: $t) -> Self {
                #[allow(clippy::cast_lossless)]
                CrtArg::Unsigned(value as u64)
            }
        }
    )*};
}
from_int!(i8, i16, i32, i64);
from_uint!(u8, u16, u32, u64, usize);

/// `bsearch`: binary search over `n` elements of `size` bytes, calling the C
/// comparator `cmp`. Returns a pointer to the matching element, or null.
///
/// The original mp.cpp searches a 3511-entry prime table with a comparator
/// function pointer, so the signature has to stay C-callable.
///
/// # Safety
/// `base` must point at `n * size` readable bytes, `cmp` must be a valid
/// comparison function, and `key` must be readable for `size` bytes.
#[no_mangle]
pub unsafe extern "C" fn cnc_bsearch(
    key: *const c_void,
    base: *const c_void,
    n: usize,
    size: usize,
    cmp: Option<unsafe extern "C" fn(*const c_void, *const c_void) -> i32>,
) -> *mut c_void {
    if base.is_null() || n == 0 || size == 0 {
        return std::ptr::null_mut();
    }
    let mut lo = 0usize;
    let mut hi = n;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let element = unsafe { (base as *const u8).add(mid * size) };
        let order = cmp.map_or(0, |f| unsafe { f(key, element as *const c_void) });
        if order == 0 {
            return element as *mut c_void;
        }
        if order < 0 {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    std::ptr::null_mut()
}

/// A comparison's result, as the C library spells it: `-1`, `0` or `1`.
fn c_order(order: std::cmp::Ordering) -> i32 {
    match order {
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => 1,
    }
}

/// `<stdio.h>`'s file calls, which the stub file object emits.
///
/// The pre-pass substitutes the POSIX equivalent of the six file members
/// `FileStraw` uses, and the stub translates to `fopen`/`fclose`/`fseek`/`ftell`/
/// `fread` over a `void *` holding a `FILE *`. Each reaches the C library's own
/// symbol through a `link_name` alias, so the wrapper does not resolve to
/// itself -- the same discipline the other aliases here use.
///
/// # Safety
/// Each call's arguments must match the corresponding C library function's.
// The alias must be the C library's OWN name, never the shim's: this crate
// defines `cnc_fopen` as a `#[no_mangle]` symbol, so a declaration
// `#[link_name = "cnc_fopen"]` binds *itself* and the call recurses until the
// stack overflows -- the same trap `malloc_usable_size` below documents. Each
// entry therefore spells the libc name explicitly.
macro_rules! stdio_shim {
    ($($libc:ident => $name:ident($($arg:ident: $ty:ty),*) -> $ret:ty);* $(;)?) => {$(
        /// # Safety
        /// Arguments must match the corresponding C library function's contract.
        #[no_mangle]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            unsafe {
                unsafe extern "C" {
                    #[link_name = stringify!($libc)]
                    fn libc_alias($($arg: $ty),*) -> $ret;
                }
                libc_alias($($arg),*)
            }
        }
    )*};
}

stdio_shim! {
    fopen => cnc_fopen(path: *const c_char, mode: *const c_char) -> *mut c_void;
    fclose => cnc_fclose(stream: *mut c_void) -> i32;
    fflush => cnc_fflush(stream: *mut c_void) -> i32;
    fseek => cnc_fseek(stream: *mut c_void, offset: i64, whence: i32) -> i32;
    ftell => cnc_ftell(stream: *mut c_void) -> i64;
    fread => cnc_fread(ptr: *mut c_void, size: usize, count: usize, stream: *mut c_void) -> usize;
    fwrite => cnc_fwrite(ptr: *const c_void, size: usize, count: usize, stream: *mut c_void) -> usize;
}

/// `strcmp`, byte comparison the C library's way.
///
/// # Safety
/// Both strings must be NUL-terminated.
#[no_mangle]
pub unsafe extern "C" fn cnc_strcmp(a: *const c_char, b: *const c_char) -> i32 {
    if a.is_null() || b.is_null() {
        // Null sorts before non-null (and both-null counts equal); never claim
        // equality for a null operand — that masked caller bugs as matches.
        return match (a.is_null(), b.is_null()) {
            (true, true) => 0,
            (true, false) => -1,
            _ => 1,
        };
    }
    unsafe {
        let mut i = 0usize;
        loop {
            let ca = *a.add(i);
            let cb = *b.add(i);
            if ca != cb {
                return c_order((ca as u8 as i32).cmp(&(cb as u8 as i32)));
            }
            if ca == 0 {
                return 0;
            }
            i += 1;
        }
    }
}

/// `strncmp`, the bounded spelling.
///
/// # Safety
/// Both strings must be readable for `n` bytes or up to their terminator.
#[no_mangle]
pub unsafe extern "C" fn cnc_strncmp(a: *const c_char, b: *const c_char, n: usize) -> i32 {
    if a.is_null() || b.is_null() {
        // Null sorts before non-null; both-null counts equal. Never claim
        // equality for a null operand (masked caller bugs as matches).
        return match (a.is_null(), b.is_null()) {
            (true, true) => 0,
            (true, false) => -1,
            _ => 1,
        };
    }
    unsafe {
        for i in 0..n {
            let ca = *a.add(i);
            let cb = *b.add(i);
            if ca != cb {
                return c_order((ca as u8 as i32).cmp(&(cb as u8 as i32)));
            }
            if ca == 0 {
                return 0;
            }
        }
    }
    0
}

/// `strcasecmp`, the ASCII case-insensitive spelling.
///
/// # Safety
/// Both strings must be NUL-terminated.
#[no_mangle]
pub unsafe extern "C" fn cnc_strcasecmp(a: *const c_char, b: *const c_char) -> i32 {
    if a.is_null() || b.is_null() {
        // Null sorts before non-null; both-null counts equal. Never claim
        // equality for a null operand (masked caller bugs as matches).
        return match (a.is_null(), b.is_null()) {
            (true, true) => 0,
            (true, false) => -1,
            _ => 1,
        };
    }
    unsafe {
        let mut i = 0usize;
        loop {
            let ca = (*a.add(i) as u8).to_ascii_lowercase();
            let cb = (*b.add(i) as u8).to_ascii_lowercase();
            if ca != cb {
                return c_order((ca as i32).cmp(&(cb as i32)));
            }
            if ca == 0 {
                return 0;
            }
            i += 1;
        }
    }
}

/// `qsort`: order `n` elements of `size` bytes with the C comparator `cmp`.
///
/// `search.h`'s `IndexClass::Sort_Nodes` sorts its node table with a comparator
/// function pointer, so the signature has to stay C-callable. An insertion sort
/// is used rather than libc's, because the comparator is the original's and the
/// order it produces must match -- `qsort` is not a stable sort and the original
/// depends on nothing about ties beyond what the comparator says.
///
/// # Safety
/// `base` must point at `n * size` readable and writable bytes, and `cmp` must
/// be a valid comparison function.
#[no_mangle]
pub unsafe extern "C" fn cnc_qsort(
    base: *mut c_void,
    n: usize,
    size: usize,
    cmp: Option<unsafe extern "C" fn(*const c_void, *const c_void) -> i32>,
) {
    if base.is_null() || n < 2 || size == 0 {
        return;
    }
    let total = match n.checked_mul(size) {
        Some(t) => t,
        None => return,
    };
    let bytes = unsafe { std::slice::from_raw_parts_mut(base.cast::<u8>(), total) };
    // Insertion sort: the tables are small (one entry per section or per field)
    // and the comparator is the original's, so this reproduces the order the
    // original's `qsort` produced for the inputs it was given.
    for i in 1..n {
        let mut j = i;
        while j > 0 {
            let a = unsafe { bytes.as_ptr().add(j * size) };
            let b = unsafe { bytes.as_ptr().add((j - 1) * size) };
            let order = cmp.map_or(0, |f| unsafe { f(a as *const c_void, b as *const c_void) });
            if order >= 0 {
                break;
            }
            for k in 0..size {
                bytes.swap(j * size + k, (j - 1) * size + k);
            }
            j -= 1;
        }
    }
}

/// `strdup`: a C heap copy of a NUL-terminated string.
///
/// The INI reader and `search.h` both hand the result to `free()` later, so the
/// allocation has to be one the C heap made, not a Rust one -- hence `malloc`
/// through the real libc symbol rather than a Rust allocator.
///
/// # Safety
/// `s` must point at a valid NUL-terminated string, or be null.
#[no_mangle]
pub unsafe extern "C" fn cnc_strdup(s: *const c_char) -> *mut c_char {
    if s.is_null() {
        return std::ptr::null_mut();
    }
    let mut len = 0usize;
    unsafe {
        while *s.add(len) != 0 {
            len += 1;
        }
        // The inner block keeps the extern declaration's name from resolving
        // to this wrapper, the same way `malloc_usable_size` does it.
        unsafe extern "C" {
            #[link_name = "malloc"]
            fn malloc_libc(size: usize) -> *mut c_void;
        }
        let out = malloc_libc(len + 1);
        if out.is_null() {
            return std::ptr::null_mut();
        }
        std::ptr::copy_nonoverlapping(s, out as *mut c_char, len);
        *(out as *mut c_char).add(len) = 0;
        out as *mut c_char
    }
}

/// `strcpy`.
/// # Safety
/// `dst` must hold `src` bytes plus a NUL; `src` must be NUL-terminated.
#[no_mangle]
pub unsafe extern "C" fn cnc_strcpy(dest: *mut c_char, src: *const c_char) -> *mut c_char {
    if dest.is_null() || src.is_null() {
        return dest;
    }
    unsafe {
        let mut i = 0usize;
        loop {
            let b = *src.add(i);
            *dest.add(i) = b;
            if b == 0 {
                return dest;
            }
            i += 1;
        }
    }
}

/// `strncat`: appends at most `n` bytes of `src` to `dest`, always terminating.
///
/// The DOS path helpers `mixfilestub.h` spells `_makepath` from -- and the
/// MIX reader's own filename rebuild -- are the only callers.
///
/// # Safety
/// `dest` must have room for its current contents, `n` bytes, and a NUL.
#[no_mangle]
pub unsafe extern "C" fn cnc_strncat(
    dest: *mut c_char,
    src: *const c_char,
    n: usize,
) -> *mut c_char {
    if dest.is_null() {
        return dest;
    }
    unsafe {
        let mut i = 0usize;
        while *dest.add(i) != 0 {
            i += 1;
        }
        if src.is_null() {
            *dest.add(i) = 0;
            return dest;
        }
        let mut copied = 0usize;
        while copied < n {
            let b = *src.add(copied);
            *dest.add(i + copied) = b;
            copied += 1;
            if b == 0 {
                return dest;
            }
        }
        *dest.add(i + copied) = 0;
        dest
    }
}

/// `tolower`.
#[no_mangle]
/// # Safety
/// The caller must uphold the shipped contract this function wraps: any state it relies on must be initialised first, and no concurrent mutable access to shared state may occur during the call.
pub unsafe extern "C" fn cnc_tolower(c: i32) -> i32 {
    if !(0..=255).contains(&c) {
        return c;
    }
    (c as u8).to_ascii_lowercase() as i32
}

/// `malloc_usable_size`, for the index tables and buffers the closures free
/// through it.
///
/// cpp2rust lowers `delete[]` as
/// `Box::from_raw(slice::from_raw_parts_mut(p, malloc_usable_size(p) / n))`, and
/// the size has to be the C heap's usable size for the `Box` to carry the layout
/// the allocation was made with. Several closures (LZWPipe, LZOStraw, SHAPipe,
/// LZWStraw) keep this spelling, so the shim is renamed to `cnc_malloc_usable_size`
/// by the normaliser and binds libc's own symbol through `link_name`.
///
/// The plain libc name must **not** be re-exported from this crate: a
/// `#[no_mangle] fn malloc_usable_size` here wins the symbol resolution against
/// libc's own, so the inner `link_name = "malloc_usable_size"` declaration would
/// bind this wrapper and recurse until the stack overflows. (That is exactly
/// what happened when the name was kept for the pre-existing generated files.)
///
/// # Safety
/// `p` must be a pointer the C heap returned, or null.
#[no_mangle]
pub unsafe extern "C" fn cnc_malloc_usable_size(p: *mut c_void) -> usize {
    if p.is_null() {
        return 0;
    }
    unsafe extern "C" {
        #[link_name = "malloc_usable_size"]
        fn malloc_usable_size_libc(p: *mut c_void) -> usize;
    }
    unsafe { malloc_usable_size_libc(p) }
}

/// `malloc`, the C heap's own.
///
/// The buffered file object and the BMP loader allocate through the C++
/// `new`, and cpp2rust lowers that to `malloc` -- which has to be the C heap's,
/// not the Rust allocator's, because the matching `delete` is.
///
/// # Safety
/// Nothing to uphold; the returned pointer must be freed with `cnc_free`.
#[no_mangle]
pub unsafe extern "C" fn cnc_malloc(size: usize) -> *mut c_void {
    if size == 0 {
        return std::ptr::null_mut();
    }
    unsafe extern "C" {
        #[link_name = "malloc"]
        fn malloc_libc(size: usize) -> *mut c_void;
    }
    unsafe { malloc_libc(size) }
}

/// `free`, the C heap's own.
///
/// The index tables and duplicated strings the INI closure allocates with
/// `malloc` are released with `free`, so the shim has to be the C heap's, not
/// the Rust allocator's.
///
/// # Safety
/// `p` must be a pointer the C heap returned, or null.
#[no_mangle]
pub unsafe extern "C" fn cnc_free(p: *mut c_void) {
    if p.is_null() {
        return;
    }
    unsafe extern "C" {
        #[link_name = "free"]
        fn free_libc(p: *mut c_void);
    }
    unsafe { free_libc(p) }
}

/// `remove`, the C library's own file removal.
///
/// The buffered file object's `Delete` spells `remove(Filename)`, and deleting
/// a file is not something the C++ heap can be talked out of.
///
/// # Safety
/// `path` must be a NUL-terminated path the process may unlink.
#[no_mangle]
pub unsafe extern "C" fn cnc_remove(path: *const c_char) -> i32 {
    unsafe extern "C" {
        #[link_name = "remove"]
        fn remove_libc(path: *const c_char) -> i32;
    }
    unsafe { remove_libc(path) }
}

/// `errno`'s value, as the last failed C library call set it.
///
/// The file object spells `errno` directly, and the failure it tests is the one
/// a C library call just reported, so the reading has to be the C library's
/// thread-local one. `std::io::Error::last_os_error` reads exactly that.
pub fn cnc_errno() -> i32 {
    std::io::Error::last_os_error().raw_os_error().unwrap_or(0)
}

/// `isxdigit`.
#[no_mangle]
pub extern "C" fn cnc_isxdigit(c: i32) -> i32 {
    i32::from(
        u8::try_from(c)
            .map(|b| b.is_ascii_hexdigit())
            .unwrap_or(false),
    )
}

/// `isspace`: space, tab, newline, vertical tab, form feed, carriage return.
#[no_mangle]
pub extern "C" fn cnc_isspace(c: i32) -> i32 {
    // C's `isspace` in the default locale: space, horizontal and vertical tab,
    // newline, form feed, carriage return. `u8::is_ascii_whitespace` is *not*
    // the same set -- it leaves out the vertical tab (0x0B) -- and the INI
    // reader's `strtrim` strips whatever `isspace` says, so the difference is
    // observable: a line whose leading byte is 0x0B keeps that byte in the
    // translated version and loses it in the original.
    i32::from(matches!(
        u8::try_from(c),
        Ok(b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r')
    ))
}

/// `isdigit`.
#[no_mangle]
pub extern "C" fn cnc_isdigit(c: i32) -> i32 {
    i32::from(u8::try_from(c).map(|b| b.is_ascii_digit()).unwrap_or(false))
}

/// `atoi`: parse the leading decimal integer, ignoring leading whitespace.
///
/// # Safety
/// `s` must be a valid NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn cnc_atoi(s: *const c_char) -> i32 {
    if s.is_null() {
        return 0;
    }
    let text = unsafe { CStr::from_ptr(s) }.to_string_lossy();
    let text = text.trim_start();
    let (sign, rest) = match text.strip_prefix('-') {
        Some(r) => (-1i64, r),
        None => (1i64, text.strip_prefix('+').unwrap_or(text)),
    };
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    let value: i64 = digits.parse().unwrap_or(0);
    sign.wrapping_mul(value) as i32
}

/// `strlen`.
///
/// # Safety
/// `s` must be a valid NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn cnc_strlen(s: *const c_char) -> usize {
    if s.is_null() {
        return 0;
    }
    unsafe { CStr::from_ptr(s) }.to_bytes().len()
}

/// `strchr`: first occurrence of `c` in `s`, or null.
///
/// # Safety
/// `s` must be a valid NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn cnc_strchr(s: *const c_char, c: i32) -> *mut c_char {
    if s.is_null() {
        return std::ptr::null_mut();
    }
    let needle = c as u8;
    unsafe {
        let mut i = 0usize;
        loop {
            let byte = *s.add(i);
            if byte as u8 == needle {
                return s.add(i) as *mut c_char;
            }
            if byte == 0 {
                return std::ptr::null_mut();
            }
            i += 1;
        }
    }
}

/// `strncpy`: copy at most `n` bytes, NUL-padding the remainder.
///
/// # Safety
/// `src` must be readable for `n` bytes or up to its NUL, and `dst` writable for
/// `n` bytes.
#[no_mangle]
pub unsafe extern "C" fn cnc_strncpy(
    dst: *mut c_char,
    src: *const c_char,
    n: usize,
) -> *mut c_char {
    if dst.is_null() || src.is_null() || n == 0 {
        return dst;
    }
    unsafe {
        for i in 0..n {
            let byte = *src.add(i);
            if byte == 0 {
                for j in i..n {
                    *dst.add(j) = 0;
                }
                break;
            }
            *dst.add(i) = byte;
        }
    }
    dst
}

/// Minimal `sprintf` supporting `%`, `%u`, `%d`, `%i`, `%x`, `%X`, `%c`, `%s`,
/// `%02u`-style zero-padded widths and `%%`. Returns the number of bytes written
/// excluding the NUL.
///
/// # Safety
/// `dst` must be writable for the formatted length plus one, and `fmt` must be a
/// valid NUL-terminated format string.
#[allow(improper_ctypes_definitions)]
#[no_mangle]
pub unsafe extern "C" fn cnc_sprintf(
    dst: *mut c_char,
    fmt: *const c_char,
    args: Box<[CrtArg]>,
) -> i32 {
    if dst.is_null() || fmt.is_null() {
        return -1;
    }
    let format = unsafe { CStr::from_ptr(fmt) }
        .to_string_lossy()
        .into_owned();
    let mut out = String::new();
    let mut used = 0usize;
    let mut chars = format.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '%' {
            out.push(ch);
            continue;
        }
        // Copy the flags and width verbatim.
        let mut spec = String::from("%");
        while let Some(&next) = chars.peek() {
            if next.is_ascii_digit() || next == '-' || next == '+' || next == '.' {
                spec.push(next);
                chars.next();
            } else {
                break;
            }
        }
        let conversion = match chars.next() {
            Some(c) => c,
            None => break,
        };
        let arg = args.get(used).copied();
        used += 1;
        match conversion {
            '%' => out.push('%'),
            'd' | 'i' => match arg {
                Some(CrtArg::Signed(v)) => out.push_str(&apply_spec(
                    &spec,
                    apply_precision(&spec, format!("{v}")),
                    false,
                )),
                Some(other) => out.push_str(&render(other, spec, 'd')),
                None => out.push('0'),
            },
            'u' => match arg {
                Some(CrtArg::Unsigned(v)) => out.push_str(&apply_spec(
                    &spec,
                    apply_precision(&spec, format!("{v}")),
                    false,
                )),
                Some(CrtArg::Signed(v)) => out.push_str(&apply_spec(
                    &spec,
                    apply_precision(&spec, format!("{}", v as u64)),
                    false,
                )),
                Some(other) => out.push_str(&render(other, spec, 'u')),
                None => out.push('0'),
            },
            'x' | 'X' => match arg {
                Some(CrtArg::Unsigned(v)) => {
                    let text = apply_precision(&spec, format!("{:x}", v));
                    out.push_str(&apply_spec(&spec, text, conversion == 'X'))
                }
                Some(CrtArg::Signed(v)) => {
                    let text = apply_precision(&spec, format!("{:x}", v as u64));
                    out.push_str(&apply_spec(&spec, text, conversion == 'X'))
                }
                _ => out.push('0'),
            },
            'c' => match arg {
                Some(CrtArg::Signed(v)) => out.push((v as u8) as char),
                _ => out.push('\0'),
            },
            's' => match arg {
                Some(CrtArg::Str(ptr)) if !ptr.is_null() => {
                    let text = unsafe { CStr::from_ptr(ptr) }
                        .to_string_lossy()
                        .into_owned();
                    let text = truncate_precision(&spec, text);
                    out.push_str(&apply_spec(&spec, text, false))
                }
                _ => out.push_str("(null)"),
            },
            other => out.push(other),
        }
    }
    let bytes = out.as_bytes();
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr().cast(), dst, bytes.len());
        *dst.add(bytes.len()) = 0;
    }
    bytes.len() as i32
}

fn render(arg: CrtArg, spec: String, conversion: char) -> String {
    match arg {
        CrtArg::Signed(v) => match conversion {
            'u' => format!("{spec}{}", v as u64),
            'x' => {
                let text = format!("{:x}", v as u64);
                apply_spec(&spec, text, false)
            }
            _ => format!("{spec}{v}"),
        },
        CrtArg::Unsigned(v) => format!("{spec}{v}"),
        CrtArg::Str(ptr) if !ptr.is_null() => {
            let text = unsafe { CStr::from_ptr(ptr) }
                .to_string_lossy()
                .into_owned();
            let text = truncate_precision(&spec, text);
            apply_spec(&spec, text, false)
        }
        CrtArg::Str(_) => "(null)".to_string(),
    }
}

fn truncate_precision(spec: &str, text: String) -> String {
    if let Some(dot) = spec.find('.') {
        let digits: String = spec[dot + 1..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        if let Ok(precision) = digits.parse::<usize>() {
            return text.chars().take(precision).collect();
        }
    }
    text
}

/// Integer precision (`.N` in `%d`/`%u`/`%x`): the minimum digit count,
/// zero-padded after any sign (`%.2d` of 1 is `01`). `%.0d` of 0 is empty.
/// `%s` precision is a maximum length instead (see `truncate_precision`).
fn apply_precision(spec: &str, text: String) -> String {
    let Some(dot) = spec.find('.') else {
        return text;
    };
    let digits: String = spec[dot + 1..]
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    let Ok(precision) = digits.parse::<usize>() else {
        return text;
    };
    let (sign, body) = match text.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", text.as_str()),
    };
    if precision == 0 && body == "0" {
        return String::new();
    }
    if precision <= body.len() {
        text
    } else {
        format!("{}{}{}", sign, "0".repeat(precision - body.len()), body)
    }
}

fn apply_spec<S: std::fmt::Display>(spec: &str, text: S, upper: bool) -> String {
    let text = text.to_string();
    // Precision (`.N`) is a maximum length for `%s`, not field width.
    // Width and flags come only from before the `.`, so `%.4s` applied
    // to a shorter string (e.g. "V01") does not pad it to 4 chars.
    let width_part = spec.split('.').next().unwrap_or(spec);
    let flags: String = width_part
        .chars()
        .filter(|c| *c == '0' || *c == '-')
        .collect();
    let width: String = width_part.chars().filter(|c| c.is_ascii_digit()).collect();
    let text = if upper { text.to_uppercase() } else { text };
    match (flags.contains('0'), flags.contains('-')) {
        (true, false) => {
            let w: usize = width.parse().unwrap_or(0).min(4096);
            if w > text.len() {
                format!("{}{}", "0".repeat(w - text.len()), text)
            } else {
                text
            }
        }
        (false, true) => {
            let w: usize = width.parse().unwrap_or(0).min(4096);
            if w > text.len() {
                format!("{}{}", text, " ".repeat(w - text.len()))
            } else {
                text
            }
        }
        (false, false) => {
            let w: usize = width.parse().unwrap_or(0).min(4096);
            if w > text.len() {
                format!("{}{}", " ".repeat(w - text.len()), text)
            } else {
                text
            }
        }
        _ => text,
    }
}
