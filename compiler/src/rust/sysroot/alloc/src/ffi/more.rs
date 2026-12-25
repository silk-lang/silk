//! `CString` functions and conversions that build on the basic ones.

use core::ffi::CStr;
use core::num::NonZero;
use core::ops::{Index, RangeFull};
use core::str::FromStr;

use super::{CString, IntoStringError, NulError};
use crate::borrow::Cow;
use crate::boxed::Box;
use crate::rc::Rc;
use crate::string::String;
use crate::sync::Arc;
use crate::vec::Vec;

impl CString {
    /// The string with the bytes `v`, whose only zero byte must be the last one.
    #[inline]
    pub unsafe fn from_vec_with_nul_unchecked(v: Vec<u8>) -> Self {
        CString { inner: v.into_boxed_slice() }
    }
}

impl CStr {
    /// The text without the zero byte, with replacement characters for what is not UTF-8.
    #[inline]
    pub fn to_string_lossy(&self) -> Cow<'_, str> {
        String::from_utf8_lossy(self.to_bytes())
    }

    /// The same string with another type.
    #[inline]
    pub fn into_c_string(self: Box<CStr>) -> CString {
        CString::from(self)
    }
}

impl Drop for CString {
    /// Clears the first byte, so that a pointer that is used too long shows an empty string.
    #[inline]
    fn drop(&mut self) {
        if let Some(first) = self.inner.first_mut() {
            *first = 0;
        }
    }
}

impl From<Cow<'_, CStr>> for CString {
    #[inline]
    fn from(s: Cow<'_, CStr>) -> Self {
        s.into_owned()
    }
}

impl From<Box<CStr>> for CString {
    #[inline]
    fn from(s: Box<CStr>) -> Self {
        CString { inner: unsafe { Box::from_raw(Box::into_raw(s) as *mut [u8]) } }
    }
}

impl From<Vec<NonZero<u8>>> for CString {
    fn from(v: Vec<NonZero<u8>>) -> Self {
        unsafe { CString::from_vec_unchecked(v.into_iter().map(NonZero::get).collect()) }
    }
}

impl FromStr for CString {
    type Err = NulError;

    #[inline]
    fn from_str(s: &str) -> Result<Self, NulError> {
        CString::new(s)
    }
}

impl TryFrom<CString> for String {
    type Error = IntoStringError;

    #[inline]
    fn try_from(value: CString) -> Result<Self, IntoStringError> {
        value.into_string()
    }
}

impl<'a> From<&'a CString> for Cow<'a, CStr> {
    #[inline]
    fn from(s: &'a CString) -> Self {
        Cow::Borrowed(s.as_c_str())
    }
}

impl Index<RangeFull> for CString {
    type Output = CStr;

    #[inline]
    fn index(&self, _index: RangeFull) -> &CStr {
        self
    }
}

impl From<&CStr> for Box<CStr> {
    #[inline]
    fn from(s: &CStr) -> Self {
        CString::from(s).into_boxed_c_str()
    }
}

impl From<&mut CStr> for Box<CStr> {
    #[inline]
    fn from(s: &mut CStr) -> Self {
        Box::from(&*s)
    }
}

impl From<CString> for Box<CStr> {
    #[inline]
    fn from(s: CString) -> Self {
        s.into_boxed_c_str()
    }
}

impl From<Cow<'_, CStr>> for Box<CStr> {
    #[inline]
    fn from(s: Cow<'_, CStr>) -> Self {
        match s {
            Cow::Borrowed(s) => Box::from(s),
            Cow::Owned(s) => Box::from(s),
        }
    }
}

impl Clone for Box<CStr> {
    #[inline]
    fn clone(&self) -> Self {
        Box::from(&**self)
    }
}

impl Default for Box<CStr> {
    #[inline]
    fn default() -> Self {
        CString::default().into_boxed_c_str()
    }
}

macro_rules! shared {
    ($($name:ident)*) => {$(
        impl From<&CStr> for $name<CStr> {
            fn from(s: &CStr) -> Self {
                let bytes: $name<[u8]> = $name::from(s.to_bytes_with_nul());
                unsafe { $name::from_raw($name::into_raw(bytes) as *const CStr) }
            }
        }

        impl From<&mut CStr> for $name<CStr> {
            #[inline]
            fn from(s: &mut CStr) -> Self {
                $name::from(&*s)
            }
        }

        impl From<CString> for $name<CStr> {
            #[inline]
            fn from(s: CString) -> Self {
                $name::from(&*s)
            }
        }
    )*};
}
shared! { Rc Arc }

macro_rules! text_eq {
    ($($left:ty, $right:ty;)*) => {$(
        impl<'a, 'b> PartialEq<$right> for $left {
            #[inline]
            fn eq(&self, other: &$right) -> bool {
                let left: &CStr = self.as_ref();
                let right: &CStr = other.as_ref();
                left.to_bytes() == right.to_bytes()
            }
        }
    )*};
}
text_eq! {
    CString, CStr;
    CString, &'a CStr;
    CString, Cow<'a, CStr>;
    CStr, CString;
    CStr, Cow<'a, CStr>;
    Cow<'a, CStr>, CStr;
    Cow<'a, CStr>, &'b CStr;
    Cow<'a, CStr>, CString;
}
