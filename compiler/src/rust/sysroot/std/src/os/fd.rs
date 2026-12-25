//! File descriptors and the types that own or borrow one.

use alloc_crate::boxed::Box;
use alloc_crate::rc::Rc;
use alloc_crate::sync::Arc;

pub use super::unix::io::{AsFd, AsRawFd, BorrowedFd, FromRawFd, IntoRawFd, OwnedFd, RawFd};
use crate::fs::File;
use crate::io::{self, Stderr, StderrLock, Stdin, StdinLock, Stdout, StdoutLock};
use crate::process::{ChildStderr, ChildStdin, ChildStdout, Stdio};
use crate::sys::unix;

impl BorrowedFd<'_> {
    /// Another descriptor of the same file.
    pub fn try_clone_to_owned(&self) -> io::Result<OwnedFd> {
        let fd = unsafe { unix::fcntl(self.as_raw_fd(), unix::F_DUPFD_CLOEXEC, 3) };
        if fd < 0 { Err(io::Error::last_os_error()) } else { Ok(unsafe { OwnedFd::from_raw_fd(fd) }) }
    }
}

impl AsFd for BorrowedFd<'_> {
    #[inline]
    fn as_fd(&self) -> BorrowedFd<'_> {
        *self
    }
}

impl IntoRawFd for RawFd {
    #[inline]
    fn into_raw_fd(self) -> RawFd {
        self
    }
}

impl FromRawFd for RawFd {
    #[inline]
    unsafe fn from_raw_fd(fd: RawFd) -> RawFd {
        fd
    }
}

macro_rules! forward {
    ($($ty:ty;)*) => {$(
        impl<T: AsFd + ?Sized> AsFd for $ty {
            #[inline]
            fn as_fd(&self) -> BorrowedFd<'_> {
                (**self).as_fd()
            }
        }
    )*};
}
forward! {
    &T;
    &mut T;
    Box<T>;
    Rc<T>;
    Arc<T>;
}

macro_rules! forward_raw {
    ($($ty:ty;)*) => {$(
        impl<T: AsRawFd> AsRawFd for $ty {
            #[inline]
            fn as_raw_fd(&self) -> RawFd {
                (**self).as_raw_fd()
            }
        }
    )*};
}
forward_raw! {
    Box<T>;
    Rc<T>;
    Arc<T>;
}

macro_rules! standard_stream {
    ($($ty:ty, $fd:ident;)*) => {$(
        impl AsRawFd for $ty {
            #[inline]
            fn as_raw_fd(&self) -> RawFd {
                unix::$fd
            }
        }

        impl AsFd for $ty {
            #[inline]
            fn as_fd(&self) -> BorrowedFd<'_> {
                unsafe { BorrowedFd::borrow_raw(unix::$fd) }
            }
        }
    )*};
}
standard_stream! {
    Stdin, STDIN_FILENO;
    StdinLock<'_>, STDIN_FILENO;
    Stdout, STDOUT_FILENO;
    StdoutLock<'_>, STDOUT_FILENO;
    Stderr, STDERR_FILENO;
    StderrLock<'_>, STDERR_FILENO;
}

macro_rules! owns_fd {
    ($ty:ty) => {
        impl From<$ty> for OwnedFd {
            #[inline]
            fn from(file: $ty) -> OwnedFd {
                unsafe { OwnedFd::from_raw_fd(file.into_raw_fd()) }
            }
        }

        impl From<OwnedFd> for $ty {
            #[inline]
            fn from(fd: OwnedFd) -> Self {
                unsafe { Self::from_raw_fd(fd.into_raw_fd()) }
            }
        }
    };
}
owns_fd! { File }
owns_fd! { ChildStdin }
owns_fd! { ChildStdout }
owns_fd! { ChildStderr }

macro_rules! as_fd {
    ($($ty:ident)*) => {$(
        impl AsFd for $ty {
            #[inline]
            fn as_fd(&self) -> BorrowedFd<'_> {
                unsafe { BorrowedFd::borrow_raw(self.as_raw_fd()) }
            }
        }
    )*};
}
as_fd! { ChildStdin ChildStdout ChildStderr }

impl From<OwnedFd> for Stdio {
    #[inline]
    fn from(fd: OwnedFd) -> Stdio {
        unsafe { Stdio::from_raw_fd(fd.into_raw_fd()) }
    }
}

impl From<Stdout> for Stdio {
    fn from(_: Stdout) -> Stdio {
        Stdio::inherit_fd(unix::STDOUT_FILENO)
    }
}

impl From<Stderr> for Stdio {
    fn from(_: Stderr) -> Stdio {
        Stdio::inherit_fd(unix::STDERR_FILENO)
    }
}
