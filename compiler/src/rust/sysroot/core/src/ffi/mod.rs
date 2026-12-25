//! Utilities related to FFI bindings (`c_void`, C integer types, `CStr`).

pub mod c_str;
mod va_list;

pub use c_str::{CStr, FromBytesUntilNulError, FromBytesWithNulError};
pub use va_list::VaList;

use crate::clone::Clone;
use crate::fmt;
use crate::marker::Copy;
use crate::result::Result::{self, Ok};

/// Equivalent to C's `void` type when used as a pointer.
#[repr(u8)]
pub enum c_void {
    #[doc(hidden)]
    __variant1,
    #[doc(hidden)]
    __variant2,
}

impl fmt::Debug for c_void {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("c_void").finish()
    }
}

pub type c_schar = i8;
pub type c_uchar = u8;
pub type c_short = i16;
pub type c_ushort = u16;
pub type c_int = i32;
pub type c_uint = u32;
pub type c_longlong = i64;
pub type c_ulonglong = u64;
pub type c_float = f32;
pub type c_double = f64;

pub type c_size_t = usize;
pub type c_ssize_t = isize;
pub type c_ptrdiff_t = isize;
pub type c_intptr_t = isize;
pub type c_uintptr_t = usize;

#[cfg(any(
    all(target_os = "linux", target_arch = "aarch64"),
    all(target_os = "android", target_arch = "aarch64")
))]
pub type c_char = u8;
#[cfg(not(any(
    all(target_os = "linux", target_arch = "aarch64"),
    all(target_os = "android", target_arch = "aarch64")
)))]
pub type c_char = i8;

#[cfg(all(target_pointer_width = "64", not(windows)))]
pub type c_long = i64;
#[cfg(all(target_pointer_width = "64", not(windows)))]
pub type c_ulong = u64;

#[cfg(any(not(target_pointer_width = "64"), windows))]
pub type c_long = i32;
#[cfg(any(not(target_pointer_width = "64"), windows))]
pub type c_ulong = u32;
