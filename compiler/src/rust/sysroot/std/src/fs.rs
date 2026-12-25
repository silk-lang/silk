use alloc_crate::boxed::Box;
use alloc_crate::string::String;
use alloc_crate::vec::Vec;
use core::fmt;
use core::hash::{Hash, Hasher};
use core::mem::ManuallyDrop;

use crate::ffi::{c_char, c_int, c_void, CStr, CString, OsStr, OsString};
use crate::io::{self, Error, ErrorKind, IoSlice, IoSliceMut, Read, Result, Seek, SeekFrom, Write};
use crate::os::unix::io::{AsRawFd, FromRawFd, IntoRawFd, OwnedFd, RawFd};
use crate::path::{Path, PathBuf};
use crate::sys::unix;
use crate::time::SystemTime;

#[cfg(target_os = "linux")]
const STAT_BUF_SIZE: usize = 160;
#[cfg(target_os = "macos")]
const STAT_BUF_SIZE: usize = 160;

#[derive(Copy, Clone)]
pub struct FileType {
    mode: u32,
}

// Only the kind counts: the permissions are not part of the type.
impl PartialEq for FileType {
    fn eq(&self, other: &FileType) -> bool {
        self.mode & unix::S_IFMT == other.mode & unix::S_IFMT
    }
}

impl Eq for FileType {}

impl Hash for FileType {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (self.mode & unix::S_IFMT).hash(state);
    }
}

impl fmt::Debug for FileType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FileType")
            .field("is_file", &self.is_file())
            .field("is_dir", &self.is_dir())
            .field("is_symlink", &self.is_symlink())
            .finish_non_exhaustive()
    }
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

#[derive(Clone, PartialEq, Eq)]
pub struct Permissions {
    mode: u32,
}

/// The mode of a file, shown as a number and like `ls -l` does.
struct FilePermissions {
    mode: u32,
}

impl fmt::Debug for Permissions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Permissions").field(&FilePermissions { mode: self.mode }).finish()
    }
}

impl fmt::Debug for FilePermissions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        struct Mode(u32);
        impl fmt::Debug for Mode {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                let mode = self.0;
                write!(f, "0o{mode:06o}")?;
                let kind = match mode & unix::S_IFMT {
                    unix::S_IFDIR => 'd',
                    unix::S_IFBLK => 'b',
                    unix::S_IFCHR => 'c',
                    unix::S_IFLNK => 'l',
                    unix::S_IFIFO => 'p',
                    unix::S_IFREG => '-',
                    _ => return Ok(()),
                };
                write!(f, " ({kind}")?;
                for (shift, special, set, unset) in [(6, 0o4000, 's', 'S'), (3, 0o2000, 's', 'S'), (0, 0o1000, 't', 'T')] {
                    let bits = mode >> shift;
                    let execute = match (bits & 1 != 0, mode & special != 0) {
                        (true, true) => set,
                        (false, true) => unset,
                        (true, false) => 'x',
                        (false, false) => '-',
                    };
                    let read = if bits & 4 != 0 { 'r' } else { '-' };
                    let write = if bits & 2 != 0 { 'w' } else { '-' };
                    write!(f, "{read}{write}{execute}")?;
                }
                f.write_str(")")
            }
        }
        f.debug_struct("FilePermissions").field("mode", &Mode(self.mode)).finish()
    }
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
    birth: Option<(i64, i64)>,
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
                birth: None,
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
                birth: None,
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
                birth: Some((read_unaligned_i64(buf, 80), read_unaligned_i64(buf, 88))),
                size: if sz < 0 { 0 } else { sz as u64 },
                blocks: read_unaligned_u64(buf, 104),
                blksize: read_unaligned_u32(buf, 112) as u64,
            }
        }
    }
}

/// Reads the metadata of `path`, or of the open file `fd` when it is empty.
#[cfg(target_os = "linux")]
fn read_metadata(fd: c_int, path: &CStr, follow: bool) -> Result<Metadata> {
    const AT_EMPTY_PATH: c_int = 0x1000;
    const STATX_BASIC_AND_BIRTH: u32 = 0xfff;
    let mut flags = if follow { 0 } else { AT_SYMLINK_NOFOLLOW };
    if fd >= 0 {
        flags |= AT_EMPTY_PATH;
    }
    let mut buf = [0u8; 256];
    let result = unsafe {
        unix::statx(fd, path.as_ptr(), flags, STATX_BASIC_AND_BIRTH, buf.as_mut_ptr() as *mut c_void)
    };
    if result != 0 {
        let e = Error::last_os_error();
        // Old kernels lack the call.
        if e.raw_os_error() != Some(unix::ENOSYS) {
            return Err(e);
        }
        let mut buf = [0u8; STAT_BUF_SIZE];
        let out = buf.as_mut_ptr() as *mut c_void;
        let result = unsafe {
            if fd >= 0 {
                unix::fstat(fd, out)
            } else if follow {
                unix::stat(path.as_ptr(), out)
            } else {
                unix::lstat(path.as_ptr(), out)
            }
        };
        return if result == 0 { Ok(decode_stat_buf(&buf)) } else { Err(Error::last_os_error()) };
    }
    let word = |at: usize| unsafe { read_unaligned_u32(&buf, at) };
    let long = |at: usize| unsafe { read_unaligned_u64(&buf, at) };
    let time = |at: usize| (long(at) as i64, word(at + 8) as i64);
    let device = |at: usize| {
        let (major, minor) = (word(at) as u64, word(at + 4) as u64);
        (major & 0xffff_f000) << 32 | (major & 0xfff) << 8 | (minor & 0xffff_ff00) << 12 | minor & 0xff
    };
    const STATX_BTIME: u32 = 0x800;
    let ((atime_sec, atime_nsec), (mtime_sec, mtime_nsec), (ctime_sec, ctime_nsec)) = (time(64), time(112), time(96));
    Ok(Metadata {
        dev: device(136),
        ino: long(32),
        mode: word(28) & 0xffff,
        nlink: word(16) as u64,
        uid: word(20),
        gid: word(24),
        rdev: device(128),
        size: long(40),
        atime_sec,
        atime_nsec,
        mtime_sec,
        mtime_nsec,
        ctime_sec,
        ctime_nsec,
        birth: if word(0) & STATX_BTIME != 0 { Some(time(80)) } else { None },
        blksize: word(4) as u64,
        blocks: long(48),
    })
}

/// Reads the metadata of `path`, or of the open file `fd` when it is empty.
#[cfg(target_os = "macos")]
fn read_metadata(fd: c_int, path: &CStr, follow: bool) -> Result<Metadata> {
    let mut buf = [0u8; STAT_BUF_SIZE];
    let out = buf.as_mut_ptr() as *mut c_void;
    let result = unsafe {
        if fd >= 0 {
            unix::fstat(fd, out)
        } else if follow {
            unix::stat(path.as_ptr(), out)
        } else {
            unix::lstat(path.as_ptr(), out)
        }
    };
    if result == 0 { Ok(decode_stat_buf(&buf)) } else { Err(Error::last_os_error()) }
}

/// The directory that relative paths start from.
#[cfg(target_os = "linux")]
const AT_SYMLINK_NOFOLLOW: c_int = 0x100;
#[cfg(not(target_os = "linux"))]
const AT_SYMLINK_NOFOLLOW: c_int = 0x20;

#[cfg(target_os = "linux")]
const AT_FDCWD: c_int = -100;
#[cfg(target_os = "macos")]
const AT_FDCWD: c_int = -2;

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
            mode: self.mode,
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
        match self.birth {
            Some((sec, nsec)) => Ok(SystemTime::from_unix_secs_nanos(sec, nsec)),
            None => {
                Err(Error::new_const(ErrorKind::Unsupported, "creation time is not available for the filesystem"))
            }
        }
    }

    #[inline]
    pub(crate) fn raw_times(&self) -> [(i64, i64); 3] {
        [
            (self.atime_sec, self.atime_nsec),
            (self.mtime_sec, self.mtime_nsec),
            (self.ctime_sec, self.ctime_nsec),
        ]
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
            .field("permissions", &self.permissions())
            .field("len", &self.len())
            .field("modified", &self.modified())
            .field("accessed", &self.accessed())
            .field("created", &self.created())
            .finish_non_exhaustive()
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

fn invalid_input(message: &'static str) -> Error {
    Error::new(ErrorKind::InvalidInput, message)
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
            (false, false, false) if self.create || self.create_new || self.truncate => {
                Err(invalid_input("creating or truncating a file requires write or append access"))
            }
            (false, false, false) => {
                Err(invalid_input("must specify at least one of read, write, or append access"))
            }
        }
    }

    fn get_creation_mode(&self) -> Result<c_int> {
        match (self.write, self.append) {
            (true, false) => {}
            (false, false) => {
                if self.truncate || self.create || self.create_new {
                    return Err(invalid_input(
                        "creating or truncating a file requires write or append access",
                    ));
                }
            }
            (_, true) => {
                if self.truncate && !self.create_new {
                    return Err(invalid_input("append and truncate cannot both be enabled"));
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
        read_metadata(self.fd, c"", true)
    }

    pub fn try_clone(&self) -> Result<File> {
        let new_fd = unsafe { unix::fcntl(self.fd, unix::F_DUPFD_CLOEXEC, 3 as c_int) };
        if new_fd < 0 {
            Err(Error::last_os_error())
        } else {
            Ok(File { fd: new_fd })
        }
    }

    pub fn set_permissions(&self, perm: Permissions) -> Result<()> {
        if unsafe { unix::fchmod(self.fd, perm.mode) } == 0 {
            Ok(())
        } else {
            Err(Error::last_os_error())
        }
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

    fn read_vectored(&mut self, bufs: &mut [IoSliceMut<'_>]) -> Result<usize> {
        crate::os::unix::io::read_vectored_fd(self.fd, bufs)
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

    fn read_vectored(&mut self, bufs: &mut [IoSliceMut<'_>]) -> Result<usize> {
        crate::os::unix::io::read_vectored_fd(self.fd, bufs)
    }
}

impl Write for File {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        <&File as Write>::write(&mut &*self, buf)
    }

    fn write_vectored(&mut self, bufs: &[IoSlice<'_>]) -> Result<usize> {
        crate::os::unix::io::write_vectored_fd(self.fd, bufs)
    }

    #[inline]
    fn __is_write_vectored(&self) -> bool {
        true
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

    fn write_vectored(&mut self, bufs: &[IoSlice<'_>]) -> Result<usize> {
        crate::os::unix::io::write_vectored_fd(self.fd, bufs)
    }

    #[inline]
    fn __is_write_vectored(&self) -> bool {
        true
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
        let mut out = f.debug_struct("File");
        out.field("fd", &self.fd);
        #[cfg(target_os = "linux")]
        if let Ok(path) = read_link(alloc_crate::format!("/proc/self/fd/{}", self.fd)) {
            out.field("path", &path);
        }
        let mode = unsafe { unix::fcntl(self.fd, unix::F_GETFL) };
        if mode >= 0 {
            let access = mode & 3;
            out.field("read", &(access != unix::O_WRONLY)).field("write", &(access != unix::O_RDONLY));
        }
        out.finish()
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

impl File {
    pub(crate) fn from_owned(fd: OwnedFd) -> Self {
        unsafe { Self::from_raw_fd(fd.into_raw_fd()) }
    }
}

impl FromRawFd for File {
    #[inline]
    unsafe fn from_raw_fd(fd: RawFd) -> File {
        File { fd }
    }
}

/// Why a file was not locked.
pub enum TryLockError {
    /// An error of the system.
    Error(Error),
    /// Another handle holds the lock.
    WouldBlock,
}

impl core::error::Error for TryLockError {}

impl fmt::Debug for TryLockError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TryLockError::Error(e) => e.fmt(f),
            TryLockError::WouldBlock => "WouldBlock".fmt(f),
        }
    }
}

impl fmt::Display for TryLockError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TryLockError::Error(_) => f.write_str("lock acquisition failed due to I/O error"),
            TryLockError::WouldBlock => {
                f.write_str("lock acquisition failed because the operation would block")
            }
        }
    }
}

impl From<TryLockError> for Error {
    fn from(err: TryLockError) -> Error {
        match err {
            TryLockError::Error(e) => e,
            TryLockError::WouldBlock => ErrorKind::WouldBlock.into(),
        }
    }
}

/// The times to set for a file.
#[derive(Copy, Clone, Debug, Default)]
pub struct FileTimes {
    accessed: Option<SystemTime>,
    modified: Option<SystemTime>,
}

impl FileTimes {
    /// Leaves all times as they are.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the time of the last access.
    pub fn set_accessed(mut self, t: SystemTime) -> Self {
        self.accessed = Some(t);
        self
    }

    /// Sets the time of the last change.
    pub fn set_modified(mut self, t: SystemTime) -> Self {
        self.modified = Some(t);
        self
    }

    fn raw(&self) -> Result<[unix::Timespec; 2]> {
        let one = |t: Option<SystemTime>| match t {
            Some(t) => Ok(t.to_timespec()),
            None => Ok::<_, Error>(unix::Timespec { tv_sec: 0, tv_nsec: unix::UTIME_OMIT }),
        };
        Ok([one(self.accessed)?, one(self.modified)?])
    }
}

const LOCK_SH: c_int = 1;
const LOCK_EX: c_int = 2;
const LOCK_NB: c_int = 4;
const LOCK_UN: c_int = 8;

impl File {
    fn flock(&self, operation: c_int) -> Result<()> {
        if unsafe { unix::flock(self.fd, operation) } == 0 { Ok(()) } else { Err(Error::last_os_error()) }
    }

    fn try_flock(&self, operation: c_int) -> core::result::Result<(), TryLockError> {
        self.flock(operation | LOCK_NB).map_err(|e| match e.kind() {
            ErrorKind::WouldBlock => TryLockError::WouldBlock,
            _ => TryLockError::Error(e),
        })
    }

    /// Waits until no other handle holds a lock, and locks the file.
    pub fn lock(&self) -> Result<()> {
        self.flock(LOCK_EX)
    }

    /// Waits until no other handle holds an exclusive lock, and takes a shared one.
    pub fn lock_shared(&self) -> Result<()> {
        self.flock(LOCK_SH)
    }

    /// Locks the file if no other handle holds a lock.
    pub fn try_lock(&self) -> core::result::Result<(), TryLockError> {
        self.try_flock(LOCK_EX)
    }

    /// Takes a shared lock if no other handle holds an exclusive one.
    pub fn try_lock_shared(&self) -> core::result::Result<(), TryLockError> {
        self.try_flock(LOCK_SH)
    }

    /// Gives the lock back, which closing the file does too.
    pub fn unlock(&self) -> Result<()> {
        self.flock(LOCK_UN)
    }

    /// Sets the times of the file.
    pub fn set_times(&self, times: FileTimes) -> Result<()> {
        let raw = times.raw()?;
        if unsafe { unix::futimens(self.fd, raw.as_ptr()) } == 0 { Ok(()) } else { Err(Error::last_os_error()) }
    }

    /// Sets the time of the last change.
    #[inline]
    pub fn set_modified(&self, time: SystemTime) -> Result<()> {
        self.set_times(FileTimes::new().set_modified(time))
    }
}

/// Whether the path leads to something that exists, or an error if that cannot be told.
#[inline]
pub fn exists<P: AsRef<Path>>(path: P) -> Result<bool> {
    path.as_ref().try_exists()
}

/// Makes a symbolic link.
#[deprecated(since = "1.1.0", note = "replaced with std::os::unix::fs::symlink and std::os::windows::fs::{symlink_file, symlink_dir}", suggestion = "std::os::unix::fs::symlink")]
pub fn soft_link<P: AsRef<Path>, Q: AsRef<Path>>(original: P, link: Q) -> Result<()> {
    crate::os::unix::fs::symlink(original, link)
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
    let meta = reader.metadata()?;
    if !meta.is_file() {
        return Err(Error::new(
            io::ErrorKind::InvalidInput,
            "the source path is neither a regular file nor a symlink to a regular file",
        ));
    }
    let perm = meta.permissions();
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    crate::os::unix::fs::OpenOptionsExt::mode(&mut options, crate::os::unix::fs::PermissionsExt::mode(&perm));
    let mut writer = options.open(to)?;
    // The mode given to `open` holds only for a new file, and only below the umask.
    if writer.metadata()?.is_file() {
        writer.set_permissions(perm)?;
    }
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
    read_metadata(AT_FDCWD, &c_path, true)
}

pub fn symlink_metadata<P: AsRef<Path>>(path: P) -> Result<Metadata> {
    let c_path = cstr_from_path(path.as_ref())?;
    read_metadata(AT_FDCWD, &c_path, false)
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

    pub(crate) fn set_mode(&mut self, mode: u32) -> &mut Self {
        self.mode = mode;
        self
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
        // Only the path, like rustc's.
        f.debug_tuple("ReadDir").field(&self.root).finish()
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

fn set_path_times(path: &Path, times: FileTimes, flags: c_int) -> Result<()> {
    let path = cstr_from_path(path)?;
    let raw = times.raw()?;
    if unsafe { unix::utimensat(AT_FDCWD, path.as_ptr(), raw.as_ptr(), flags) } == 0 {
        Ok(())
    } else {
        Err(Error::last_os_error())
    }
}

/// Sets the times of what `path` leads to.
pub fn set_times<P: AsRef<Path>>(path: P, times: FileTimes) -> Result<()> {
    set_path_times(path.as_ref(), times, 0)
}

/// Sets the times of `path` itself, also when it is a symbolic link.
pub fn set_times_nofollow<P: AsRef<Path>>(path: P, times: FileTimes) -> Result<()> {
    set_path_times(path.as_ref(), times, AT_SYMLINK_NOFOLLOW)
}
