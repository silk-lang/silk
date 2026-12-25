//! Anonymous pipes.

use core::fmt;

use crate::fs::File;
use crate::io::{Error, IoSlice, IoSliceMut, Read, Result, Write};
use crate::os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, IntoRawFd, OwnedFd, RawFd};
use crate::sys::unix;

/// The two ends of a new pipe: what is written to the second one is read from the first.
pub fn pipe() -> Result<(PipeReader, PipeWriter)> {
    let mut fds = [0; 2];
    unsafe {
        if unix::pipe(fds.as_mut_ptr()) != 0 {
            return Err(Error::last_os_error());
        }
        for fd in fds {
            let _ = unix::fcntl(fd, unix::F_SETFD, unix::FD_CLOEXEC);
        }
        Ok((PipeReader(File::from_raw_fd(fds[0])), PipeWriter(File::from_raw_fd(fds[1]))))
    }
}

/// The reading end of a pipe.
pub struct PipeReader(File);

/// The writing end of a pipe.
pub struct PipeWriter(File);

macro_rules! pipe_end {
    ($($name:ident)*) => {$(
        impl $name {
            /// Another handle of the same end.
            pub fn try_clone(&self) -> Result<Self> {
                Ok($name(self.0.try_clone()?))
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_tuple(stringify!($name)).field(&self.0.as_fd()).finish()
            }
        }

        impl AsFd for $name {
            fn as_fd(&self) -> BorrowedFd<'_> {
                self.0.as_fd()
            }
        }

        impl AsRawFd for $name {
            fn as_raw_fd(&self) -> RawFd {
                self.0.as_raw_fd()
            }
        }

        impl IntoRawFd for $name {
            fn into_raw_fd(self) -> RawFd {
                self.0.into_raw_fd()
            }
        }

        impl FromRawFd for $name {
            unsafe fn from_raw_fd(fd: RawFd) -> Self {
                $name(File::from_raw_fd(fd))
            }
        }

        impl From<$name> for OwnedFd {
            fn from(pipe: $name) -> Self {
                pipe.0.into()
            }
        }

        impl From<OwnedFd> for $name {
            fn from(fd: OwnedFd) -> Self {
                $name(fd.into())
            }
        }

        impl From<$name> for crate::process::Stdio {
            fn from(pipe: $name) -> Self {
                pipe.0.into()
            }
        }
    )*};
}
pipe_end! { PipeReader PipeWriter }

impl Read for &PipeReader {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        (&self.0).read(buf)
    }

    fn read_vectored(&mut self, bufs: &mut [IoSliceMut<'_>]) -> Result<usize> {
        (&self.0).read_vectored(bufs)
    }
}

impl Read for PipeReader {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        self.0.read(buf)
    }

    fn read_vectored(&mut self, bufs: &mut [IoSliceMut<'_>]) -> Result<usize> {
        self.0.read_vectored(bufs)
    }
}

impl Write for &PipeWriter {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        (&self.0).write(buf)
    }

    fn flush(&mut self) -> Result<()> {
        Ok(())
    }

    fn write_vectored(&mut self, bufs: &[IoSlice<'_>]) -> Result<usize> {
        (&self.0).write_vectored(bufs)
    }
}

impl Write for PipeWriter {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        self.0.write(buf)
    }

    fn flush(&mut self) -> Result<()> {
        Ok(())
    }

    fn write_vectored(&mut self, bufs: &[IoSlice<'_>]) -> Result<usize> {
        self.0.write_vectored(bufs)
    }
}
