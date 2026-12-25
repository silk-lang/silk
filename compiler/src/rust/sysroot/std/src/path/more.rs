//! More methods, conversions and comparisons of paths.

use alloc_crate::borrow::Cow;
use alloc_crate::boxed::Box;
use alloc_crate::collections::TryReserveError;
use alloc_crate::rc::Rc;
use alloc_crate::string::String;
use alloc_crate::sync::Arc;
use core::cmp::Ordering;
use core::convert::Infallible;
use core::str::FromStr;

use super::{Components, Iter, Path, PathBuf};
use crate::ffi::{OsStr, OsString};
use crate::{env, io};

/// Makes a path absolute without following symbolic links or removing `..`.
pub fn absolute<P: AsRef<Path>>(path: P) -> io::Result<PathBuf> {
    let path = path.as_ref();
    let bytes = path.as_os_str().as_encoded_bytes();
    if bytes.is_empty() {
        return Err(io::Error::new_const(io::ErrorKind::InvalidInput, "cannot make an empty path absolute"));
    }
    let mut parts = path.strip_prefix(".").unwrap_or(path).components();
    let mut out = if path.is_absolute() {
        // POSIX leaves the meaning of exactly two slashes to the system.
        if bytes.starts_with(b"//") && !bytes.starts_with(b"///") {
            let _ = parts.next();
            PathBuf::from("//")
        } else {
            PathBuf::new()
        }
    } else {
        env::current_dir()?
    };
    out.extend(parts);
    if bytes.ends_with(b"/") {
        out.push("");
    }
    Ok(out)
}

impl PathBuf {
    /// The path for the rest of the program, whose memory is never given back.
    #[inline]
    pub fn leak<'a>(self) -> &'a mut Path {
        unsafe { &mut *(self.inner.leak() as *mut OsStr as *mut Path) }
    }

    /// Adds `.` and `extension` to the file name, and tells whether there is one.
    pub fn add_extension<S: AsRef<OsStr>>(&mut self, extension: S) -> bool {
        let Some(name) = self.file_name() else { return false };
        let extension = extension.as_ref();
        if extension.is_empty() {
            return true;
        }
        // Cuts slashes after the name.
        let end = name.as_encoded_bytes().as_ptr() as usize + name.len()
            - self.inner.as_encoded_bytes().as_ptr() as usize;
        let mut bytes = core::mem::take(&mut self.inner).into_encoded_bytes();
        bytes.truncate(end);
        self.inner = OsString::from_vec_internal(bytes);
        self.inner.push(".");
        self.inner.push(extension);
        true
    }

    /// The path as text, or itself if it is not valid UTF-8.
    #[inline]
    pub fn into_string(self) -> Result<String, PathBuf> {
        self.inner.into_string().map_err(PathBuf::from)
    }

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
}

impl Path {
    /// The path without `base` at its start, or the whole path if it is not there.
    pub fn trim_prefix<P: AsRef<Path>>(&self, base: P) -> &Path {
        self.strip_prefix(base).unwrap_or(self)
    }

    /// Whether the path has no text.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    /// The file name up to its first dot, apart from one at its start.
    pub fn file_prefix(&self) -> Option<&OsStr> {
        let name = self.file_name()?;
        let bytes = name.as_encoded_bytes();
        if bytes == b".." {
            return Some(name);
        }
        match bytes.iter().skip(1).position(|&b| b == b'.') {
            Some(at) => Some(OsStr::from_bytes_internal(&bytes[..at + 1])),
            None => Some(name),
        }
    }

    /// A copy with `.` and `extension` added to the file name.
    pub fn with_added_extension<S: AsRef<OsStr>>(&self, extension: S) -> PathBuf {
        let mut path = self.to_path_buf();
        let _ = path.add_extension(extension);
        path
    }
}

macro_rules! as_path {
    ($($ty:ident)*) => {$(
        impl AsRef<Path> for $ty<'_> {
            #[inline]
            fn as_ref(&self) -> &Path {
                self.as_path()
            }
        }

        impl AsRef<OsStr> for $ty<'_> {
            #[inline]
            fn as_ref(&self) -> &OsStr {
                self.as_path().as_os_str()
            }
        }
    )*};
}
as_path! { Components Iter }

impl AsRef<Path> for Cow<'_, OsStr> {
    #[inline]
    fn as_ref(&self) -> &Path {
        Path::new(self)
    }
}

impl<'a> IntoIterator for &'a PathBuf {
    type Item = &'a OsStr;
    type IntoIter = Iter<'a>;
    #[inline]
    fn into_iter(self) -> Iter<'a> {
        self.iter()
    }
}

impl<'a> IntoIterator for &'a Path {
    type Item = &'a OsStr;
    type IntoIter = Iter<'a>;
    #[inline]
    fn into_iter(self) -> Iter<'a> {
        self.iter()
    }
}

impl FromStr for PathBuf {
    type Err = Infallible;
    #[inline]
    fn from_str(s: &str) -> Result<Self, Infallible> {
        Ok(PathBuf::from(s))
    }
}

impl From<&Path> for Box<Path> {
    fn from(path: &Path) -> Box<Path> {
        path.to_path_buf().into_boxed_path()
    }
}

impl From<&mut Path> for Box<Path> {
    fn from(path: &mut Path) -> Box<Path> {
        Self::from(&*path)
    }
}

impl From<Cow<'_, Path>> for Box<Path> {
    #[inline]
    fn from(cow: Cow<'_, Path>) -> Box<Path> {
        cow.into_owned().into_boxed_path()
    }
}

impl From<Box<Path>> for PathBuf {
    #[inline]
    fn from(boxed: Box<Path>) -> PathBuf {
        boxed.into_path_buf()
    }
}

impl From<PathBuf> for Box<Path> {
    #[inline]
    fn from(path: PathBuf) -> Box<Path> {
        path.into_boxed_path()
    }
}

impl Clone for Box<Path> {
    #[inline]
    fn clone(&self) -> Self {
        self.to_path_buf().into_boxed_path()
    }
}

macro_rules! shared {
    ($($ptr:ident)*) => {$(
        impl From<PathBuf> for $ptr<Path> {
            #[inline]
            fn from(path: PathBuf) -> $ptr<Path> {
                Self::from(path.as_path())
            }
        }

        impl From<&Path> for $ptr<Path> {
            #[inline]
            fn from(path: &Path) -> $ptr<Path> {
                let text: $ptr<OsStr> = $ptr::from(path.as_os_str());
                unsafe { $ptr::from_raw($ptr::into_raw(text) as *const Path) }
            }
        }

        impl From<&mut Path> for $ptr<Path> {
            #[inline]
            fn from(path: &mut Path) -> $ptr<Path> {
                Self::from(&*path)
            }
        }
    )*};
}
shared! { Rc Arc }

impl<'a> From<&'a PathBuf> for Cow<'a, Path> {
    #[inline]
    fn from(path: &'a PathBuf) -> Cow<'a, Path> {
        Cow::Borrowed(path.as_path())
    }
}

impl<'a> From<Cow<'a, Path>> for PathBuf {
    #[inline]
    fn from(path: Cow<'a, Path>) -> PathBuf {
        path.into_owned()
    }
}

macro_rules! equals_text {
    ($($path:ty, $text:ty;)*) => {$(
        impl PartialEq<$text> for $path {
            #[inline]
            fn eq(&self, other: &$text) -> bool {
                <Path as PartialEq>::eq(self, other.as_ref())
            }
        }

        impl PartialEq<$path> for $text {
            #[inline]
            fn eq(&self, other: &$path) -> bool {
                <Path as PartialEq>::eq(self.as_ref(), other)
            }
        }
    )*};
}
equals_text! {
    PathBuf, str;
    PathBuf, String;
    Path, str;
    Path, String;
}

macro_rules! compare {
    ($($lhs:ty, $rhs:ty;)*) => {$(
        impl<'a, 'b> PartialEq<$rhs> for $lhs {
            #[inline]
            fn eq(&self, other: &$rhs) -> bool {
                <Path as PartialEq>::eq(self.as_ref(), other.as_ref())
            }
        }

        impl<'a, 'b> PartialEq<$lhs> for $rhs {
            #[inline]
            fn eq(&self, other: &$lhs) -> bool {
                <Path as PartialEq>::eq(self.as_ref(), other.as_ref())
            }
        }

        impl<'a, 'b> PartialOrd<$rhs> for $lhs {
            #[inline]
            fn partial_cmp(&self, other: &$rhs) -> Option<Ordering> {
                <Path as PartialOrd>::partial_cmp(self.as_ref(), other.as_ref())
            }
        }

        impl<'a, 'b> PartialOrd<$lhs> for $rhs {
            #[inline]
            fn partial_cmp(&self, other: &$lhs) -> Option<Ordering> {
                <Path as PartialOrd>::partial_cmp(self.as_ref(), other.as_ref())
            }
        }
    )*};
}
compare! {
    PathBuf, Path;
    PathBuf, &'a Path;
    Cow<'a, Path>, Path;
    Cow<'a, Path>, &'b Path;
    Cow<'a, Path>, PathBuf;
    PathBuf, OsStr;
    PathBuf, &'a OsStr;
    PathBuf, Cow<'a, OsStr>;
    PathBuf, OsString;
    Path, OsStr;
    Path, &'a OsStr;
    Path, Cow<'a, OsStr>;
    Path, OsString;
    &'a Path, OsStr;
    &'a Path, Cow<'b, OsStr>;
    &'a Path, OsString;
    Cow<'a, Path>, OsStr;
    Cow<'a, Path>, &'b OsStr;
    Cow<'a, Path>, OsString;
}
