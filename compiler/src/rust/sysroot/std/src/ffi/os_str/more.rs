//! Conversions and comparisons of system strings.

use alloc_crate::borrow::Cow;
use alloc_crate::boxed::Box;
use alloc_crate::collections::TryReserveError;
use alloc_crate::rc::Rc;
use alloc_crate::sync::Arc;
use core::cmp::Ordering;
use core::convert::Infallible;
use core::fmt;
use core::ops::{Index, IndexMut, RangeFull};
use core::str::FromStr;

use super::{OsStr, OsString};

impl OsString {
    /// Like `reserve`, with an error in place of a panic.
    #[inline]
    pub fn try_reserve(&mut self, additional: usize) -> Result<(), TryReserveError> {
        self.inner.try_reserve(additional)
    }

    /// Like `reserve_exact`, with an error in place of a panic.
    #[inline]
    pub fn try_reserve_exact(&mut self, additional: usize) -> Result<(), TryReserveError> {
        self.inner.try_reserve_exact(additional)
    }

    /// The text for the rest of the program, whose memory is never given back.
    #[inline]
    pub fn leak<'a>(self) -> &'a mut OsStr {
        OsStr::from_bytes_mut_internal(self.inner.leak())
    }
}

impl OsStr {
    /// Turns a box into an owned string without copying.
    #[must_use = "`self` will be dropped if the result is not used"]
    pub fn into_os_string(self: Box<OsStr>) -> OsString {
        let bytes = unsafe { Box::from_raw(Box::into_raw(self) as *mut [u8]) };
        OsString { inner: bytes.into_vec() }
    }

    /// Whether the strings are equal when the case of ASCII letters is ignored.
    pub fn eq_ignore_ascii_case<S: AsRef<OsStr>>(&self, other: S) -> bool {
        self.inner.eq_ignore_ascii_case(&other.as_ref().inner)
    }
}

impl Index<RangeFull> for OsString {
    type Output = OsStr;
    #[inline]
    fn index(&self, _: RangeFull) -> &OsStr {
        self.as_os_str()
    }
}

impl IndexMut<RangeFull> for OsString {
    #[inline]
    fn index_mut(&mut self, _: RangeFull) -> &mut OsStr {
        self
    }
}

impl PartialEq<OsString> for str {
    #[inline]
    fn eq(&self, other: &OsString) -> bool {
        self == other.as_os_str()
    }
}

impl<'a> PartialEq<OsString> for &'a str {
    #[inline]
    fn eq(&self, other: &OsString) -> bool {
        **self == *other.as_os_str()
    }
}

impl PartialOrd<str> for OsString {
    #[inline]
    fn partial_cmp(&self, other: &str) -> Option<Ordering> {
        self.as_os_str().partial_cmp(other)
    }
}

impl PartialOrd<str> for OsStr {
    #[inline]
    fn partial_cmp(&self, other: &str) -> Option<Ordering> {
        self.partial_cmp(OsStr::new(other))
    }
}

macro_rules! compare {
    ($($lhs:ty, $rhs:ty;)*) => {$(
        impl<'a, 'b> PartialEq<$rhs> for $lhs {
            #[inline]
            fn eq(&self, other: &$rhs) -> bool {
                <OsStr as PartialEq>::eq(self, other)
            }
        }

        impl<'a, 'b> PartialEq<$lhs> for $rhs {
            #[inline]
            fn eq(&self, other: &$lhs) -> bool {
                <OsStr as PartialEq>::eq(self, other)
            }
        }

        impl<'a, 'b> PartialOrd<$rhs> for $lhs {
            #[inline]
            fn partial_cmp(&self, other: &$rhs) -> Option<Ordering> {
                <OsStr as PartialOrd>::partial_cmp(self, other)
            }
        }

        impl<'a, 'b> PartialOrd<$lhs> for $rhs {
            #[inline]
            fn partial_cmp(&self, other: &$lhs) -> Option<Ordering> {
                <OsStr as PartialOrd>::partial_cmp(self, other)
            }
        }
    )*};
}
compare! {
    OsString, OsStr;
    OsString, &'a OsStr;
    Cow<'a, OsStr>, OsStr;
    Cow<'a, OsStr>, &'b OsStr;
    Cow<'a, OsStr>, OsString;
}

impl fmt::Write for OsString {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.push(s);
        Ok(())
    }
}

impl From<&OsStr> for Box<OsStr> {
    #[inline]
    fn from(s: &OsStr) -> Box<OsStr> {
        s.to_os_string().into_boxed_os_str()
    }
}

impl From<&mut OsStr> for Box<OsStr> {
    #[inline]
    fn from(s: &mut OsStr) -> Box<OsStr> {
        Self::from(&*s)
    }
}

impl From<Cow<'_, OsStr>> for Box<OsStr> {
    #[inline]
    fn from(cow: Cow<'_, OsStr>) -> Box<OsStr> {
        cow.into_owned().into_boxed_os_str()
    }
}

impl From<Box<OsStr>> for OsString {
    #[inline]
    fn from(boxed: Box<OsStr>) -> OsString {
        boxed.into_os_string()
    }
}

impl From<OsString> for Box<OsStr> {
    #[inline]
    fn from(s: OsString) -> Box<OsStr> {
        s.into_boxed_os_str()
    }
}

impl Clone for Box<OsStr> {
    #[inline]
    fn clone(&self) -> Self {
        self.to_os_string().into_boxed_os_str()
    }
}

impl Default for Box<OsStr> {
    #[inline]
    fn default() -> Box<OsStr> {
        OsString::new().into_boxed_os_str()
    }
}

macro_rules! shared {
    ($($ptr:ident)*) => {$(
        impl From<OsString> for $ptr<OsStr> {
            #[inline]
            fn from(s: OsString) -> $ptr<OsStr> {
                Self::from(s.as_os_str())
            }
        }

        impl From<&OsStr> for $ptr<OsStr> {
            #[inline]
            fn from(s: &OsStr) -> $ptr<OsStr> {
                let bytes: $ptr<[u8]> = $ptr::from(&s.inner);
                unsafe { $ptr::from_raw($ptr::into_raw(bytes) as *const OsStr) }
            }
        }

        impl From<&mut OsStr> for $ptr<OsStr> {
            #[inline]
            fn from(s: &mut OsStr) -> $ptr<OsStr> {
                Self::from(&*s)
            }
        }
    )*};
}
shared! { Rc Arc }

impl<'a> From<&'a OsString> for Cow<'a, OsStr> {
    #[inline]
    fn from(s: &'a OsString) -> Cow<'a, OsStr> {
        Cow::Borrowed(s.as_os_str())
    }
}

impl<'a> From<Cow<'a, OsStr>> for OsString {
    #[inline]
    fn from(s: Cow<'a, OsStr>) -> OsString {
        s.into_owned()
    }
}

impl<'a> TryFrom<&'a OsStr> for &'a str {
    type Error = core::str::Utf8Error;
    #[inline]
    fn try_from(value: &'a OsStr) -> Result<&'a str, core::str::Utf8Error> {
        core::str::from_utf8(&value.inner)
    }
}

impl FromStr for OsString {
    type Err = Infallible;
    #[inline]
    fn from_str(s: &str) -> Result<OsString, Infallible> {
        Ok(OsString::from(s))
    }
}

macro_rules! collect {
    ($($ty:ty;)*) => {$(
        impl<'a> Extend<$ty> for OsString {
            fn extend<I: IntoIterator<Item = $ty>>(&mut self, iter: I) {
                for s in iter {
                    self.push(&s);
                }
            }
        }

        impl<'a> FromIterator<$ty> for OsString {
            fn from_iter<I: IntoIterator<Item = $ty>>(iter: I) -> OsString {
                let mut all = OsString::new();
                all.extend(iter);
                all
            }
        }
    )*};
}
collect! {
    OsString;
    &'a OsStr;
    Cow<'a, OsStr>;
}
