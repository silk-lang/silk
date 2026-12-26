use core::borrow::Borrow;
use core::cmp::Ordering;
use core::ffi::{c_char, CStr, FromBytesWithNulError};
use core::fmt;
use core::hash::{Hash, Hasher};
use core::mem::{self, ManuallyDrop};
use core::ops::{Deref, Index, RangeFrom};
use core::str;

use crate::borrow::{Cow, ToOwned};
use crate::boxed::Box;
use crate::string::String;
use crate::vec::Vec;

mod more;

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NulError(usize, Vec<u8>);

impl NulError {
    #[inline]
    pub fn nul_position(&self) -> usize {
        self.0
    }

    #[inline]
    pub fn into_vec(self) -> Vec<u8> {
        self.1
    }
}

impl fmt::Display for NulError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "nul byte found in provided data at position: {}", self.0)
    }
}

impl core::error::Error for NulError {}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FromVecWithNulError {
    error_kind: FromBytesWithNulError,
    bytes: Vec<u8>,
}

impl FromVecWithNulError {
    #[inline]
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    #[inline]
    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }
}

impl fmt::Display for FromVecWithNulError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.error_kind {
            FromBytesWithNulError::InteriorNul { position } => {
                write!(f, "data provided contains an interior nul byte at pos {position}")
            }
            FromBytesWithNulError::NotNulTerminated => f.write_str("data provided is not nul terminated"),
        }
    }
}

impl core::error::Error for FromVecWithNulError {}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct IntoStringError {
    inner: CString,
    error: str::Utf8Error,
}

impl IntoStringError {
    #[inline]
    pub fn into_cstring(self) -> CString {
        self.inner
    }

    #[inline]
    pub fn utf8_error(&self) -> str::Utf8Error {
        self.error
    }
}

impl fmt::Display for IntoStringError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "C string contained non-utf8 bytes")
    }
}

impl core::error::Error for IntoStringError {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        Some(&self.error)
    }
}

#[derive(Clone)]
pub struct CString {
    inner: Box<[u8]>,
}

impl CString {
    pub fn new<T: Into<Vec<u8>>>(t: T) -> Result<CString, NulError> {
        let mut bytes: Vec<u8> = t.into();
        if let Some(pos) = bytes.iter().position(|&b| b == 0) {
            return Err(NulError(pos, bytes));
        }
        bytes.reserve_exact(1);
        bytes.push(0);
        Ok(Self {
            inner: bytes.into_boxed_slice(),
        })
    }

    #[inline]
    pub unsafe fn from_vec_unchecked(mut v: Vec<u8>) -> Self {
        v.reserve_exact(1);
        v.push(0);
        Self {
            inner: v.into_boxed_slice(),
        }
    }

    pub fn from_vec_with_nul(v: Vec<u8>) -> Result<Self, FromVecWithNulError> {
        match CStr::from_bytes_with_nul(&v) {
            Ok(_) => Ok(Self {
                inner: v.into_boxed_slice(),
            }),
            Err(e) => Err(FromVecWithNulError {
                error_kind: e,
                bytes: v,
            }),
        }
    }

    #[inline]
    pub unsafe fn from_raw(ptr: *mut c_char) -> Self {
        unsafe {
            let len = CStr::from_ptr(ptr).to_bytes_with_nul().len();
            let slice = core::slice::from_raw_parts_mut(ptr as *mut u8, len);
            Self {
                inner: Box::from_raw(slice),
            }
        }
    }

    #[inline]
    pub fn into_raw(self) -> *mut c_char {
        Box::into_raw(self.into_inner()) as *mut c_char
    }

    /// The bytes without dropping the string, which would clear the first one.
    #[inline]
    fn into_inner(self) -> Box<[u8]> {
        let mut this = ManuallyDrop::new(self);
        mem::take(&mut this.inner)
    }

    #[inline]
    pub fn into_bytes(self) -> Vec<u8> {
        let mut v = self.into_inner().into_vec();
        let _ = v.pop();
        v
    }

    #[inline]
    pub fn into_bytes_with_nul(self) -> Vec<u8> {
        self.into_inner().into_vec()
    }

    #[inline]
    pub fn into_boxed_c_str(self) -> Box<CStr> {
        unsafe { Box::from_raw(Box::into_raw(self.into_inner()) as *mut CStr) }
    }

    #[inline]
    pub fn into_string(self) -> Result<String, IntoStringError> {
        match str::from_utf8(self.as_bytes()) {
            Ok(_) => Ok(unsafe { String::from_utf8_unchecked(self.into_bytes()) }),
            Err(e) => Err(IntoStringError {
                inner: self,
                error: e,
            }),
        }
    }

    #[inline]
    pub fn as_bytes(&self) -> &[u8] {
        &self.inner[..self.inner.len() - 1]
    }

    #[inline]
    pub fn as_bytes_with_nul(&self) -> &[u8] {
        &self.inner
    }

    #[inline]
    pub fn as_c_str(&self) -> &CStr {
        unsafe { CStr::from_bytes_with_nul_unchecked(&self.inner) }
    }
}

impl Deref for CString {
    type Target = CStr;

    #[inline]
    fn deref(&self) -> &CStr {
        self.as_c_str()
    }
}

impl Default for CString {
    #[inline]
    fn default() -> Self {
        let a: [u8; 1] = [0];
        Self {
            inner: Box::from(&a[..]),
        }
    }
}

impl fmt::Debug for CString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_c_str(), f)
    }
}

#[automatically_derived]
impl PartialEq for CString {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.as_c_str() == other.as_c_str()
    }
}

impl Eq for CString {}

impl PartialOrd for CString {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        self.as_c_str().partial_cmp(other.as_c_str())
    }
}

impl Ord for CString {
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering {
        self.as_c_str().cmp(other.as_c_str())
    }
}

impl Hash for CString {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.as_c_str().hash(state);
    }
}

impl Borrow<CStr> for CString {
    #[inline]
    fn borrow(&self) -> &CStr {
        self.as_c_str()
    }
}

impl AsRef<CStr> for CString {
    #[inline]
    fn as_ref(&self) -> &CStr {
        self.as_c_str()
    }
}

impl From<&CStr> for CString {
    #[inline]
    fn from(s: &CStr) -> Self {
        Self {
            inner: Box::from(s.to_bytes_with_nul()),
        }
    }
}

impl From<CString> for Vec<u8> {
    #[inline]
    fn from(s: CString) -> Self {
        s.into_bytes()
    }
}

impl Index<RangeFrom<usize>> for CString {
    type Output = CStr;

    #[inline]
    fn index(&self, index: RangeFrom<usize>) -> &CStr {
        &self.as_c_str()[index]
    }
}

impl ToOwned for CStr {
    type Owned = CString;

    #[inline]
    fn to_owned(&self) -> CString {
        CString::from(self)
    }

    #[inline]
    fn clone_into(&self, target: &mut CString) {
        *target = CString::from(self);
    }
}

impl<'a> From<&'a CStr> for Cow<'a, CStr> {
    #[inline]
    fn from(s: &'a CStr) -> Self {
        Cow::Borrowed(s)
    }
}

impl<'a> From<CString> for Cow<'a, CStr> {
    #[inline]
    fn from(s: CString) -> Self {
        Cow::Owned(s)
    }
}
