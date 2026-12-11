//! Runtime helpers shared by the cpp2rust-translated CnC modules.
//!
//! cpp2rust lowers `x++` / `x--` to `postfix_inc()` / `postfix_dec()` calls (and
//! `--x` / `++x` to the prefix forms) so the old value can be returned. These
//! traits provide that for the scalar and pointer types the translated modules
//! use.
//!
//! `libcshim` provides the handful of C library functions translated modules
//! call into, without taking a dependency on the `libc` crate.
//!
//! `goto_block` is the macro cpp2rust uses to lower C's `goto`/labels; it
//! expands to its argument, which is already valid Rust.
//! # SyncCell contract (generated code)
//!
//! Generated crates model C++ globals with `SyncCell<T>` and hand out
//! `&'static mut T` via raw-pointer casts. This is sound **only** under a
//! single-threaded-access assumption: no concurrent reads/writes of the same
//! global from multiple threads. The original C++ is single-threaded game
//! logic; ports must preserve that (no parallel harness threads touching the
//! same globals), or replace the escape with interior mutability.

pub mod libcshim;

/// `goto!('label)` lowering for cpp2rust's `goto_block!` output.
///
/// cpp2rust rewrites C `goto` as `goto!('label)` where the label is a block label
/// declared inside the surrounding `goto_block!`. Rust has no forward `goto`, so
/// the label is modelled as a `loop` that `continue`s: the block body is entered
/// as one iteration and `goto!` restarts it. This is only sound for the
/// forward-jump shapes cpp2rust emits, where the target does not depend on state
/// set after the jump -- exactly the "skip to common cleanup" shape.
#[macro_export]
macro_rules! goto {
    ($label:lifetime) => {
        continue $label
    };
}

/// `break_to!` is not used; kept for documentation of the approach.
#[macro_export]
macro_rules! break_to {
    ($label:lifetime, $value:expr) => {
        break $label $value
    };
}

/// Identity expansion for cpp2rust's `goto_block!` macro: the argument is a
/// sequence of labelled blocks, which is valid Rust as written.
#[macro_export]
macro_rules! goto_block {
    ($($t:tt)*) => {
        $($t)*
    };
}

/// `goto!('label)` where the label is a `goto_block!` label.
///
/// The labels are block labels, and cpp2rust emits forward jumps. Rust has no
pub mod postfix {
    /// `cast_const` on a pointer that is already `*const`.
    ///
    /// cpp2rust spells a const-qualified rvalue `p.cast_const()` whichever way
    /// the pointer is qualified, and `*mut T::cast_const` is the only inherent
    /// method. On a `*const T` it means "no-op", which is exactly what this
    /// says; the inherent method still wins for `*mut`, so the two never
    /// conflict.
    pub trait CastConst {
        /// The pointer, unchanged.
        type Output;
        fn cast_const(&self) -> Self::Output;
    }

    impl<T> CastConst for *const T {
        type Output = *const T;
        #[inline]
        fn cast_const(&self) -> *const T {
            *self
        }
    }

    pub trait PostfixInc {
        type Output;
        fn postfix_inc(&mut self) -> Self::Output;
    }

    pub trait PostfixDec {
        type Output;
        fn postfix_dec(&mut self) -> Self::Output;
    }

    /// `--x` / `++x`: the new value, which is what the prefix form returns.
    pub trait PrefixDec {
        type Output;
        fn prefix_dec(&mut self) -> Self::Output;
    }

    pub trait PrefixInc {
        type Output;
        fn prefix_inc(&mut self) -> Self::Output;
    }

    macro_rules! prefix_int {
        ($($t:ty),*) => {$(
            impl PrefixInc for $t {
                type Output = $t;
                #[inline]
                fn prefix_inc(&mut self) -> $t {
                    *self = self.wrapping_add(1);
                    *self
                }
            }
            impl PrefixDec for $t {
                type Output = $t;
                #[inline]
                fn prefix_dec(&mut self) -> $t {
                    *self = self.wrapping_sub(1);
                    *self
                }
            }
        )*};
    }
    prefix_int!(i8, u8, i16, u16, i32, u32, i64, u64, isize, usize);

    impl<T> PrefixInc for *const T {
        type Output = *const T;
        #[inline]
        fn prefix_inc(&mut self) -> *const T {
            let next = unsafe { self.add(1) };
            *self = next;
            next
        }
    }
    impl<T> PrefixInc for *mut T {
        type Output = *mut T;
        #[inline]
        fn prefix_inc(&mut self) -> *mut T {
            let next = unsafe { self.add(1) };
            *self = next;
            next
        }
    }
    impl<T> PrefixDec for *const T {
        type Output = *const T;
        #[inline]
        fn prefix_dec(&mut self) -> *const T {
            let next = unsafe { self.sub(1) };
            *self = next;
            next
        }
    }

    /// `*--x` / `*++x`, whichever kind of `x` is.
    ///
    /// cpp2rust emits `*(*x.prefix_dec())` for both `*--ptr` (where the prefix
    /// helper returns the new *pointer*) and `*--value` (where it returns the new
    /// *value*), so the normaliser cannot decide from the syntax whether the
    /// outer dereference belongs. This trait does: it dereferences for pointers
    /// and passes the value through for scalars.
    pub trait PrefixDeref {
        type Out;
        fn prefix_dec_deref(&mut self) -> Self::Out;
        fn prefix_inc_deref(&mut self) -> Self::Out;
    }

    impl<T: Copy> PrefixDeref for *const T {
        type Out = T;
        #[inline]
        fn prefix_dec_deref(&mut self) -> T {
            unsafe { *self.prefix_dec() }
        }
        #[inline]
        fn prefix_inc_deref(&mut self) -> T {
            unsafe { *self.prefix_inc() }
        }
    }
    impl<T: Copy> PrefixDeref for *mut T {
        type Out = T;
        #[inline]
        fn prefix_dec_deref(&mut self) -> T {
            unsafe { *self.prefix_dec() }
        }
        #[inline]
        fn prefix_inc_deref(&mut self) -> T {
            unsafe { *self.prefix_inc() }
        }
    }

    macro_rules! prefix_deref_scalar {
        ($($t:ty),*) => {$(
            impl PrefixDeref for $t {
                type Out = $t;
                #[inline]
                fn prefix_dec_deref(&mut self) -> $t {
                    self.prefix_dec()
                }
                #[inline]
                fn prefix_inc_deref(&mut self) -> $t {
                    self.prefix_inc()
                }
            }
        )*};
    }
    prefix_deref_scalar!(i8, u8, i16, u16, i32, u32, i64, u64, isize, usize);

    impl<T> PrefixDec for *mut T {
        type Output = *mut T;
        #[inline]
        fn prefix_dec(&mut self) -> *mut T {
            let next = unsafe { self.sub(1) };
            *self = next;
            next
        }
    }

    macro_rules! postfix_int {
        ($($t:ty),*) => {$(
            impl PostfixInc for $t {
                type Output = $t;
                #[inline]
                fn postfix_inc(&mut self) -> $t {
                    let old = *self;
                    *self = self.wrapping_add(1);
                    old
                }
            }
            impl PostfixDec for $t {
                type Output = $t;
                #[inline]
                fn postfix_dec(&mut self) -> $t {
                    let old = *self;
                    *self = self.wrapping_sub(1);
                    old
                }
            }
        )*};
    }
    postfix_int!(i8, u8, i16, u16, i32, u32, i64, u64, isize, usize);

    impl<T> PostfixInc for *const T {
        type Output = *const T;
        #[inline]
        fn postfix_inc(&mut self) -> *const T {
            let old = *self;
            *self = unsafe { old.add(1) };
            old
        }
    }
    impl<T> PostfixInc for *mut T {
        type Output = *mut T;
        #[inline]
        fn postfix_inc(&mut self) -> *mut T {
            let old = *self;
            *self = unsafe { old.add(1) };
            old
        }
    }
    impl<T> PostfixDec for *const T {
        type Output = *const T;
        #[inline]
        fn postfix_dec(&mut self) -> *const T {
            let old = *self;
            *self = unsafe { old.sub(1) };
            old
        }
    }
    impl<T> PostfixDec for *mut T {
        type Output = *mut T;
        #[inline]
        fn postfix_dec(&mut self) -> *mut T {
            let old = *self;
            *self = unsafe { old.sub(1) };
            old
        }
    }
}
