use crate::ffi::c_void;
use crate::fs::{self, DirBuilder, DirEntry, File, FileType, Metadata, OpenOptions, Permissions};
use crate::io::{Error, ErrorKind, Result};
use crate::os::unix::io::{AsFd, AsRawFd};
use crate::path::Path;
use crate::sys::unix;

pub trait MetadataExt {
    fn dev(&self) -> u64;
    fn ino(&self) -> u64;
    fn mode(&self) -> u32;
    fn nlink(&self) -> u64;
    fn uid(&self) -> u32;
    fn gid(&self) -> u32;
    fn rdev(&self) -> u64;
    fn size(&self) -> u64;
    fn atime(&self) -> i64;
    fn mtime(&self) -> i64;
    fn atime_nsec(&self) -> i64;
    fn mtime_nsec(&self) -> i64;
    fn ctime(&self) -> i64;
    fn ctime_nsec(&self) -> i64;
    fn blksize(&self) -> u64;
    fn blocks(&self) -> u64;
}

impl MetadataExt for Metadata {
    #[inline]
    fn dev(&self) -> u64 {
        self.raw_dev()
    }
    #[inline]
    fn ino(&self) -> u64 {
        self.raw_ino()
    }
    #[inline]
    fn mode(&self) -> u32 {
        self.raw_mode()
    }
    #[inline]
    fn nlink(&self) -> u64 {
        self.raw_nlink()
    }
    #[inline]
    fn uid(&self) -> u32 {
        self.raw_uid()
    }
    #[inline]
    fn gid(&self) -> u32 {
        self.raw_gid()
    }
    #[inline]
    fn rdev(&self) -> u64 {
        self.raw_rdev()
    }
    #[inline]
    fn size(&self) -> u64 {
        self.len()
    }
    #[inline]
    fn atime(&self) -> i64 {
        self.raw_times()[0].0
    }
    #[inline]
    fn atime_nsec(&self) -> i64 {
        self.raw_times()[0].1
    }
    #[inline]
    fn mtime(&self) -> i64 {
        self.raw_times()[1].0
    }
    #[inline]
    fn mtime_nsec(&self) -> i64 {
        self.raw_times()[1].1
    }
    #[inline]
    fn ctime(&self) -> i64 {
        self.raw_times()[2].0
    }
    #[inline]
    fn ctime_nsec(&self) -> i64 {
        self.raw_times()[2].1
    }
    #[inline]
    fn blksize(&self) -> u64 {
        self.raw_blksize()
    }
    #[inline]
    fn blocks(&self) -> u64 {
        self.raw_blocks()
    }
}

pub trait PermissionsExt {
    fn mode(&self) -> u32;
    fn set_mode(&mut self, mode: u32);
    fn from_mode(mode: u32) -> Self;
}

impl PermissionsExt for Permissions {
    #[inline]
    fn mode(&self) -> u32 {
        self.mode_raw()
    }

    #[inline]
    fn set_mode(&mut self, mode: u32) {
        *self = Permissions::from_mode_raw(mode);
    }

    #[inline]
    fn from_mode(mode: u32) -> Self {
        Permissions::from_mode_raw(mode)
    }
}

pub trait FileTypeExt {
    fn is_block_device(&self) -> bool;
    fn is_char_device(&self) -> bool;
    fn is_fifo(&self) -> bool;
    fn is_socket(&self) -> bool;
}

impl FileTypeExt for FileType {
    #[inline]
    fn is_block_device(&self) -> bool {
        (self.mode() & unix::S_IFMT) == unix::S_IFBLK
    }
    #[inline]
    fn is_char_device(&self) -> bool {
        (self.mode() & unix::S_IFMT) == unix::S_IFCHR
    }
    #[inline]
    fn is_fifo(&self) -> bool {
        (self.mode() & unix::S_IFMT) == unix::S_IFIFO
    }
    #[inline]
    fn is_socket(&self) -> bool {
        (self.mode() & unix::S_IFMT) == unix::S_IFSOCK
    }
}

pub trait OpenOptionsExt {
    fn mode(&mut self, mode: u32) -> &mut Self;
    fn custom_flags(&mut self, flags: i32) -> &mut Self;
}

impl OpenOptionsExt for OpenOptions {
    #[inline]
    fn mode(&mut self, mode: u32) -> &mut Self {
        self.set_mode(mode)
    }

    #[inline]
    fn custom_flags(&mut self, flags: i32) -> &mut Self {
        self.set_custom_flags(flags)
    }
}

pub trait DirEntryExt {
    fn ino(&self) -> u64;
}

impl DirEntryExt for DirEntry {
    #[inline]
    fn ino(&self) -> u64 {
        self.raw_ino()
    }
}

pub trait FileExt {
    fn read_at(&self, buf: &mut [u8], offset: u64) -> Result<usize>;
    fn write_at(&self, buf: &[u8], offset: u64) -> Result<usize>;

    /// Fills `buf` with the bytes at `offset`.
    fn read_exact_at(&self, mut buf: &mut [u8], mut offset: u64) -> Result<()> {
        while !buf.is_empty() {
            match self.read_at(buf, offset) {
                Ok(0) => return Err(Error::new_const(ErrorKind::UnexpectedEof, "failed to fill whole buffer")),
                Ok(n) => {
                    buf = &mut buf[n..];
                    offset += n as u64;
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    /// Writes all of `buf` at `offset`.
    fn write_all_at(&self, mut buf: &[u8], mut offset: u64) -> Result<()> {
        while !buf.is_empty() {
            match self.write_at(buf, offset) {
                Ok(0) => return Err(Error::new_const(ErrorKind::WriteZero, "failed to write whole buffer")),
                Ok(n) => {
                    buf = &buf[n..];
                    offset += n as u64;
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }
}

impl FileExt for File {
    fn read_at(&self, buf: &mut [u8], offset: u64) -> Result<usize> {
        let off = i64::try_from(offset).map_err(|_| Error::from_raw_os_error(unix::EINVAL))?;
        let n = unsafe {
            unix::pread(
                self.as_raw_fd(),
                buf.as_mut_ptr() as *mut c_void,
                buf.len(),
                off,
            )
        };
        if n < 0 {
            Err(Error::last_os_error())
        } else {
            Ok(n as usize)
        }
    }

    fn write_at(&self, buf: &[u8], offset: u64) -> Result<usize> {
        let off = i64::try_from(offset).map_err(|_| Error::from_raw_os_error(unix::EINVAL))?;
        let n = unsafe {
            unix::pwrite(
                self.as_raw_fd(),
                buf.as_ptr() as *const c_void,
                buf.len(),
                off,
            )
        };
        if n < 0 {
            Err(Error::last_os_error())
        } else {
            Ok(n as usize)
        }
    }
}

pub fn symlink<P: AsRef<Path>, Q: AsRef<Path>>(original: P, link: Q) -> Result<()> {
    let c_orig = fs::cstr_from_path(original.as_ref())?;
    let c_link = fs::cstr_from_path(link.as_ref())?;
    if unsafe { unix::symlink(c_orig.as_ptr(), c_link.as_ptr()) } == 0 {
        Ok(())
    } else {
        Err(Error::last_os_error())
    }
}

/// Options of unix for making a directory.
pub trait DirBuilderExt {
    /// Sets the mode of new directories.
    fn mode(&mut self, mode: u32) -> &mut Self;
}

impl DirBuilderExt for DirBuilder {
    #[inline]
    fn mode(&mut self, mode: u32) -> &mut DirBuilder {
        self.set_mode(mode)
    }
}

fn check(result: crate::ffi::c_int) -> Result<()> {
    if result == 0 { Ok(()) } else { Err(Error::last_os_error()) }
}

/// Changes the owner and group of a file, and leaves what is `None`.
pub fn chown<P: AsRef<Path>>(dir: P, uid: Option<u32>, gid: Option<u32>) -> Result<()> {
    let path = fs::cstr_from_path(dir.as_ref())?;
    check(unsafe { unix::chown(path.as_ptr(), uid.unwrap_or(u32::MAX), gid.unwrap_or(u32::MAX)) })
}

/// Like `chown` for an open file.
pub fn fchown<F: AsFd>(fd: F, uid: Option<u32>, gid: Option<u32>) -> Result<()> {
    check(unsafe { unix::fchown(fd.as_fd().as_raw_fd(), uid.unwrap_or(u32::MAX), gid.unwrap_or(u32::MAX)) })
}

/// Like `chown` for a symbolic link itself.
pub fn lchown<P: AsRef<Path>>(dir: P, uid: Option<u32>, gid: Option<u32>) -> Result<()> {
    let path = fs::cstr_from_path(dir.as_ref())?;
    check(unsafe { unix::lchown(path.as_ptr(), uid.unwrap_or(u32::MAX), gid.unwrap_or(u32::MAX)) })
}

/// Makes `dir` the root directory of this process.
pub fn chroot<P: AsRef<Path>>(dir: P) -> Result<()> {
    let path = fs::cstr_from_path(dir.as_ref())?;
    check(unsafe { unix::chroot(path.as_ptr()) })
}
