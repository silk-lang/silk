//! `CStr` and nul-terminated C string errors.

use crate::clone::Clone;
use crate::cmp::{Eq, Ord, Ordering, PartialEq, PartialOrd};
use crate::fmt;
use crate::hash::{Hash, Hasher};
use crate::marker::Copy;
use crate::option::Option::{self, None, Some};
use crate::result::Result::{self, Err, Ok};
use crate::str::Utf8Error;

use super::c_char;

/// An error indicating that a nul byte was not in the expected position.
pub struct FromBytesWithNulError {
    kind: FromBytesWithNulErrorKind,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FromBytesWithNulErrorKind {
    InteriorNul(usize),
    NotNulTerminated,
}

impl Clone for FromBytesWithNulError {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}
impl Copy for FromBytesWithNulError {}
#[automatically_derived]
impl PartialEq for FromBytesWithNulError {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind
    }
}
impl Eq for FromBytesWithNulError {}
impl fmt::Debug for FromBytesWithNulError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FromBytesWithNulError").finish()
    }
}
impl fmt::Display for FromBytesWithNulError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            FromBytesWithNulErrorKind::InteriorNul(pos) => {
                try_res!(f.write_str("data provided contains an interior nul byte at byte pos "));
                fmt::Display::fmt(&pos, f)
            }
            FromBytesWithNulErrorKind::NotNulTerminated => {
                f.write_str("data provided is not nul terminated")
            }
        }
    }
}
impl crate::error::Error for FromBytesWithNulError {}

/// An error indicating that no nul byte was present in a slice passed to `CStr::from_bytes_until_nul`.
pub struct FromBytesUntilNulError(pub(crate) ());

impl Clone for FromBytesUntilNulError {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}
impl Copy for FromBytesUntilNulError {}
#[automatically_derived]
impl PartialEq for FromBytesUntilNulError {
    #[inline]
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}
impl Eq for FromBytesUntilNulError {}
impl fmt::Debug for FromBytesUntilNulError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FromBytesUntilNulError").finish()
    }
}
impl fmt::Display for FromBytesUntilNulError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("data provided does not contain a nul")
    }
}
impl crate::error::Error for FromBytesUntilNulError {}

/// Representation of a borrowed C string.
#[repr(transparent)]
pub struct CStr {
    inner: [c_char],
}

impl CStr {
    /// Wraps a raw C string with a safe C string wrapper.
    #[inline]
    pub const unsafe fn from_ptr<'a>(ptr: *const c_char) -> &'a CStr {
        let p = ptr as *const u8;
        let mut len = 0usize;
        while *p.add(len) != 0 {
            len += 1;
        }
        Self::from_bytes_with_nul_unchecked(crate::slice::from_raw_parts(p, len + 1))
    }

    /// Creates a C string wrapper from a byte slice containing a single trailing nul byte.
    pub const fn from_bytes_with_nul(bytes: &[u8]) -> Result<&CStr, FromBytesWithNulError> {
        let mut i = 0usize;
        while i < bytes.len() {
            if bytes[i] == 0 {
                if i + 1 == bytes.len() {
                    return Ok(unsafe { Self::from_bytes_with_nul_unchecked(bytes) });
                } else {
                    return Err(FromBytesWithNulError {
                        kind: FromBytesWithNulErrorKind::InteriorNul(i),
                    });
                }
            }
            i += 1;
        }
        Err(FromBytesWithNulError {
            kind: FromBytesWithNulErrorKind::NotNulTerminated,
        })
    }

    /// Creates a C string wrapper from a byte slice ending at the first nul byte.
    pub const fn from_bytes_until_nul(bytes: &[u8]) -> Result<&CStr, FromBytesUntilNulError> {
        let mut i = 0usize;
        while i < bytes.len() {
            if bytes[i] == 0 {
                return Ok(unsafe { Self::from_bytes_with_nul_unchecked(&bytes[..=i]) });
            }
            i += 1;
        }
        Err(FromBytesUntilNulError(()))
    }

    /// Unsafely creates a C string wrapper from a byte slice.
    #[inline]
    pub const unsafe fn from_bytes_with_nul_unchecked(bytes: &[u8]) -> &CStr {
        &*(bytes as *const [u8] as *const CStr)
    }

    #[inline]
    pub const fn as_ptr(&self) -> *const c_char {
        self.inner.as_ptr()
    }

    #[inline]
    pub const fn to_bytes(&self) -> &[u8] {
        let bytes = self.to_bytes_with_nul();
        unsafe { crate::slice::from_raw_parts(bytes.as_ptr(), bytes.len() - 1) }
    }

    #[inline]
    pub const fn to_bytes_with_nul(&self) -> &[u8] {
        unsafe { &*(&self.inner as *const [c_char] as *const [u8]) }
    }

    #[inline]
    pub const fn to_str(&self) -> Result<&str, Utf8Error> {
        crate::str::from_utf8(self.to_bytes())
    }

    #[inline]
    pub const fn count_bytes(&self) -> usize {
        self.to_bytes().len()
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.to_bytes().is_empty()
    }
}

#[automatically_derived]
impl PartialEq for CStr {
    #[inline]
    fn eq(&self, other: &CStr) -> bool {
        crate::slice::bytes_eq(self.to_bytes(), other.to_bytes())
    }
}

impl Eq for CStr {}

impl PartialOrd for CStr {
    #[inline]
    fn partial_cmp(&self, other: &CStr) -> crate::cmp::CmpOption<Ordering> {
        crate::cmp::to_cmp_opt(Some(self.cmp(other)))
    }
}

impl Ord for CStr {
    #[inline]
    fn cmp(&self, other: &CStr) -> Ordering {
        crate::slice::bytes_cmp(self.to_bytes(), other.to_bytes())
    }
}

impl Hash for CStr {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.to_bytes_with_nul().hash(state);
    }
}

impl fmt::Debug for CStr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.to_bytes(), f)
    }
}

#[cfg(silk_rustc)]
impl crate::ops::Index<crate::ops::RangeFrom<usize>> for CStr {
    type Output = CStr;

    #[inline]
    fn index(&self, index: crate::ops::RangeFrom<usize>) -> &CStr {
        let bytes = self.to_bytes_with_nul();
        if index.start >= bytes.len() {
            crate::panicking::panic("CStr index out of bounds");
        }
        unsafe { CStr::from_bytes_with_nul_unchecked(&bytes[index.start..]) }
    }
}
