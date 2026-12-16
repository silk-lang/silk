use alloc_crate::boxed::Box;
use alloc_crate::string::String;
use alloc_crate::vec::Vec;
use core::fmt;
use core::mem::ManuallyDrop;

use crate::ffi::{c_char, c_int, c_void, CStr, CString, OsStr, OsString};
use crate::io::{self, Error, ErrorKind, IoSlice, IoSliceMut, Read, Result, Seek, SeekFrom, Write};
use crate::os::unix::io::{AsRawFd, FromRawFd, IntoRawFd, RawFd};
use crate::path::{Path, PathBuf};
use crate::sys::unix;
use crate::time::SystemTime;

#[cfg(target_os = "linux")]
const STAT_BUF_SIZE: usize = 160;
#[cfg(target_os = "macos")]
const STAT_BUF_SIZE: usize = 160;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct FileType {
    mode: u32,
}

impl FileType {
    #[inline]
    pub fn is_dir(&self) -> bool {
        (self.mode & unix::S_IFMT) == unix::S_IFDIR
    }

    #[inline]
    pub fn is_file(&self) -> bool {
        (self.mode & unix::S_IFMT) == unix::S_IFREG
    }

    #[inline]
    pub fn is_symlink(&self) -> bool {
        (self.mode & unix::S_IFMT) == unix::S_IFLNK
    }

    #[inline]
    pub(crate) fn mode(&self) -> u32 {
        self.mode
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Permissions {
    mode: u32,
}

impl Permissions {
    #[inline]
    pub fn readonly(&self) -> bool {
        (self.mode & 0o222) == 0
    }

    #[inline]
    pub fn set_readonly(&mut self, readonly: bool) {
        if readonly {
            self.mode &= !0o222;
        } else {
            self.mode |= 0o222;
        }
    }

    #[inline]
    pub(crate) fn from_mode_raw(mode: u32) -> Self {
        Self { mode }
    }

    #[inline]
    pub(crate) fn mode_raw(&self) -> u32 {
        self.mode
    }
}

#[derive(Clone)]
pub struct Metadata {
    dev: u64,
    ino: u64,
    mode: u32,
    nlink: u64,
    uid: u32,
    gid: u32,
    rdev: u64,
    size: u64,
    atime_sec: i64,
    atime_nsec: i64,
    mtime_sec: i64,
    mtime_nsec: i64,
    ctime_sec: i64,
    ctime_nsec: i64,
    blksize: u64,
    blocks: u64,
}

#[inline]
unsafe fn read_unaligned_u32(buf: &[u8], off: usize) -> u32 {
    unsafe { core::ptr::read_unaligned(buf.as_ptr().add(off) as *const u32) }
}

#[cfg(target_os = "macos")]
#[inline]
unsafe fn read_unaligned_u16(buf: &[u8], off: usize) -> u16 {
    unsafe { core::ptr::read_unaligned(buf.as_ptr().add(off) as *const u16) }
}

#[inline]
unsafe fn read_unaligned_u64(buf: &[u8], off: usize) -> u64 {
    unsafe { core::ptr::read_unaligned(buf.as_ptr().add(off) as *const u64) }
}

#[inline]
unsafe fn read_unaligned_i64(buf: &[u8], off: usize) -> i64 {
    unsafe { core::ptr::read_unaligned(buf.as_ptr().add(off) as *const i64) }
}

fn decode_stat_buf(buf: &[u8; STAT_BUF_SIZE]) -> Metadata {
    unsafe {
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        {
            let sz = read_unaligned_i64(buf, 48);
            Metadata {
                dev: read_unaligned_u64(buf, 0),
                ino: read_unaligned_u64(buf, 8),
                nlink: read_unaligned_u64(buf, 16),
                mode: read_unaligned_u32(buf, 24),
                uid: read_unaligned_u32(buf, 28),
                gid: read_unaligned_u32(buf, 32),
                rdev: read_unaligned_u64(buf, 40),
                size: if sz < 0 { 0 } else { sz as u64 },
                blksize: read_unaligned_u64(buf, 56),
                blocks: read_unaligned_u64(buf, 64),
                atime_sec: read_unaligned_i64(buf, 72),
                atime_nsec: read_unaligned_i64(buf, 80),
                mtime_sec: read_unaligned_i64(buf, 88),
                mtime_nsec: read_unaligned_i64(buf, 96),
                ctime_sec: read_unaligned_i64(buf, 104),
                ctime_nsec: read_unaligned_i64(buf, 112),
            }
        }
        #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
        {
            let sz = read_unaligned_i64(buf, 48);
            Metadata {
                dev: read_unaligned_u64(buf, 0),
                ino: read_unaligned_u64(buf, 8),
                mode: read_unaligned_u32(buf, 16),
                nlink: read_unaligned_u32(buf, 20) as u64,
                uid: read_unaligned_u32(buf, 24),
                gid: read_unaligned_u32(buf, 28),
                rdev: read_unaligned_u64(buf, 32),
                size: if sz < 0 { 0 } else { sz as u64 },
                blksize: read_unaligned_u32(buf, 56) as u64,
                blocks: read_unaligned_u64(buf, 64),
                atime_sec: read_unaligned_i64(buf, 72),
                atime_nsec: read_unaligned_i64(buf, 80),
                mtime_sec: read_unaligned_i64(buf, 88),
                mtime_nsec: read_unaligned_i64(buf, 96),
                ctime_sec: read_unaligned_i64(buf, 104),
                ctime_nsec: read_unaligned_i64(buf, 112),
            }
        }
        #[cfg(target_os = "macos")]
        {
            let sz = read_unaligned_i64(buf, 96);
            Metadata {
                dev: read_unaligned_u32(buf, 0) as u64,
                mode: read_unaligned_u16(buf, 4) as u32,
                nlink: read_unaligned_u16(buf, 6) as u64,
                ino: read_unaligned_u64(buf, 8),
                uid: read_unaligned_u32(buf, 16),
                gid: read_unaligned_u32(buf, 20),
                rdev: read_unaligned_u32(buf, 24) as u64,
                atime_sec: read_unaligned_i64(buf, 32),
                atime_nsec: read_unaligned_i64(buf, 40),
                mtime_sec: read_unaligned_i64(buf, 48),
                mtime_nsec: read_unaligned_i64(buf, 56),
                ctime_sec: read_unaligned_i64(buf, 64),
                ctime_nsec: read_unaligned_i64(buf, 72),
                size: if sz < 0 { 0 } else { sz as u64 },
                blocks: read_unaligned_u64(buf, 104),
                blksize: read_unaligned_u32(buf, 112) as u64,
            }
        }
    }
}

impl Metadata {
    #[inline]
    pub fn file_type(&self) -> FileType {
        FileType { mode: self.mode }
    }

    #[inline]
    pub fn is_dir(&self) -> bool {
        self.file_type().is_dir()
    }

    #[inline]
    pub fn is_file(&self) -> bool {
        self.file_type().is_file()
    }

    #[inline]
    pub fn is_symlink(&self) -> bool {
        self.file_type().is_symlink()
    }

    #[inline]
    pub fn len(&self) -> u64 {
        self.size
    }

    #[inline]
    pub fn permissions(&self) -> Permissions {
        Permissions {
            mode: self.mode & 0o7777,
        }
    }

    #[inline]
    pub fn modified(&self) -> Result<SystemTime> {
        Ok(SystemTime::from_unix_secs_nanos(self.mtime_sec, self.mtime_nsec))
    }

    #[inline]
    pub fn accessed(&self) -> Result<SystemTime> {
        Ok(SystemTime::from_unix_secs_nanos(self.atime_sec, self.atime_nsec))
    }

    #[inline]
    pub fn created(&self) -> Result<SystemTime> {
        Ok(SystemTime::from_unix_secs_nanos(self.ctime_sec, self.ctime_nsec))
    }

    #[inline]
    pub(crate) fn raw_dev(&self) -> u64 {
        self.dev
    }
    #[inline]
    pub(crate) fn raw_ino(&self) -> u64 {
        self.ino
    }
    #[inline]
    pub(crate) fn raw_mode(&self) -> u32 {
        self.mode
    }
    #[inline]
    pub(crate) fn raw_nlink(&self) -> u64 {
        self.nlink
    }
    #[inline]
    pub(crate) fn raw_uid(&self) -> u32 {
        self.uid
    }
    #[inline]
    pub(crate) fn raw_gid(&self) -> u32 {
        self.gid
    }
    #[inline]
    pub(crate) fn raw_rdev(&self) -> u64 {
        self.rdev
    }
    #[inline]
    pub(crate) fn raw_blksize(&self) -> u64 {
        self.blksize
    }
    #[inline]
    pub(crate) fn raw_blocks(&self) -> u64 {
        self.blocks
    }
}

impl fmt::Debug for Metadata {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Metadata")
            .field("file_type", &self.file_type())
            .field("is_dir", &self.is_dir())
            .field("is_file", &self.is_file())
            .field("len", &self.len())
            .finish()
    }
}

pub(crate) fn cstr_from_path(p: &Path) -> Result<CString> {
    CString::new(p.as_os_str().as_encoded_bytes())
        .map_err(|_| Error::new_const(ErrorKind::InvalidInput, "file name contained an unexpected NUL byte"))
}

#[derive(Clone, Debug)]
pub struct OpenOptions {
    read: bool,
    write: bool,
    append: bool,
    truncate: bool,
    create: bool,
    create_new: bool,
    custom_flags: c_int,
    mode: u32,
}

impl OpenOptions {
    #[must_use]
    pub fn new() -> OpenOptions {
        OpenOptions {
            read: false,
            write: false,
            append: false,
            truncate: false,
            create: false,
            create_new: false,
            custom_flags: 0,
            mode: 0o666,
        }
    }

    pub fn read(&mut self, read: bool) -> &mut Self {
        self.read = read;
        self
    }

    pub fn write(&mut self, write: bool) -> &mut Self {
        self.write = write;
        self
    }

    pub fn append(&mut self, append: bool) -> &mut Self {
        self.append = append;
        self
    }

    pub fn truncate(&mut self, truncate: bool) -> &mut Self {
        self.truncate = truncate;
        self
    }

    pub fn create(&mut self, create: bool) -> &mut Self {
        self.create = create;
        self
    }

    pub fn create_new(&mut self, create_new: bool) -> &mut Self {
        self.create_new = create_new;
        self
    }

    pub(crate) fn set_mode(&mut self, mode: u32) -> &mut Self {
        self.mode = mode;
        self
    }

    pub(crate) fn set_custom_flags(&mut self, flags: c_int) -> &mut Self {
        self.custom_flags = flags;
        self
    }

    fn get_access_mode(&self) -> Result<c_int> {
        match (self.read, self.write, self.append) {
            (true, false, false) => Ok(unix::O_RDONLY),
            (false, true, false) => Ok(unix::O_WRONLY),
            (true, true, false) => Ok(unix::O_RDWR),
            (false, _, true) => Ok(unix::O_WRONLY | unix::O_APPEND),
            (true, _, true) => Ok(unix::O_RDWR | unix::O_APPEND),
            (false, false, false) => Err(Error::from_raw_os_error(unix::EINVAL)),
        }
    }

    fn get_creation_mode(&self) -> Result<c_int> {
        match (self.write, self.append) {
            (true, false) => {}
            (false, false) => {
                if self.truncate || self.create || self.create_new {
                    return Err(Error::from_raw_os_error(unix::EINVAL));
                }
            }
            (_, true) => {
                if self.truncate && !self.create_new {
                    return Err(Error::from_raw_os_error(unix::EINVAL));
                }
            }
        }
        Ok(match (self.create, self.truncate, self.create_new) {
            (false, false, false) => 0,
            (true, false, false) => unix::O_CREAT,
            (false, true, false) => unix::O_TRUNC,
            (true, true, false) => unix::O_CREAT | unix::O_TRUNC,
            (_, _, true) => unix::O_CREAT | unix::O_EXCL,
        })
    }

    pub fn open<P: AsRef<Path>>(&self, path: P) -> Result<File> {
        let c_path = cstr_from_path(path.as_ref())?;
        let flags = self.get_access_mode()?
            | self.get_creation_mode()?
            | unix::O_CLOEXEC
            | self.custom_flags;
        loop {
            let fd = unsafe { unix::open(c_path.as_ptr(), flags, self.mode as c_int) };
            if fd >= 0 {
                return Ok(File { fd });
            }
            let e = Error::last_os_error();
            if e.kind() != ErrorKind::Interrupted {
                return Err(e);
            }
        }
    }
}

impl Default for OpenOptions {
    fn default() -> Self {
        Self::new()
    }
}

pub struct File {
    fd: RawFd,
}

impl File {
    #[inline]
    pub fn open<P: AsRef<Path>>(path: P) -> Result<File> {
        OpenOptions::new().read(true).open(path)
    }

    #[inline]
    pub fn create<P: AsRef<Path>>(path: P) -> Result<File> {
        OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(path)
    }

    #[inline]
    pub fn create_new<P: AsRef<Path>>(path: P) -> Result<File> {
        OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(path)
    }

    #[inline]
    pub fn options() -> OpenOptions {
        OpenOptions::new()
    }

    pub fn sync_all(&self) -> Result<()> {
        loop {
            if unsafe { unix::fsync(self.fd) } == 0 {
                return Ok(());
            }
            let e = Error::last_os_error();
            if e.kind() != ErrorKind::Interrupted {
                return Err(e);
            }
        }
    }

    pub fn sync_data(&self) -> Result<()> {
        loop {
            #[cfg(target_os = "linux")]
            let rc = unsafe { unix::fdatasync(self.fd) };
            #[cfg(not(target_os = "linux"))]
            let rc = unsafe { unix::fsync(self.fd) };
            if rc == 0 {
                return Ok(());
            }
            let e = Error::last_os_error();
            if e.kind() != ErrorKind::Interrupted {
                return Err(e);
            }
        }
    }

    pub fn set_len(&self, size: u64) -> Result<()> {
        let len = i64::try_from(size).map_err(|_| Error::from_raw_os_error(unix::EINVAL))?;
        loop {
            if unsafe { unix::ftruncate(self.fd, len) } == 0 {
                return Ok(());
            }
            let e = Error::last_os_error();
            if e.kind() != ErrorKind::Interrupted {
                return Err(e);
            }
        }
    }

    pub fn metadata(&self) -> Result<Metadata> {
        let mut buf = [0u8; STAT_BUF_SIZE];
        if unsafe { unix::fstat(self.fd, buf.as_mut_ptr() as *mut c_void) } != 0 {
            return Err(Error::last_os_error());
        }
        Ok(decode_stat_buf(&buf))
    }

    pub fn try_clone(&self) -> Result<File> {
        let new_fd = unsafe { unix::fcntl(self.fd, unix::F_DUPFD_CLOEXEC, 0 as c_int) };
        if new_fd < 0 {
            Err(Error::last_os_error())
        } else {
            Ok(File { fd: new_fd })
        }
    }

    pub fn set_permissions(&self, perm: Permissions) -> Result<()> {
        let _ = perm;
        Err(Error::new_const(
            ErrorKind::Unsupported,
            "File::set_permissions requires fchmod",
        ))
    }
}

impl Drop for File {
    #[inline]
    fn drop(&mut self) {
        if self.fd >= 0 {
            unsafe {
                let _ = unix::close(self.fd);
            }
        }
    }
}

impl Read for File {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        <&File as Read>::read(&mut &*self, buf)
    }

    fn read_to_end(&mut self, buf: &mut Vec<u8>) -> Result<usize> {
        <&File as Read>::read_to_end(&mut &*self, buf)
    }

    fn read_to_string(&mut self, buf: &mut String) -> Result<usize> {
        <&File as Read>::read_to_string(&mut &*self, buf)
    }
}

impl Read for &File {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let n = unsafe { unix::read(self.fd, buf.as_mut_ptr() as *mut c_void, buf.len()) };
        if n < 0 {
            Err(Error::last_os_error())
        } else {
            Ok(n as usize)
        }
    }
}

impl Write for File {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        <&File as Write>::write(&mut &*self, buf)
    }

    fn flush(&mut self) -> Result<()> {
        Ok(())
    }
}

impl Write for &File {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let n = unsafe { unix::write(self.fd, buf.as_ptr() as *const c_void, buf.len()) };
        if n < 0 {
            Err(Error::last_os_error())
        } else {
            Ok(n as usize)
        }
    }

    fn flush(&mut self) -> Result<()> {
        Ok(())
    }
}

impl Seek for File {
    fn seek(&mut self, pos: SeekFrom) -> Result<u64> {
        <&File as Seek>::seek(&mut &*self, pos)
    }
}

impl Seek for &File {
    fn seek(&mut self, pos: SeekFrom) -> Result<u64> {
        let (whence, offset) = match pos {
            SeekFrom::Start(n) => (
                unix::SEEK_SET,
                i64::try_from(n).map_err(|_| Error::from_raw_os_error(unix::EINVAL))?,
            ),
            SeekFrom::End(n) => (unix::SEEK_END, n),
            SeekFrom::Current(n) => (unix::SEEK_CUR, n),
        };
        let r = unsafe { unix::lseek(self.fd, offset, whence) };
        if r < 0 {
            Err(Error::last_os_error())
        } else {
            Ok(r as u64)
        }
    }
}

impl fmt::Debug for File {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("File").field("fd", &self.fd).finish()
    }
}

impl AsRawFd for File {
    #[inline]
    fn as_raw_fd(&self) -> RawFd {
        self.fd
    }
}

impl IntoRawFd for File {
    #[inline]
    fn into_raw_fd(self) -> RawFd {
        let me = ManuallyDrop::new(self);
        me.fd
    }
}

impl FromRawFd for File {
    #[inline]
    unsafe fn from_raw_fd(fd: RawFd) -> File {
        File { fd }
    }
}

pub fn read<P: AsRef<Path>>(path: P) -> Result<Vec<u8>> {
    let mut f = File::open(path)?;
    let size = f.metadata().map(|m| m.len() as usize).unwrap_or(0);
    let mut bytes = Vec::with_capacity(size);
    f.read_to_end(&mut bytes)?;
    Ok(bytes)
}

pub fn read_to_string<P: AsRef<Path>>(path: P) -> Result<String> {
    let mut f = File::open(path)?;
    let size = f.metadata().map(|m| m.len() as usize).unwrap_or(0);
    let mut s = String::with_capacity(size);
    f.read_to_string(&mut s)?;
    Ok(s)
}

pub fn write<P: AsRef<Path>, C: AsRef<[u8]>>(path: P, contents: C) -> Result<()> {
    let mut f = File::create(path)?;
    f.write_all(contents.as_ref())
}

pub fn copy<P: AsRef<Path>, Q: AsRef<Path>>(from: P, to: Q) -> Result<u64> {
    let mut reader = File::open(from)?;
    let mut writer = File::create(to)?;
    io::copy(&mut reader, &mut writer)
}

pub fn create_dir<P: AsRef<Path>>(path: P) -> Result<()> {
    DirBuilder::new().create(path)
}

pub fn create_dir_all<P: AsRef<Path>>(path: P) -> Result<()> {
    DirBuilder::new().recursive(true).create(path)
}

pub fn remove_file<P: AsRef<Path>>(path: P) -> Result<()> {
    let c_path = cstr_from_path(path.as_ref())?;
    if unsafe { unix::unlink(c_path.as_ptr()) } == 0 {
        Ok(())
    } else {
        Err(Error::last_os_error())
    }
}

pub fn remove_dir<P: AsRef<Path>>(path: P) -> Result<()> {
    let c_path = cstr_from_path(path.as_ref())?;
    if unsafe { unix::rmdir(c_path.as_ptr()) } == 0 {
        Ok(())
    } else {
        Err(Error::last_os_error())
    }
}

pub fn remove_dir_all<P: AsRef<Path>>(path: P) -> Result<()> {
    let path = path.as_ref();
    let meta = symlink_metadata(path)?;
    if meta.is_dir() {
        remove_dir_all_inner(path)
    } else {
        remove_file(path)
    }
}

fn remove_dir_all_inner(path: &Path) -> Result<()> {
    for entry in read_dir(path)? {
        let entry = entry?;
        let ft = entry.file_type()?;
        let child = entry.path();
        if ft.is_dir() {
            remove_dir_all_inner(&child)?;
        } else {
            match remove_file(&child) {
                Ok(()) => {}
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
    }
    match remove_dir(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

pub fn rename<P: AsRef<Path>, Q: AsRef<Path>>(from: P, to: Q) -> Result<()> {
    let c_from = cstr_from_path(from.as_ref())?;
    let c_to = cstr_from_path(to.as_ref())?;
    if unsafe { unix::rename(c_from.as_ptr(), c_to.as_ptr()) } == 0 {
        Ok(())
    } else {
        Err(Error::last_os_error())
    }
}

pub fn hard_link<P: AsRef<Path>, Q: AsRef<Path>>(original: P, link: Q) -> Result<()> {
    let c_orig = cstr_from_path(original.as_ref())?;
    let c_link = cstr_from_path(link.as_ref())?;
    if unsafe { unix::link(c_orig.as_ptr(), c_link.as_ptr()) } == 0 {
        Ok(())
    } else {
        Err(Error::last_os_error())
    }
}

pub fn metadata<P: AsRef<Path>>(path: P) -> Result<Metadata> {
    let c_path = cstr_from_path(path.as_ref())?;
    let mut buf = [0u8; STAT_BUF_SIZE];
    if unsafe { unix::stat(c_path.as_ptr(), buf.as_mut_ptr() as *mut c_void) } != 0 {
        return Err(Error::last_os_error());
    }
    Ok(decode_stat_buf(&buf))
}

pub fn symlink_metadata<P: AsRef<Path>>(path: P) -> Result<Metadata> {
    let c_path = cstr_from_path(path.as_ref())?;
    let mut buf = [0u8; STAT_BUF_SIZE];
    if unsafe { unix::lstat(c_path.as_ptr(), buf.as_mut_ptr() as *mut c_void) } != 0 {
        return Err(Error::last_os_error());
    }
    Ok(decode_stat_buf(&buf))
}

pub fn set_permissions<P: AsRef<Path>>(path: P, perm: Permissions) -> Result<()> {
    let c_path = cstr_from_path(path.as_ref())?;
    if unsafe { unix::chmod(c_path.as_ptr(), perm.mode) } == 0 {
        Ok(())
    } else {
        Err(Error::last_os_error())
    }
}

pub fn canonicalize<P: AsRef<Path>>(path: P) -> Result<PathBuf> {
    let c_path = cstr_from_path(path.as_ref())?;
    let ptr = unsafe { unix::realpath(c_path.as_ptr(), core::ptr::null_mut()) };
    if ptr.is_null() {
        return Err(Error::last_os_error());
    }
    let bytes = unsafe {
        let len = unix::strlen(ptr);
        let slice = core::slice::from_raw_parts(ptr as *const u8, len);
        let v = Vec::from(slice);
        unix::free(ptr as *mut c_void);
        v
    };
    Ok(PathBuf::from(OsString::from_vec_internal(bytes)))
}

pub fn read_link<P: AsRef<Path>>(path: P) -> Result<PathBuf> {
    let c_path = cstr_from_path(path.as_ref())?;
    let mut buf = alloc_crate::vec![0u8; 256];
    loop {
        let n = unsafe {
            unix::readlink(
                c_path.as_ptr(),
                buf.as_mut_ptr() as *mut c_char,
                buf.len(),
            )
        };
        if n < 0 {
            return Err(Error::last_os_error());
        }
        let n = n as usize;
        if n < buf.len() {
            buf.truncate(n);
            return Ok(PathBuf::from(OsString::from_vec_internal(buf)));
        }
        let new_len = buf.len().checked_mul(2).ok_or_else(|| Error::from_raw_os_error(unix::ENOMEM))?;
        buf.resize(new_len, 0);
    }
}

pub struct DirBuilder {
    mode: u32,
    recursive: bool,
}

impl DirBuilder {
    #[must_use]
    pub fn new() -> DirBuilder {
        DirBuilder {
            mode: 0o777,
            recursive: false,
        }
    }

    pub fn recursive(&mut self, recursive: bool) -> &mut Self {
        self.recursive = recursive;
        self
    }

    pub fn create<P: AsRef<Path>>(&self, path: P) -> Result<()> {
        self._create(path.as_ref())
    }

    fn _create(&self, path: &Path) -> Result<()> {
        if self.recursive {
            self.create_dir_all(path)
        } else {
            self.create_one(path)
        }
    }

    fn create_one(&self, path: &Path) -> Result<()> {
        let c_path = cstr_from_path(path)?;
        if unsafe { unix::mkdir(c_path.as_ptr(), self.mode) } == 0 {
            Ok(())
        } else {
            Err(Error::last_os_error())
        }
    }

    fn create_dir_all(&self, path: &Path) -> Result<()> {
        if path == Path::new("") {
            return Ok(());
        }
        match self.create_one(path) {
            Ok(()) => return Ok(()),
            Err(ref e) if e.kind() == ErrorKind::NotFound => {}
            Err(_) if path.is_dir() => return Ok(()),
            Err(e) => return Err(e),
        }
        match path.parent() {
            Some(p) => self.create_dir_all(p)?,
            None => {
                return Err(Error::new_const(
                    ErrorKind::Other,
                    "failed to create whole tree",
                ));
            }
        }
        match self.create_one(path) {
            Ok(()) => Ok(()),
            Err(_) if path.is_dir() => Ok(()),
            Err(e) => Err(e),
        }
    }
}

impl Default for DirBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for DirBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DirBuilder")
            .field("mode", &self.mode)
            .field("recursive", &self.recursive)
            .finish()
    }
}

pub fn read_dir<P: AsRef<Path>>(path: P) -> Result<ReadDir> {
    let path = path.as_ref();
    let c_path = cstr_from_path(path)?;
    let dirp = unsafe { unix::opendir(c_path.as_ptr()) };
    if dirp.is_null() {
        Err(Error::last_os_error())
    } else {
        Ok(ReadDir {
            dirp,
            root: path.to_path_buf(),
            end_of_stream: false,
        })
    }
}

pub struct ReadDir {
    dirp: *mut c_void,
    root: PathBuf,
    end_of_stream: bool,
}

unsafe impl Send for ReadDir {}
unsafe impl Sync for ReadDir {}

impl Drop for ReadDir {
    fn drop(&mut self) {
        if !self.dirp.is_null() {
            unsafe {
                let _ = unix::closedir(self.dirp);
            }
            self.dirp = core::ptr::null_mut();
        }
    }
}

impl fmt::Debug for ReadDir {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ReadDir").field("root", &self.root).finish()
    }
}

pub struct DirEntry {
    path: PathBuf,
    file_name: OsString,
    d_type: u8,
    ino: u64,
}

impl DirEntry {
    #[inline]
    pub fn path(&self) -> PathBuf {
        self.path.clone()
    }

    #[inline]
    pub fn file_name(&self) -> OsString {
        self.file_name.clone()
    }

    #[inline]
    pub fn metadata(&self) -> Result<Metadata> {
        symlink_metadata(&self.path)
    }

    pub fn file_type(&self) -> Result<FileType> {
        let mode = match self.d_type {
            unix::DT_FIFO => unix::S_IFIFO,
            unix::DT_CHR => unix::S_IFCHR,
            unix::DT_DIR => unix::S_IFDIR,
            unix::DT_BLK => unix::S_IFBLK,
            unix::DT_REG => unix::S_IFREG,
            unix::DT_LNK => unix::S_IFLNK,
            unix::DT_SOCK => unix::S_IFSOCK,
            _ => return self.metadata().map(|m| m.file_type()),
        };
        Ok(FileType { mode })
    }

    #[inline]
    pub(crate) fn raw_ino(&self) -> u64 {
        self.ino
    }
}

impl fmt::Debug for DirEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("DirEntry").field(&self.path).finish()
    }
}

impl Iterator for ReadDir {
    type Item = Result<DirEntry>;

    fn next(&mut self) -> Option<Result<DirEntry>> {
        if self.end_of_stream || self.dirp.is_null() {
            return None;
        }
        loop {
            unix::set_errno(0);
            let ent = unsafe { unix::readdir(self.dirp) };
            if ent.is_null() {
                self.end_of_stream = true;
                let err = unix::errno();
                if err != 0 {
                    return Some(Err(Error::from_raw_os_error(err)));
                }
                return None;
            }

            #[cfg(target_os = "linux")]
            let (ino, d_type, name_ptr) = unsafe {
                let ino = core::ptr::read_unaligned(ent as *const u64);
                let d_type = *ent.add(18);
                let name_ptr = ent.add(19) as *const c_char;
                (ino, d_type, name_ptr)
            };
            #[cfg(target_os = "macos")]
            let (ino, d_type, name_ptr) = unsafe {
                let ino = core::ptr::read_unaligned(ent as *const u64);
                let d_type = *ent.add(20);
                let name_ptr = ent.add(21) as *const c_char;
                (ino, d_type, name_ptr)
            };

            let name_bytes = unsafe { CStr::from_ptr(name_ptr).to_bytes() };
            if name_bytes == b"." || name_bytes == b".." {
                continue;
            }
            let file_name = OsString::from_vec_internal(Vec::from(name_bytes));
            let path = self.root.join(OsStr::from_bytes_internal(name_bytes));
            return Some(Ok(DirEntry {
                path,
                file_name,
                d_type,
                ino,
            }));
        }
    }
}

// Keep unused imports silent if any platform doesn't use them
const _: () = {
    let _ = core::mem::size_of::<Box<[u8]>>();
    let _ = core::mem::size_of::<IoSlice<'_>>();
    let _ = core::mem::size_of::<IoSliceMut<'_>>();
};
