use crate::ffi::c_void;
use crate::fs::{self, DirEntry, File, FileType, Metadata, OpenOptions, Permissions};
use crate::io::{Error, Result};
use crate::os::unix::io::AsRawFd;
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
    fn ctime(&self) -> i64;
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
        self.accessed()
            .ok()
            .and_then(|t| t.duration_since(crate::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0)
    }
    #[inline]
    fn mtime(&self) -> i64 {
        self.modified()
            .ok()
            .and_then(|t| t.duration_since(crate::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0)
    }
    #[inline]
    fn ctime(&self) -> i64 {
        self.created()
            .ok()
            .and_then(|t| t.duration_since(crate::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0)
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
