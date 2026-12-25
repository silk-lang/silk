use alloc_crate::borrow::{Borrow, BorrowMut, Cow, ToOwned};
use alloc_crate::boxed::Box;
use alloc_crate::string::String;
use core::cmp::Ordering;
use core::fmt;
use core::hash::{Hash, Hasher};
use core::iter::{FromIterator, FusedIterator};
use core::ops::{Deref, DerefMut};

use crate::ffi::{OsStr, OsString};
use crate::fs;
use crate::io;

mod more;
pub use more::absolute;

pub const MAIN_SEPARATOR: char = '/';
pub const MAIN_SEPARATOR_STR: &str = "/";

#[inline]
pub const fn is_separator(c: char) -> bool {
    c == '/'
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StripPrefixError(());

impl fmt::Display for StripPrefixError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("prefix not found")
    }
}

impl core::error::Error for StripPrefixError {}

#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Prefix<'a> {
    Verbatim(&'a OsStr),
    VerbatimUNC(&'a OsStr, &'a OsStr),
    VerbatimDisk(u8),
    DeviceNS(&'a OsStr),
    UNC(&'a OsStr, &'a OsStr),
    Disk(u8),
}

#[derive(Copy, Clone, Debug, Eq)]
pub struct PrefixComponent<'a> {
    raw: &'a OsStr,
    parsed: Prefix<'a>,
}

impl PartialEq for PrefixComponent<'_> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.parsed == other.parsed
    }
}

impl PartialOrd for PrefixComponent<'_> {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        self.parsed.partial_cmp(&other.parsed)
    }
}

impl Ord for PrefixComponent<'_> {
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering {
        self.parsed.cmp(&other.parsed)
    }
}

impl Hash for PrefixComponent<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.parsed.hash(state);
    }
}

impl Prefix<'_> {
    /// Whether the prefix is one that Windows takes as it is.
    #[inline]
    pub fn is_verbatim(&self) -> bool {
        matches!(self, Prefix::Verbatim(_) | Prefix::VerbatimUNC(..) | Prefix::VerbatimDisk(_))
    }
}

impl<'a> PrefixComponent<'a> {
    #[inline]
    pub fn kind(&self) -> Prefix<'a> {
        self.parsed
    }

    #[inline]
    pub fn as_os_str(&self) -> &'a OsStr {
        self.raw
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Component<'a> {
    Prefix(PrefixComponent<'a>),
    RootDir,
    CurDir,
    ParentDir,
    Normal(&'a OsStr),
}

impl<'a> Component<'a> {
    #[inline]
    pub fn as_os_str(&self) -> &'a OsStr {
        match *self {
            Component::Prefix(p) => p.as_os_str(),
            Component::RootDir => OsStr::new("/"),
            Component::CurDir => OsStr::new("."),
            Component::ParentDir => OsStr::new(".."),
            Component::Normal(p) => p,
        }
    }
}

impl AsRef<OsStr> for Component<'_> {
    #[inline]
    fn as_ref(&self) -> &OsStr {
        self.as_os_str()
    }
}

impl AsRef<Path> for Component<'_> {
    #[inline]
    fn as_ref(&self) -> &Path {
        Path::new(self.as_os_str())
    }
}

#[derive(Clone)]
pub struct Components<'a> {
    path: &'a [u8],
    has_root: bool,
    include_cur_dir: bool,
    front_done_root: bool,
    back_trim_done: bool,
}

impl<'a> Components<'a> {
    #[inline]
    pub fn as_path(&self) -> &'a Path {
        Path::from_bytes_internal(self.path)
    }

    fn trim_trailing_slashes(&mut self) {
        if !self.back_trim_done {
            self.back_trim_done = true;
            while self.path.len() > 1 && self.path[self.path.len() - 1] == b'/' {
                self.path = &self.path[..self.path.len() - 1];
            }
            if self.path == b"/" && self.front_done_root {
                self.path = &[];
            }
        }
    }
}

impl<'a> Iterator for Components<'a> {
    type Item = Component<'a>;

    fn next(&mut self) -> Option<Component<'a>> {
        self.trim_trailing_slashes();
        if self.path.is_empty() {
            return None;
        }
        if self.has_root && !self.front_done_root {
            self.front_done_root = true;
            while !self.path.is_empty() && self.path[0] == b'/' {
                self.path = &self.path[1..];
            }
            return Some(Component::RootDir);
        }

        loop {
            while !self.path.is_empty() && self.path[0] == b'/' {
                self.path = &self.path[1..];
            }
            if self.path.is_empty() {
                return None;
            }
            let end = self
                .path
                .iter()
                .position(|&b| b == b'/')
                .unwrap_or(self.path.len());
            let seg = &self.path[..end];
            self.path = &self.path[end..];
            while !self.path.is_empty() && self.path[0] == b'/' {
                self.path = &self.path[1..];
            }
            if seg == b"." {
                if self.include_cur_dir {
                    self.include_cur_dir = false;
                    return Some(Component::CurDir);
                }
                continue;
            }
            self.include_cur_dir = false;
            if seg == b".." {
                return Some(Component::ParentDir);
            }
            return Some(Component::Normal(OsStr::from_bytes_internal(seg)));
        }
    }
}

impl<'a> DoubleEndedIterator for Components<'a> {
    fn next_back(&mut self) -> Option<Component<'a>> {
        self.trim_trailing_slashes();
        if self.path.is_empty() {
            return None;
        }
        loop {
            if self.path.is_empty() {
                return None;
            }
            if self.path == b"/" {
                if self.has_root && !self.front_done_root {
                    self.front_done_root = true;
                    self.path = &[];
                    return Some(Component::RootDir);
                }
                self.path = &[];
                return None;
            }
            while self.path.len() > 1 && self.path[self.path.len() - 1] == b'/' {
                self.path = &self.path[..self.path.len() - 1];
            }
            if self.path == b"/" {
                continue;
            }
            let slash = self.path.iter().rposition(|&b| b == b'/');
            let (rest, seg) = match slash {
                Some(idx) => {
                    let seg = &self.path[idx + 1..];
                    let mut r = &self.path[..idx];
                    while r.len() > 1 && r[r.len() - 1] == b'/' {
                        r = &r[..r.len() - 1];
                    }
                    if r.is_empty() && self.has_root {
                        r = b"/";
                    }
                    (r, seg)
                }
                None => (&[][..], self.path),
            };
            self.path = rest;
            if seg == b"." {
                if self.include_cur_dir && rest.is_empty() && !self.has_root {
                    self.include_cur_dir = false;
                    return Some(Component::CurDir);
                }
                continue;
            }
            if seg == b".." {
                return Some(Component::ParentDir);
            }
            return Some(Component::Normal(OsStr::from_bytes_internal(seg)));
        }
    }
}

impl FusedIterator for Components<'_> {}

impl PartialEq for Components<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.clone().eq(other.clone())
    }
}

impl Eq for Components<'_> {}

impl PartialOrd for Components<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Components<'_> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.clone().cmp(other.clone())
    }
}

impl fmt::Debug for Components<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        struct All<'a>(&'a Components<'a>);
        impl fmt::Debug for All<'_> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_list().entries(self.0.clone()).finish()
            }
        }
        f.debug_tuple("Components").field(&All(self)).finish()
    }
}

#[derive(Clone)]
pub struct Iter<'a> {
    inner: Components<'a>,
}

impl fmt::Debug for Iter<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        struct All<'a>(&'a Iter<'a>);
        impl fmt::Debug for All<'_> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_list().entries(self.0.clone()).finish()
            }
        }
        f.debug_tuple("Iter").field(&All(self)).finish()
    }
}

impl<'a> Iter<'a> {
    #[inline]
    pub fn as_path(&self) -> &'a Path {
        self.inner.as_path()
    }
}

impl<'a> Iterator for Iter<'a> {
    type Item = &'a OsStr;
    #[inline]
    fn next(&mut self) -> Option<&'a OsStr> {
        self.inner.next().map(|c| c.as_os_str())
    }
}

impl<'a> DoubleEndedIterator for Iter<'a> {
    #[inline]
    fn next_back(&mut self) -> Option<&'a OsStr> {
        self.inner.next_back().map(|c| c.as_os_str())
    }
}

impl FusedIterator for Iter<'_> {}

#[derive(Copy, Clone, Debug)]
pub struct Ancestors<'a> {
    next: Option<&'a Path>,
}

impl<'a> Iterator for Ancestors<'a> {
    type Item = &'a Path;

    #[inline]
    fn next(&mut self) -> Option<&'a Path> {
        let next = self.next;
        self.next = next.and_then(Path::parent);
        next
    }
}

impl FusedIterator for Ancestors<'_> {}

#[repr(transparent)]
pub struct Path {
    inner: OsStr,
}

#[derive(Clone, Default)]
pub struct PathBuf {
    inner: OsString,
}

impl Path {
    #[inline]
    pub fn new<S: AsRef<OsStr> + ?Sized>(s: &S) -> &Path {
        unsafe { &*(s.as_ref() as *const OsStr as *const Path) }
    }

    #[inline]
    pub(crate) fn from_bytes_internal(bytes: &[u8]) -> &Path {
        Self::new(OsStr::from_bytes_internal(bytes))
    }

    #[inline]
    pub fn as_os_str(&self) -> &OsStr {
        &self.inner
    }

    #[inline]
    pub fn as_mut_os_str(&mut self) -> &mut OsStr {
        &mut self.inner
    }

    #[inline]
    pub fn to_str(&self) -> Option<&str> {
        self.inner.to_str()
    }

    #[inline]
    pub fn to_string_lossy(&self) -> Cow<'_, str> {
        self.inner.to_string_lossy()
    }

    #[inline]
    pub fn to_path_buf(&self) -> PathBuf {
        PathBuf {
            inner: self.inner.to_os_string(),
        }
    }

    #[inline]
    pub fn is_absolute(&self) -> bool {
        self.has_root()
    }

    #[inline]
    pub fn is_relative(&self) -> bool {
        !self.is_absolute()
    }

    #[inline]
    pub fn has_root(&self) -> bool {
        self.inner.as_encoded_bytes().first() == Some(&b'/')
    }

    pub fn components(&self) -> Components<'_> {
        let bytes = self.inner.as_encoded_bytes();
        let has_root = bytes.first() == Some(&b'/');
        let include_cur_dir = !has_root
            && (bytes == b"."
                || bytes.starts_with(b"./")
                || bytes.starts_with(b".//"));
        Components {
            path: bytes,
            has_root,
            include_cur_dir,
            front_done_root: false,
            back_trim_done: false,
        }
    }

    #[inline]
    pub fn iter(&self) -> Iter<'_> {
        Iter {
            inner: self.components(),
        }
    }

    pub fn parent(&self) -> Option<&Path> {
        let mut comps = self.components();
        let comp = comps.next_back();
        comp.and_then(|p| match p {
            Component::Normal(_) | Component::CurDir | Component::ParentDir => Some(comps.as_path()),
            _ => None,
        })
    }

    #[inline]
    pub fn ancestors(&self) -> Ancestors<'_> {
        Ancestors { next: Some(self) }
    }

    pub fn file_name(&self) -> Option<&OsStr> {
        match self.components().next_back() {
            Some(Component::Normal(p)) => Some(p),
            _ => None,
        }
    }

    pub fn file_stem(&self) -> Option<&OsStr> {
        let name = self.file_name()?;
        let bytes = name.as_encoded_bytes();
        if let Some(dot) = bytes.iter().rposition(|&b| b == b'.') {
            if dot > 0 {
                return Some(OsStr::from_bytes_internal(&bytes[..dot]));
            }
        }
        Some(name)
    }

    pub fn extension(&self) -> Option<&OsStr> {
        let name = self.file_name()?;
        let bytes = name.as_encoded_bytes();
        if let Some(dot) = bytes.iter().rposition(|&b| b == b'.') {
            if dot > 0 {
                return Some(OsStr::from_bytes_internal(&bytes[dot + 1..]));
            }
        }
        None
    }

    pub fn strip_prefix<P: AsRef<Path>>(&self, base: P) -> Result<&Path, StripPrefixError> {
        let mut self_comps = self.components();
        let mut base_comps = base.as_ref().components();
        loop {
            match (self_comps.clone().next(), base_comps.next()) {
                (_, None) => return Ok(self_comps.as_path()),
                (Some(a), Some(b)) if a == b => {
                    let _ = self_comps.next();
                }
                _ => return Err(StripPrefixError(())),
            }
        }
    }

    pub fn starts_with<P: AsRef<Path>>(&self, base: P) -> bool {
        self.strip_prefix(base).is_ok()
    }

    pub fn ends_with<P: AsRef<Path>>(&self, child: P) -> bool {
        let mut self_comps = self.components().rev();
        let mut child_comps = child.as_ref().components().rev();
        loop {
            match (self_comps.next(), child_comps.next()) {
                (_, None) => return true,
                (Some(a), Some(b)) if a == b => {}
                _ => return false,
            }
        }
    }

    pub fn join<P: AsRef<Path>>(&self, path: P) -> PathBuf {
        let mut buf = self.to_path_buf();
        buf.push(path);
        buf
    }

    pub fn with_file_name<S: AsRef<OsStr>>(&self, file_name: S) -> PathBuf {
        let mut buf = self.to_path_buf();
        buf.set_file_name(file_name);
        buf
    }

    pub fn with_extension<S: AsRef<OsStr>>(&self, extension: S) -> PathBuf {
        let mut buf = self.to_path_buf();
        buf.set_extension(extension);
        buf
    }

    #[inline]
    pub fn display(&self) -> Display<'_> {
        Display { path: self }
    }

    #[cfg(silk_rustc)]
    #[inline]
    pub fn into_path_buf(self: Box<Path>) -> PathBuf {
        Self::box_into_path_buf(self)
    }

    #[inline]
    pub fn box_into_path_buf(boxed: Box<Path>) -> PathBuf {
        let raw = Box::into_raw(boxed) as *mut [u8];
        PathBuf {
            inner: OsString::from_vec_internal(unsafe { Box::from_raw(raw) }.into_vec()),
        }
    }

    #[inline]
    pub fn metadata(&self) -> io::Result<fs::Metadata> {
        fs::metadata(self)
    }

    #[inline]
    pub fn symlink_metadata(&self) -> io::Result<fs::Metadata> {
        fs::symlink_metadata(self)
    }

    #[inline]
    pub fn canonicalize(&self) -> io::Result<PathBuf> {
        fs::canonicalize(self)
    }

    #[inline]
    pub fn read_link(&self) -> io::Result<PathBuf> {
        fs::read_link(self)
    }

    #[inline]
    pub fn read_dir(&self) -> io::Result<fs::ReadDir> {
        fs::read_dir(self)
    }

    #[inline]
    pub fn exists(&self) -> bool {
        fs::metadata(self).is_ok()
    }

    #[inline]
    pub fn try_exists(&self) -> io::Result<bool> {
        match fs::metadata(self) {
            Ok(_) => Ok(true),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }

    #[inline]
    pub fn is_file(&self) -> bool {
        fs::metadata(self).map(|m| m.is_file()).unwrap_or(false)
    }

    #[inline]
    pub fn is_dir(&self) -> bool {
        fs::metadata(self).map(|m| m.is_dir()).unwrap_or(false)
    }

    #[inline]
    pub fn is_symlink(&self) -> bool {
        fs::symlink_metadata(self)
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false)
    }
}

pub struct Display<'a> {
    path: &'a Path,
}

impl fmt::Display for Display<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.path.inner.display(), f)
    }
}

impl fmt::Debug for Display<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.path.inner.display(), f)
    }
}

impl fmt::Debug for Path {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.inner, f)
    }
}

impl PartialEq for Path {
    #[inline]
    fn eq(&self, other: &Path) -> bool {
        self.components() == other.components()
    }
}

impl Eq for Path {}

impl PartialOrd for Path {
    #[inline]
    fn partial_cmp(&self, other: &Path) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Path {
    #[inline]
    fn cmp(&self, other: &Path) -> Ordering {
        self.components().cmp(other.components())
    }
}

impl Hash for Path {
    fn hash<H: Hasher>(&self, state: &mut H) {
        // Separators and what they enclose do not count, and the lengths tell `a/b` from `ab`.
        let mut lengths = 0usize;
        for (i, part) in self.as_os_str().as_encoded_bytes().split(|b| *b == b'/').enumerate() {
            if part.is_empty() || (i > 0 && part == b".") {
                continue;
            }
            state.write(part);
            lengths = lengths.wrapping_add(part.len()).rotate_right(2);
        }
        state.write_usize(lengths);
    }
}

impl ToOwned for Path {
    type Owned = PathBuf;

    #[inline]
    fn to_owned(&self) -> PathBuf {
        self.to_path_buf()
    }

    #[inline]
    fn clone_into(&self, target: &mut PathBuf) {
        self.inner.clone_into(&mut target.inner);
    }
}

impl AsRef<Path> for Path {
    #[inline]
    fn as_ref(&self) -> &Path {
        self
    }
}

impl AsRef<OsStr> for Path {
    #[inline]
    fn as_ref(&self) -> &OsStr {
        &self.inner
    }
}

impl AsRef<Path> for str {
    #[inline]
    fn as_ref(&self) -> &Path {
        Path::new(self)
    }
}

impl AsRef<Path> for String {
    #[inline]
    fn as_ref(&self) -> &Path {
        Path::new(self)
    }
}

impl AsRef<Path> for OsStr {
    #[inline]
    fn as_ref(&self) -> &Path {
        Path::new(self)
    }
}

impl AsRef<Path> for OsString {
    #[inline]
    fn as_ref(&self) -> &Path {
        Path::new(self)
    }
}

impl PathBuf {
    #[inline]
    pub const fn new() -> Self {
        Self {
            inner: OsString::new(),
        }
    }

    #[inline]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            inner: OsString::with_capacity(capacity),
        }
    }

    #[inline]
    pub fn as_path(&self) -> &Path {
        Path::new(&self.inner)
    }

    #[inline]
    pub fn into_os_string(self) -> OsString {
        self.inner
    }

    #[inline]
    pub fn as_mut_os_string(&mut self) -> &mut OsString {
        &mut self.inner
    }

    pub fn push<P: AsRef<Path>>(&mut self, path: P) {
        let p = path.as_ref();
        if p.has_root() {
            self.inner.clear();
            self.inner.push(p.as_os_str());
            return;
        }
        let cur = self.inner.as_encoded_bytes();
        if !cur.is_empty() && cur[cur.len() - 1] != b'/' {
            self.inner.push("/");
        }
        self.inner.push(p.as_os_str());
    }

    pub fn pop(&mut self) -> bool {
        match self.parent() {
            Some(parent) => {
                let new_len = parent.as_os_str().len();
                let mut bytes = core::mem::take(&mut self.inner).into_encoded_bytes();
                bytes.truncate(new_len);
                self.inner = OsString::from_vec_internal(bytes);
                true
            }
            None => false,
        }
    }

    pub fn set_file_name<S: AsRef<OsStr>>(&mut self, file_name: S) {
        if self.file_name().is_some() {
            let popped = self.pop();
            debug_assert!(popped);
        }
        self.push(Path::new(file_name.as_ref()));
    }

    pub fn set_extension<S: AsRef<OsStr>>(&mut self, extension: S) -> bool {
        let Some(stem) = self.file_stem() else {
            return false;
        };
        let Some(fname) = self.file_name() else {
            return false;
        };
        let fname_len = fname.len();
        let stem_len = stem.len();
        let trim_len = self.inner.len() - (fname_len - stem_len);
        let mut bytes = core::mem::take(&mut self.inner).into_encoded_bytes();
        bytes.truncate(trim_len);
        let ext = extension.as_ref().as_encoded_bytes();
        if !ext.is_empty() {
            bytes.push(b'.');
            bytes.extend_from_slice(ext);
        }
        self.inner = OsString::from_vec_internal(bytes);
        true
    }

    #[inline]
    pub fn clear(&mut self) {
        self.inner.clear();
    }

    #[inline]
    pub fn capacity(&self) -> usize {
        self.inner.capacity()
    }

    #[inline]
    pub fn reserve(&mut self, additional: usize) {
        self.inner.reserve(additional);
    }

    #[inline]
    pub fn reserve_exact(&mut self, additional: usize) {
        self.inner.reserve_exact(additional);
    }

    #[inline]
    pub fn shrink_to_fit(&mut self) {
        self.inner.shrink_to_fit();
    }

    #[inline]
    pub fn shrink_to(&mut self, min_capacity: usize) {
        self.inner.shrink_to(min_capacity);
    }

    #[inline]
    pub fn into_boxed_path(self) -> Box<Path> {
        let boxed = self.inner.into_boxed_os_str();
        unsafe { Box::from_raw(Box::into_raw(boxed) as *mut Path) }
    }
}

impl Deref for PathBuf {
    type Target = Path;

    #[inline]
    fn deref(&self) -> &Path {
        self.as_path()
    }
}

impl DerefMut for PathBuf {
    #[inline]
    fn deref_mut(&mut self) -> &mut Path {
        let s: &mut OsStr = &mut self.inner;
        unsafe { &mut *(s as *mut OsStr as *mut Path) }
    }
}

impl fmt::Debug for PathBuf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_path(), f)
    }
}

impl PartialEq for PathBuf {
    #[inline]
    fn eq(&self, other: &PathBuf) -> bool {
        self.as_path() == other.as_path()
    }
}

impl Eq for PathBuf {}

impl PartialOrd for PathBuf {
    #[inline]
    fn partial_cmp(&self, other: &PathBuf) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for PathBuf {
    #[inline]
    fn cmp(&self, other: &PathBuf) -> Ordering {
        self.as_path().cmp(other.as_path())
    }
}

impl Hash for PathBuf {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.as_path().hash(state);
    }
}

impl Borrow<Path> for PathBuf {
    #[inline]
    fn borrow(&self) -> &Path {
        self.as_path()
    }
}

impl BorrowMut<Path> for PathBuf {
    #[inline]
    fn borrow_mut(&mut self) -> &mut Path {
        self
    }
}

impl AsRef<Path> for PathBuf {
    #[inline]
    fn as_ref(&self) -> &Path {
        self.as_path()
    }
}

impl AsRef<OsStr> for PathBuf {
    #[inline]
    fn as_ref(&self) -> &OsStr {
        self.inner.as_os_str()
    }
}

impl From<String> for PathBuf {
    #[inline]
    fn from(s: String) -> Self {
        Self {
            inner: OsString::from(s),
        }
    }
}

impl From<OsString> for PathBuf {
    #[inline]
    fn from(s: OsString) -> Self {
        Self { inner: s }
    }
}

impl<T: ?Sized + AsRef<OsStr>> From<&T> for PathBuf {
    #[inline]
    fn from(s: &T) -> Self {
        Self {
            inner: s.as_ref().to_os_string(),
        }
    }
}

impl From<PathBuf> for OsString {
    #[inline]
    fn from(p: PathBuf) -> Self {
        p.inner
    }
}

impl<'a> From<&'a Path> for Cow<'a, Path> {
    #[inline]
    fn from(p: &'a Path) -> Self {
        Cow::Borrowed(p)
    }
}

impl<'a> From<PathBuf> for Cow<'a, Path> {
    #[inline]
    fn from(p: PathBuf) -> Self {
        Cow::Owned(p)
    }
}

impl<P: AsRef<Path>> FromIterator<P> for PathBuf {
    fn from_iter<I: IntoIterator<Item = P>>(iter: I) -> Self {
        let mut buf = PathBuf::new();
        buf.extend(iter);
        buf
    }
}

impl<P: AsRef<Path>> Extend<P> for PathBuf {
    fn extend<I: IntoIterator<Item = P>>(&mut self, iter: I) {
        for p in iter {
            self.push(p);
        }
    }
}
