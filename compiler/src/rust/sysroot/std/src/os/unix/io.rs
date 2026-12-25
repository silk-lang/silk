use core::fmt;
use core::marker::PhantomData;
use core::mem::ManuallyDrop;

use crate::ffi::c_int;
use crate::io::{IoSlice, IoSliceMut};
use crate::sys::unix;

pub type RawFd = c_int;

pub trait AsRawFd {
    fn as_raw_fd(&self) -> RawFd;
}

pub trait IntoRawFd {
    fn into_raw_fd(self) -> RawFd;
}

pub trait FromRawFd {
    unsafe fn from_raw_fd(fd: RawFd) -> Self;
}

impl AsRawFd for RawFd {
    #[inline]
    fn as_raw_fd(&self) -> RawFd {
        *self
    }
}

#[derive(Copy, Clone)]
#[repr(transparent)]
pub struct BorrowedFd<'fd> {
    fd: RawFd,
    _marker: PhantomData<&'fd OwnedFd>,
}

impl<'fd> BorrowedFd<'fd> {
    #[inline]
    pub const unsafe fn borrow_raw(fd: RawFd) -> Self {
        Self {
            fd,
            _marker: PhantomData,
        }
    }
}

impl AsRawFd for BorrowedFd<'_> {
    #[inline]
    fn as_raw_fd(&self) -> RawFd {
        self.fd
    }
}

impl fmt::Debug for BorrowedFd<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BorrowedFd").field("fd", &self.fd).finish()
    }
}

#[repr(transparent)]
pub struct OwnedFd {
    fd: RawFd,
}

impl OwnedFd {
    #[inline]
    pub fn try_clone(&self) -> crate::io::Result<Self> {
        let new_fd = unsafe { unix::fcntl(self.fd, unix::F_DUPFD_CLOEXEC, 3 as c_int) };
        if new_fd < 0 {
            Err(crate::io::Error::last_os_error())
        } else {
            Ok(Self { fd: new_fd })
        }
    }
}

impl Drop for OwnedFd {
    #[inline]
    fn drop(&mut self) {
        if self.fd >= 0 {
            unsafe {
                let _ = unix::close(self.fd);
            }
        }
    }
}

impl AsRawFd for OwnedFd {
    #[inline]
    fn as_raw_fd(&self) -> RawFd {
        self.fd
    }
}

impl IntoRawFd for OwnedFd {
    #[inline]
    fn into_raw_fd(self) -> RawFd {
        let me = ManuallyDrop::new(self);
        me.fd
    }
}

/// Writes to an open file.
pub(crate) fn write_fd(fd: RawFd, buf: &[u8]) -> crate::io::Result<usize> {
    let n = unsafe { unix::write(fd, buf.as_ptr() as *const crate::ffi::c_void, buf.len()) };
    if n < 0 { Err(crate::io::Error::last_os_error()) } else { Ok(n as usize) }
}

/// The most buffers that the system takes in one call.
const MAX_BUFS: usize = 1024;

/// Reads into several buffers. An `IoSliceMut` has the layout of the system's `iovec`.
pub(crate) fn read_vectored_fd(fd: RawFd, bufs: &mut [IoSliceMut<'_>]) -> crate::io::Result<usize> {
    let count = bufs.len().min(MAX_BUFS) as crate::ffi::c_int;
    let n = unsafe { unix::readv(fd, bufs.as_ptr() as *const crate::ffi::c_void, count) };
    if n < 0 { Err(crate::io::Error::last_os_error()) } else { Ok(n as usize) }
}

/// Writes several buffers. An `IoSlice` has the layout of the system's `iovec`.
pub(crate) fn write_vectored_fd(fd: RawFd, bufs: &[IoSlice<'_>]) -> crate::io::Result<usize> {
    let count = bufs.len().min(MAX_BUFS) as crate::ffi::c_int;
    let n = unsafe { unix::writev(fd, bufs.as_ptr() as *const crate::ffi::c_void, count) };
    if n < 0 { Err(crate::io::Error::last_os_error()) } else { Ok(n as usize) }
}

impl FromRawFd for OwnedFd {
    #[inline]
    unsafe fn from_raw_fd(fd: RawFd) -> Self {
        Self { fd }
    }
}

impl fmt::Debug for OwnedFd {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OwnedFd").field("fd", &self.fd).finish()
    }
}

pub trait AsFd {
    fn as_fd(&self) -> BorrowedFd<'_>;
}

impl AsFd for OwnedFd {
    #[inline]
    fn as_fd(&self) -> BorrowedFd<'_> {
        unsafe { BorrowedFd::borrow_raw(self.fd) }
    }
}

impl AsFd for crate::fs::File {
    #[inline]
    fn as_fd(&self) -> BorrowedFd<'_> {
        unsafe { BorrowedFd::borrow_raw(self.as_raw_fd()) }
    }
}
