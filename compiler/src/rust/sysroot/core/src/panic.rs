//! Panic support in the core library (`PanicInfo`, `PanicMessage`, `Location`).

use crate::any::Any;
use crate::clone::Clone;
use crate::cmp::{Eq, Ord, Ordering, PartialEq, PartialOrd};
use crate::fmt;
use crate::hash::{Hash, Hasher};
use crate::marker::{Copy, PhantomData, Send, Sync};
use crate::option::Option::{self, None, Some};

/// A struct containing information about a location in source code.
#[cfg_attr(silk_rustc, lang = "panic_location")]
pub struct Location<'a> {
    file: &'a str,
    line: u32,
    col: u32,
}

impl<'a> Clone for Location<'a> {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}

impl<'a> Copy for Location<'a> {}

impl<'a> PartialEq for Location<'a> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.line == other.line
            && self.col == other.col
            && crate::str::str_eq(self.file, other.file)
    }
}

impl<'a> Eq for Location<'a> {}

impl<'a> PartialOrd for Location<'a> {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> crate::cmp::CmpOption<Ordering> {
        crate::cmp::to_cmp_opt(Some(self.cmp(other)))
    }
}

impl<'a> Ord for Location<'a> {
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering {
        match crate::str::str_cmp(self.file, other.file) {
            Ordering::Equal => {
                if self.line < other.line {
                    Ordering::Less
                } else if self.line > other.line {
                    Ordering::Greater
                } else if self.col < other.col {
                    Ordering::Less
                } else if self.col > other.col {
                    Ordering::Greater
                } else {
                    Ordering::Equal
                }
            }
            ord => ord,
        }
    }
}

impl<'a> Hash for Location<'a> {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.file.hash(state);
        self.line.hash(state);
        self.col.hash(state);
    }
}

impl<'a> fmt::Debug for Location<'a> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Location")
            .field("file", &self.file)
            .field("line", &self.line)
            .field("col", &self.col)
            .finish()
    }
}

impl<'a> fmt::Display for Location<'a> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        try_res!(f.write_str(self.file));
        try_res!(f.write_str(":"));
        try_res!(fmt::Display::fmt(&self.line, f));
        try_res!(f.write_str(":"));
        fmt::Display::fmt(&self.col, f)
    }
}

impl<'a> Location<'a> {
    /// Constructs a `Location` from explicit file/line/column.
    #[inline]
    pub const fn internal_constructor(file: &'a str, line: u32, col: u32) -> Self {
        Location { file, line, col }
    }

    /// The name of the file as a C string.
    #[must_use]
    #[inline]
    pub const fn file_as_c_str(&self) -> &'a crate::ffi::CStr {
        // The compiler puts a NUL after the name.
        unsafe {
            let name = crate::slice::from_raw_parts(self.file.as_ptr(), self.file.len() + 1);
            crate::ffi::CStr::from_bytes_with_nul_unchecked(name)
        }
    }

    /// Returns the source location of the caller of this function.
    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    pub const fn caller() -> &'static Location<'static> {
        #[cfg(silk_rustc)]
        {
            crate::intrinsics::caller_location()
        }
        #[cfg(not(silk_rustc))]
        {
            &Location {
                file: "<unknown>",
                line: 0,
                col: 0,
            }
        }
    }

    /// Returns the name of the source file from which the panic originated.
    #[inline]
    pub const fn file(&self) -> &str {
        self.file
    }

    /// Returns the line number from which the panic originated.
    #[inline]
    pub const fn line(&self) -> u32 {
        self.line
    }

    /// Returns the column from which the panic originated.
    #[inline]
    pub const fn column(&self) -> u32 {
        self.col
    }
}

/// A message attached to a panic.
pub struct PanicMessage<'a> {
    message: &'a fmt::Arguments<'a>,
}

impl<'a> PanicMessage<'a> {
    /// Returns the panic message if it is a plain string literal.
    #[inline]
    pub const fn as_str(&self) -> Option<&'static str> {
        self.message.as_str()
    }
}

impl<'a> fmt::Display for PanicMessage<'a> {
    #[inline]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self.message, f)
    }
}

impl<'a> fmt::Debug for PanicMessage<'a> {
    #[inline]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.message, f)
    }
}

/// A struct providing information about a panic.
pub struct PanicInfo<'a> {
    message: fmt::Arguments<'a>,
    location: &'a Location<'a>,
    can_unwind: bool,
    force_no_backtrace: bool,
}

impl<'a> PanicInfo<'a> {
    #[inline]
    pub(crate) const fn internal_constructor(
        message: fmt::Arguments<'a>,
        location: &'a Location<'a>,
        can_unwind: bool,
        force_no_backtrace: bool,
    ) -> Self {
        PanicInfo {
            message,
            location,
            can_unwind,
            force_no_backtrace,
        }
    }

    /// Returns the message that was given to the `panic!` macro.
    #[inline]
    pub fn message(&self) -> PanicMessage<'_> {
        PanicMessage {
            message: &self.message,
        }
    }

    /// Returns the payload associated with the panic (empty unit payload for formatted panics).
    #[inline]
    pub fn payload(&self) -> &(dyn Any + Send) {
        #[repr(transparent)]
        struct NoPayload;
        static NO_PAYLOAD: NoPayload = NoPayload;
        &NO_PAYLOAD
    }

    /// Returns information about the location from which the panic originated.
    #[inline]
    pub const fn location(&self) -> Option<&Location<'_>> {
        Some(self.location)
    }

    /// Returns whether the panic handler is allowed to unwind the stack from this point.
    #[inline]
    pub const fn can_unwind(&self) -> bool {
        self.can_unwind
    }

    /// Returns whether backtrace capture should be suppressed.
    #[inline]
    pub const fn force_no_backtrace(&self) -> bool {
        self.force_no_backtrace
    }
}

impl<'a> fmt::Display for PanicInfo<'a> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        try_res!(f.write_str("panicked at "));
        try_res!(fmt::Display::fmt(self.location, f));
        try_res!(f.write_str(":\n"));
        fmt::Display::fmt(&self.message, f)
    }
}

impl<'a> fmt::Debug for PanicInfo<'a> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PanicInfo")
            .field("message", &self.message)
            .field("location", &self.location)
            .field("can_unwind", &self.can_unwind)
            .finish()
    }
}

#[cfg(silk_rustc)]
#[path = "unwind_safe_silk.rs"]
mod unwind_safe_imp;

#[cfg(silk_rustc)]
pub use unwind_safe_imp::{RefUnwindSafe, UnwindSafe};

#[cfg(not(silk_rustc))]
pub use ::core::panic::{RefUnwindSafe, UnwindSafe};

/// A simple wrapper around a type to assert that it is unwind safe.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct AssertUnwindSafe<T>(pub T);

impl<T: crate::hash::Hash> crate::hash::Hash for AssertUnwindSafe<T> {
    #[inline]
    fn hash<H: crate::hash::Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}

impl<T> UnwindSafe for AssertUnwindSafe<T> {}
impl<T> RefUnwindSafe for AssertUnwindSafe<T> {}

impl<T> crate::ops::Deref for AssertUnwindSafe<T> {
    type Target = T;
    #[inline]
    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T> crate::ops::DerefMut for AssertUnwindSafe<T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut T {
        &mut self.0
    }
}

#[cfg(silk_rustc)]
impl<R, F: crate::ops::FnOnce() -> R> crate::ops::FnOnce<()> for AssertUnwindSafe<F> {
    type Output = R;
    #[inline]
    extern "rust-call" fn call_once(self, _args: ()) -> R {
        (self.0)()
    }
}

#[cfg(silk_rustc)]
impl<R, F: crate::ops::FnMut() -> R> crate::ops::FnMut<()> for AssertUnwindSafe<F> {
    #[inline]
    extern "rust-call" fn call_mut(&mut self, _args: ()) -> R {
        (self.0)()
    }
}

#[cfg(silk_rustc)]
impl<R, F: crate::ops::Fn() -> R> crate::ops::Fn<()> for AssertUnwindSafe<F> {
    #[inline]
    extern "rust-call" fn call(&self, _args: ()) -> R {
        (self.0)()
    }
}

impl<T: fmt::Debug> fmt::Debug for AssertUnwindSafe<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("AssertUnwindSafe").field(&self.0).finish()
    }
}

impl<T: crate::future::Future> crate::future::Future for AssertUnwindSafe<T> {
    type Output = T::Output;
    #[inline]
    fn poll(
        self: crate::pin::Pin<&mut Self>,
        cx: &mut crate::task::Context<'_>,
    ) -> crate::task::Poll<Self::Output> {
        let pinned_field = unsafe { self.map_unchecked_mut(|x| &mut x.0) };
        pinned_field.poll(cx)
    }
}
