//! Panic support functions invoked by compiler-generated code and macros.

use crate::fmt;
use crate::option::Option::{self, None, Some};
use crate::panic::{Location, PanicInfo};

#[derive(Copy, Clone)]
pub enum AssertKind {
    Eq,
    Ne,
    Match,
}

impl fmt::Debug for AssertKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            AssertKind::Eq => f.write_str("Eq"),
            AssertKind::Ne => f.write_str("Ne"),
            AssertKind::Match => f.write_str("Match"),
        }
    }
}

#[cfg(silk_rustc)]
extern "Rust" {
    #[lang = "panic_impl"]
    fn rust_begin_unwind(info: &PanicInfo<'_>) -> !;
}

/// The underlying implementation of chained panics and `panic!` macro calls.
#[cold]
#[inline(never)]
#[cfg_attr(silk_rustc, lang = "panic")]
#[cfg_attr(silk_rustc, track_caller)]
pub const fn panic(expr: &'static str) -> ! {
    #[cfg(silk_rustc)]
    {
        panic_fmt(fmt::Arguments::new_const(&[expr]))
    }
    #[cfg(not(silk_rustc))]
    {
        ::core::panic!("{}", expr)
    }
}

/// Triggers a panic with a single displayable value.
#[cold]
#[inline(never)]
#[cfg_attr(silk_rustc, track_caller)]
pub const fn panic_display<T: fmt::Display>(x: &T) -> ! {
    let args = [fmt::ArgumentV1::new(x, fmt::Display::fmt)];
    let pieces = ["", ""];
    panic_fmt(fmt::Arguments::new_v1(&pieces, &args))
}

/// `panic!` of `core` with one argument before the edition 2021.
#[cold]
#[inline(never)]
#[cfg_attr(silk_rustc, track_caller)]
pub fn panic_str_2015(expr: &str) -> ! {
    panic_display(&expr)
}

/// Triggers a non-unwinding panic.
#[cold]
#[inline(never)]
#[cfg_attr(silk_rustc, lang = "panic_nounwind")]
#[cfg_attr(silk_rustc, track_caller)]
pub const fn panic_nounwind(expr: &'static str) -> ! {
    panic_nounwind_fmt(fmt::Arguments::new_const(&[expr]), false)
}

/// Triggers a non-unwinding panic with formatted arguments.
#[cold]
#[inline(never)]
#[cfg_attr(silk_rustc, lang = "panic_nounwind_fmt")]
#[cfg_attr(silk_rustc, track_caller)]
pub const fn panic_nounwind_fmt(fmt: fmt::Arguments<'_>, force_no_backtrace: bool) -> ! {
    do_panic(fmt, false, force_no_backtrace)
}

/// Triggers a panic with `explicit panic` message.
#[cold]
#[inline(never)]
#[cfg_attr(silk_rustc, track_caller)]
pub fn panic_explicit() -> ! {
    panic("explicit panic")
}

/// The entry point for panicking with formatted arguments.
#[cold]
#[inline(never)]
#[cfg_attr(silk_rustc, lang = "panic_fmt")]
#[cfg_attr(silk_rustc, track_caller)]
pub const fn panic_fmt(fmt: fmt::Arguments<'_>) -> ! {
    do_panic(fmt, true, false)
}

#[cold]
#[inline(never)]
#[cfg_attr(silk_rustc, track_caller)]
fn do_panic(fmt_args: fmt::Arguments<'_>, can_unwind: bool, force_no_backtrace: bool) -> ! {
    let _ = (can_unwind, force_no_backtrace);
    #[cfg(silk_rustc)]
    {
        let loc = Location::caller();
        let info = PanicInfo::internal_constructor(fmt_args, loc, can_unwind, force_no_backtrace);
        unsafe { rust_begin_unwind(&info) }
    }
    #[cfg(not(silk_rustc))]
    {
        struct StackBuf {
            buf: [u8; 512],
            len: usize,
        }
        impl fmt::Write for StackBuf {
            fn write_str(&mut self, s: &str) -> fmt::Result {
                let bytes = s.as_bytes();
                let avail = self.buf.len() - self.len;
                let n = if bytes.len() < avail {
                    bytes.len()
                } else {
                    avail
                };
                let mut i = 0;
                while i < n {
                    self.buf[self.len + i] = bytes[i];
                    i += 1;
                }
                self.len += n;
                crate::result::Result::Ok(())
            }
        }
        let mut sb = StackBuf {
            buf: [0u8; 512],
            len: 0,
        };
        let _ = fmt::write(&mut sb, fmt_args);
        let msg = unsafe { ::core::str::from_utf8_unchecked(&sb.buf[..sb.len]) };
        ::core::panic!("{}", msg)
    }
}

/// Bounds check failure panic hook.
#[cold]
#[inline(never)]
#[cfg_attr(silk_rustc, lang = "panic_bounds_check")]
#[cfg_attr(silk_rustc, track_caller)]
pub fn panic_bounds_check(index: usize, len: usize) -> ! {
    let args = [
        fmt::ArgumentV1::new(&index, fmt::Display::fmt),
        fmt::ArgumentV1::new(&len, fmt::Display::fmt),
    ];
    let pieces = ["index out of bounds: the len is ", " but the index is ", ""];
    // Notice order: pieces[0] + len? Wait: arg0 is index, arg1 is len:
    let _ = args;
    let _ = pieces;
    let args2 = [
        fmt::ArgumentV1::new(&len, fmt::Display::fmt),
        fmt::ArgumentV1::new(&index, fmt::Display::fmt),
    ];
    let pieces2 = ["index out of bounds: the len is ", " but the index is ", ""];
    panic_fmt(fmt::Arguments::new_v1(&pieces2, &args2))
}

/// The failure of `clamp` for the limits of a number or character; `more` is a second reason.
#[cold]
#[inline(never)]
#[cfg_attr(silk_rustc, track_caller)]
pub(crate) fn clamp_failed<T: fmt::Debug>(min: &T, max: &T, more: &str) -> ! {
    panic!("min > max{more}. min = {min:?}, max = {max:?}")
}

/// Assertion failure entry point called by `assert_eq!` and `assert_ne!`.
#[cold]
#[inline(never)]
#[cfg_attr(silk_rustc, track_caller)]
pub fn assert_failed<T: fmt::Debug + ?Sized, U: fmt::Debug + ?Sized>(
    kind: AssertKind,
    left: &T,
    right: &U,
    args: Option<fmt::Arguments<'_>>,
) -> ! {
    assert_failed_inner(kind, &left, &right, args)
}

/// The failure of `assert_matches!`; `right` is the text of the pattern.
#[cold]
#[inline(never)]
#[cfg_attr(silk_rustc, track_caller)]
pub fn assert_matches_failed<T: fmt::Debug + ?Sized>(
    left: &T,
    right: &str,
    args: Option<fmt::Arguments<'_>>,
) -> ! {
    struct Pattern<'a>(&'a str);
    impl fmt::Debug for Pattern<'_> {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str(self.0)
        }
    }
    assert_failed_inner(AssertKind::Match, &left, &Pattern(right), args)
}

#[cold]
#[inline(never)]
#[cfg_attr(silk_rustc, track_caller)]
fn assert_failed_inner(
    kind: AssertKind,
    left: &dyn fmt::Debug,
    right: &dyn fmt::Debug,
    args: Option<fmt::Arguments<'_>>,
) -> ! {
    let op = match kind {
        AssertKind::Eq => "==",
        AssertKind::Ne => "!=",
        AssertKind::Match => "matches",
    };
    match args {
        Some(msg) => {
            let fmt_args = [
                fmt::ArgumentV1::new(&op, fmt::Display::fmt),
                fmt::ArgumentV1::new(&left, fmt::Debug::fmt),
                fmt::ArgumentV1::new(&right, fmt::Debug::fmt),
                fmt::ArgumentV1::new(&msg, fmt::Display::fmt),
            ];
            let pieces = [
                "assertion `left ",
                " right` failed: ",
                "\n  left: ",
                "\n right: ",
                "",
            ];
            // Wait: pieces[0] + arg0 (op) + pieces[1] + arg3 (msg) + ...
            // Keep positional args sequential matching pieces!
            let ordered_args = [
                fmt::ArgumentV1::new(&op, fmt::Display::fmt),
                fmt::ArgumentV1::new(&msg, fmt::Display::fmt),
                fmt::ArgumentV1::new(&left, fmt::Debug::fmt),
                fmt::ArgumentV1::new(&right, fmt::Debug::fmt),
            ];
            let _ = fmt_args;
            panic_fmt(fmt::Arguments::new_v1(&pieces, &ordered_args))
        }
        None => {
            let ordered_args = [
                fmt::ArgumentV1::new(&op, fmt::Display::fmt),
                fmt::ArgumentV1::new(&left, fmt::Debug::fmt),
                fmt::ArgumentV1::new(&right, fmt::Debug::fmt),
            ];
            let pieces = [
                "assertion `left ",
                " right` failed\n  left: ",
                "\n right: ",
                "",
            ];
            panic_fmt(fmt::Arguments::new_v1(&pieces, &ordered_args))
        }
    }
}

#[cold]
#[inline(never)]
#[cfg_attr(silk_rustc, lang = "panic_cannot_unwind")]
pub fn panic_cannot_unwind() -> ! {
    panic_nounwind("panic in a function that cannot unwind")
}

#[cold]
#[inline(never)]
#[cfg_attr(silk_rustc, lang = "panic_in_cleanup")]
pub fn panic_in_cleanup() -> ! {
    panic_nounwind("panic in a destructor during cleanup")
}

#[cold]
#[inline(never)]
#[cfg_attr(silk_rustc, lang = "panic_const_add_overflow")]
pub const fn panic_const_add_overflow() -> ! {
    panic("attempt to add with overflow")
}

#[cold]
#[inline(never)]
#[cfg_attr(silk_rustc, lang = "panic_const_sub_overflow")]
pub const fn panic_const_sub_overflow() -> ! {
    panic("attempt to subtract with overflow")
}

#[cold]
#[inline(never)]
#[cfg_attr(silk_rustc, lang = "panic_const_mul_overflow")]
pub const fn panic_const_mul_overflow() -> ! {
    panic("attempt to multiply with overflow")
}

#[cold]
#[inline(never)]
#[cfg_attr(silk_rustc, lang = "panic_const_div_by_zero")]
pub const fn panic_const_div_by_zero() -> ! {
    panic("attempt to divide by zero")
}

#[cold]
#[inline(never)]
#[cfg_attr(silk_rustc, lang = "panic_const_rem_by_zero")]
pub const fn panic_const_rem_by_zero() -> ! {
    panic("attempt to calculate the remainder with a divisor of zero")
}

#[cold]
#[inline(never)]
#[cfg_attr(silk_rustc, lang = "panic_const_div_overflow")]
pub const fn panic_const_div_overflow() -> ! {
    panic("attempt to divide with overflow")
}

#[cold]
#[inline(never)]
#[cfg_attr(silk_rustc, lang = "panic_const_rem_overflow")]
pub const fn panic_const_rem_overflow() -> ! {
    panic("attempt to calculate the remainder with overflow")
}

#[cold]
#[inline(never)]
#[cfg_attr(silk_rustc, lang = "panic_const_neg_overflow")]
pub const fn panic_const_neg_overflow() -> ! {
    panic("attempt to negate with overflow")
}

#[cold]
#[inline(never)]
#[cfg_attr(silk_rustc, lang = "panic_const_shl_overflow")]
pub const fn panic_const_shl_overflow() -> ! {
    panic("attempt to shift left with overflow")
}

#[cold]
#[inline(never)]
#[cfg_attr(silk_rustc, lang = "panic_const_shr_overflow")]
pub const fn panic_const_shr_overflow() -> ! {
    panic("attempt to shift right with overflow")
}
