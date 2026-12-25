use alloc_crate::string::String;
use alloc_crate::vec::Vec;
use core::fmt;
use core::iter::FusedIterator;

#[cfg(silk_rustc)]
use crate::ffi::c_int;
use crate::ffi::{c_char, CStr, CString, OsStr, OsString};
use crate::io::{self, Error, ErrorKind};
use crate::path::{Path, PathBuf};
use crate::sys::unix;

pub mod consts {
    #[cfg(target_os = "linux")]
    pub const OS: &str = "linux";
    #[cfg(target_os = "macos")]
    pub const OS: &str = "macos";

    #[cfg(target_arch = "x86_64")]
    pub const ARCH: &str = "x86_64";
    #[cfg(target_arch = "aarch64")]
    pub const ARCH: &str = "aarch64";
    #[cfg(target_arch = "wasm32")]
    pub const ARCH: &str = "wasm32";

    pub const FAMILY: &str = "unix";
    #[cfg(target_os = "linux")]
    pub const DLL_PREFIX: &str = "lib";
    #[cfg(target_os = "linux")]
    pub const DLL_SUFFIX: &str = ".so";
    #[cfg(target_os = "linux")]
    pub const DLL_EXTENSION: &str = "so";
    #[cfg(target_os = "macos")]
    pub const DLL_PREFIX: &str = "lib";
    #[cfg(target_os = "macos")]
    pub const DLL_SUFFIX: &str = ".dylib";
    #[cfg(target_os = "macos")]
    pub const DLL_EXTENSION: &str = "dylib";

    pub const EXE_SUFFIX: &str = "";
    pub const EXE_EXTENSION: &str = "";
}

#[cfg(silk_rustc)]
extern "C" {
    fn __silk_rust_get_argc() -> c_int;
    fn __silk_rust_get_argv() -> *const *const c_char;
}

pub struct ArgsOs {
    inner: alloc_crate::vec::IntoIter<OsString>,
}

impl Iterator for ArgsOs {
    type Item = OsString;
    #[inline]
    fn next(&mut self) -> Option<OsString> {
        self.inner.next()
    }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl DoubleEndedIterator for ArgsOs {
    #[inline]
    fn next_back(&mut self) -> Option<OsString> {
        self.inner.next_back()
    }
}

impl ExactSizeIterator for ArgsOs {
    #[inline]
    fn len(&self) -> usize {
        self.inner.len()
    }
}

impl fmt::Debug for ArgsOs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ArgsOs").field("inner", &self.inner.as_slice()).finish()
    }
}

pub struct Args {
    inner: ArgsOs,
}

impl Iterator for Args {
    type Item = String;
    fn next(&mut self) -> Option<String> {
        self.inner.next().map(|s| {
            s.into_string()
                .unwrap_or_else(|os| os.to_string_lossy().into_owned())
        })
    }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl DoubleEndedIterator for Args {
    fn next_back(&mut self) -> Option<String> {
        self.inner.next_back().map(|s| {
            s.into_string()
                .unwrap_or_else(|os| os.to_string_lossy().into_owned())
        })
    }
}

impl ExactSizeIterator for Args {
    #[inline]
    fn len(&self) -> usize {
        self.inner.len()
    }
}

impl fmt::Debug for Args {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Args").field("inner", &self.inner.inner.as_slice()).finish()
    }
}

pub fn args_os() -> ArgsOs {
    let mut vec = Vec::new();
    #[cfg(silk_rustc)]
    unsafe {
        let argc = __silk_rust_get_argc();
        let argv = __silk_rust_get_argv();
        if !argv.is_null() && argc > 0 {
            for i in 0..argc as isize {
                let p = *argv.offset(i);
                if !p.is_null() {
                    let bytes = CStr::from_ptr(p).to_bytes();
                    vec.push(OsString::from_vec_internal(Vec::from(bytes)));
                }
            }
        }
    }
    #[cfg(not(silk_rustc))]
    {
        if let Ok(bytes) = crate::fs::read("/proc/self/cmdline") {
            let mut start = 0usize;
            for (i, &b) in bytes.iter().enumerate() {
                if b == 0 {
                    if i > start || !vec.is_empty() {
                        vec.push(OsString::from_vec_internal(Vec::from(&bytes[start..i])));
                    }
                    start = i + 1;
                }
            }
        }
    }
    ArgsOs {
        inner: vec.into_iter(),
    }
}

#[inline]
pub fn args() -> Args {
    Args { inner: args_os() }
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum VarError {
    NotPresent,
    NotUnicode(OsString),
}

impl fmt::Display for VarError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            VarError::NotPresent => f.write_str("environment variable not found"),
            VarError::NotUnicode(ref s) => {
                write!(f, "environment variable was not valid unicode: {:?}", s)
            }
        }
    }
}

impl core::error::Error for VarError {}

pub fn var_os<K: AsRef<OsStr>>(key: K) -> Option<OsString> {
    let key_bytes = key.as_ref().as_encoded_bytes();
    if key_bytes.contains(&0) || key_bytes.contains(&b'=') {
        return None;
    }
    let c_key = CString::new(key_bytes).ok()?;
    let val = unsafe { unix::getenv(c_key.as_ptr()) };
    if val.is_null() {
        None
    } else {
        let bytes = unsafe { CStr::from_ptr(val).to_bytes() };
        Some(OsString::from_vec_internal(Vec::from(bytes)))
    }
}

pub fn var<K: AsRef<OsStr>>(key: K) -> Result<String, VarError> {
    match var_os(key) {
        Some(os) => os.into_string().map_err(VarError::NotUnicode),
        None => Err(VarError::NotPresent),
    }
}

pub fn set_var<K: AsRef<OsStr>, V: AsRef<OsStr>>(key: K, value: V) {
    let (key, value) = (key.as_ref(), value.as_ref());
    let set = || -> crate::io::Result<()> {
        let k = CString::new(key.as_encoded_bytes()).map_err(|_| nul_in_name())?;
        let v = CString::new(value.as_encoded_bytes()).map_err(|_| nul_in_name())?;
        if unsafe { unix::setenv(k.as_ptr(), v.as_ptr(), 1) } != 0 { Err(Error::last_os_error()) } else { Ok(()) }
    };
    if let Err(e) = set() {
        panic!("failed to set environment variable `{key:?}` to `{value:?}`: {e}");
    }
}

pub fn remove_var<K: AsRef<OsStr>>(key: K) {
    let key = key.as_ref();
    let remove = || -> crate::io::Result<()> {
        let k = CString::new(key.as_encoded_bytes()).map_err(|_| nul_in_name())?;
        if unsafe { unix::unsetenv(k.as_ptr()) } != 0 { Err(Error::last_os_error()) } else { Ok(()) }
    };
    if let Err(e) = remove() {
        panic!("failed to remove environment variable `{key:?}`: {e}");
    }
}

fn nul_in_name() -> Error {
    Error::new_const(crate::io::ErrorKind::InvalidInput, "file name contained an unexpected NUL byte")
}

pub struct VarsOs {
    inner: alloc_crate::vec::IntoIter<(OsString, OsString)>,
}

impl Iterator for VarsOs {
    type Item = (OsString, OsString);
    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next()
    }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl fmt::Debug for VarsOs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VarsOs").field("inner", &self.inner.as_slice()).finish()
    }
}

pub struct Vars {
    inner: VarsOs,
}

impl Iterator for Vars {
    type Item = (String, String);
    fn next(&mut self) -> Option<(String, String)> {
        self.inner.next().map(|(k, v)| {
            (
                k.into_string()
                    .unwrap_or_else(|os| os.to_string_lossy().into_owned()),
                v.into_string()
                    .unwrap_or_else(|os| os.to_string_lossy().into_owned()),
            )
        })
    }
}

impl fmt::Debug for Vars {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Vars").field("inner", &self.inner.inner.as_slice()).finish()
    }
}

pub fn vars_os() -> VarsOs {
    let mut vec = Vec::new();
    unsafe {
        let mut p = unix::c_environ();
        if !p.is_null() {
            while !(*p).is_null() {
                let bytes = CStr::from_ptr(*p).to_bytes();
                if let Some(eq) = bytes.iter().position(|&b| b == b'=') {
                    let k = OsString::from_vec_internal(Vec::from(&bytes[..eq]));
                    let v = OsString::from_vec_internal(Vec::from(&bytes[eq + 1..]));
                    vec.push((k, v));
                }
                p = p.add(1);
            }
        }
    }
    VarsOs {
        inner: vec.into_iter(),
    }
}

#[inline]
pub fn vars() -> Vars {
    Vars { inner: vars_os() }
}

pub fn current_dir() -> io::Result<PathBuf> {
    let mut buf = alloc_crate::vec![0u8; 256];
    loop {
        let p = unsafe { unix::getcwd(buf.as_mut_ptr() as *mut c_char, buf.len()) };
        if !p.is_null() {
            let len = unsafe { unix::strlen(p) };
            buf.truncate(len);
            return Ok(PathBuf::from(OsString::from_vec_internal(buf)));
        }
        let err = Error::last_os_error();
        if err.raw_os_error() != Some(unix::ERANGE) {
            return Err(err);
        }
        let new_len = buf.len().checked_mul(2).ok_or_else(|| Error::from_raw_os_error(unix::ENOMEM))?;
        buf.resize(new_len, 0);
    }
}

pub fn set_current_dir<P: AsRef<Path>>(path: P) -> io::Result<()> {
    let c_path = crate::fs::cstr_from_path(path.as_ref())?;
    if unsafe { unix::chdir(c_path.as_ptr()) } == 0 {
        Ok(())
    } else {
        Err(Error::last_os_error())
    }
}

pub fn current_exe() -> io::Result<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        crate::fs::read_link("/proc/self/exe")
    }
    #[cfg(target_os = "macos")]
    {
        let mut size: u32 = 256;
        let mut buf = alloc_crate::vec![0u8; size as usize];
        let rc = unsafe { unix::_NSGetExecutablePath(buf.as_mut_ptr() as *mut c_char, &mut size) };
        if rc != 0 {
            buf.resize(size as usize, 0);
            if unsafe { unix::_NSGetExecutablePath(buf.as_mut_ptr() as *mut c_char, &mut size) } != 0
            {
                return Err(Error::new_const(
                    ErrorKind::Other,
                    "_NSGetExecutablePath failed",
                ));
            }
        }
        let nul = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        buf.truncate(nul);
        Ok(PathBuf::from(OsString::from_vec_internal(buf)))
    }
}

/// The home directory of the user, from the environment or else from the user's record.
pub fn home_dir() -> Option<PathBuf> {
    if let Some(home) = var_os("HOME") {
        return Some(PathBuf::from(home));
    }
    let dir = unsafe { unix::home_of(unix::getuid()) }?;
    Some(PathBuf::from(OsString::from_vec_internal(Vec::from(dir.to_bytes()))))
}

pub fn temp_dir() -> PathBuf {
    var_os("TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

pub struct SplitPaths<'a> {
    data: &'a [u8],
    ended: bool,
}

impl Iterator for SplitPaths<'_> {
    type Item = PathBuf;

    fn next(&mut self) -> Option<PathBuf> {
        if self.ended {
            return None;
        }
        match self.data.iter().position(|&b| b == b':') {
            Some(i) => {
                let part = &self.data[..i];
                self.data = &self.data[i + 1..];
                Some(PathBuf::from(OsStr::from_bytes_internal(part)))
            }
            None => {
                self.ended = true;
                Some(PathBuf::from(OsStr::from_bytes_internal(self.data)))
            }
        }
    }
}

impl fmt::Debug for SplitPaths<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SplitPaths").finish_non_exhaustive()
    }
}

pub fn split_paths<T: AsRef<OsStr> + ?Sized>(unparsed: &T) -> SplitPaths<'_> {
    let bytes = unparsed.as_ref().as_encoded_bytes();
    SplitPaths {
        data: bytes,
        ended: bytes.is_empty(),
    }
}

#[derive(Debug)]
pub struct JoinPathsError {
    inner: join_paths::JoinPathsError,
}

mod join_paths {
    #[derive(Debug)]
    pub struct JoinPathsError;
}

impl fmt::Display for JoinPathsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("path segment contains separator `:`")
    }
}

impl core::error::Error for JoinPathsError {}

const _: fn(&JoinPathsError) -> &join_paths::JoinPathsError = |e| &e.inner;

pub fn join_paths<I, T>(paths: I) -> Result<OsString, JoinPathsError>
where
    I: IntoIterator<Item = T>,
    T: AsRef<OsStr>,
{
    let mut out = Vec::new();
    let mut first = true;
    for p in paths {
        let bytes = p.as_ref().as_encoded_bytes();
        if bytes.contains(&b':') {
            return Err(JoinPathsError { inner: join_paths::JoinPathsError });
        }
        if !first {
            out.push(b':');
        }
        first = false;
        out.extend_from_slice(bytes);
    }
    Ok(OsString::from_vec_internal(out))
}

const _: () = {
    let _ = ErrorKind::Other;
};

// The variables and arguments are those of the thread that asked for them.
impl !Send for Args {}
impl !Sync for Args {}
impl !Send for ArgsOs {}
impl !Sync for ArgsOs {}
impl !Send for Vars {}
impl !Sync for Vars {}
impl !Send for VarsOs {}
impl !Sync for VarsOs {}
