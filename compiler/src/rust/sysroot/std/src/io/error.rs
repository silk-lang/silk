use alloc_crate::boxed::Box;
use alloc_crate::string::String;
use core::fmt;

use crate::error::Error as CoreError;
use crate::ffi::c_int;
use crate::sys::unix;

pub type Result<T> = core::result::Result<T, Error>;

#[derive(Copy, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[non_exhaustive]
pub enum ErrorKind {
    NotFound,
    PermissionDenied,
    ConnectionRefused,
    ConnectionReset,
    ConnectionAborted,
    NotConnected,
    AddrInUse,
    AddrNotAvailable,
    BrokenPipe,
    AlreadyExists,
    WouldBlock,
    InvalidInput,
    InvalidData,
    TimedOut,
    WriteZero,
    Interrupted,
    Unsupported,
    UnexpectedEof,
    OutOfMemory,
    IsADirectory,
    NotADirectory,
    DirectoryNotEmpty,
    Other,
}

impl ErrorKind {
    pub(crate) const fn as_str(&self) -> &'static str {
        match *self {
            ErrorKind::NotFound => "entity not found",
            ErrorKind::PermissionDenied => "permission denied",
            ErrorKind::ConnectionRefused => "connection refused",
            ErrorKind::ConnectionReset => "connection reset",
            ErrorKind::ConnectionAborted => "connection aborted",
            ErrorKind::NotConnected => "not connected",
            ErrorKind::AddrInUse => "address in use",
            ErrorKind::AddrNotAvailable => "address not available",
            ErrorKind::BrokenPipe => "broken pipe",
            ErrorKind::AlreadyExists => "entity already exists",
            ErrorKind::WouldBlock => "operation would block",
            ErrorKind::InvalidInput => "invalid input parameter",
            ErrorKind::InvalidData => "invalid data",
            ErrorKind::TimedOut => "timed out",
            ErrorKind::WriteZero => "write zero",
            ErrorKind::Interrupted => "operation interrupted",
            ErrorKind::Unsupported => "unsupported",
            ErrorKind::UnexpectedEof => "unexpected end of file",
            ErrorKind::OutOfMemory => "out of memory",
            ErrorKind::IsADirectory => "is a directory",
            ErrorKind::NotADirectory => "not a directory",
            ErrorKind::DirectoryNotEmpty => "directory not empty",
            ErrorKind::Other => "other error",
        }
    }
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, fmt: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt.write_str(self.as_str())
    }
}

enum Repr {
    Os(i32),
    Simple(ErrorKind),
    SimpleMessage(ErrorKind, &'static str),
    Custom(Box<Custom>),
}

struct Custom {
    kind: ErrorKind,
    error: Box<dyn CoreError + Send + Sync>,
}

pub struct Error {
    repr: Repr,
}

impl Error {
    pub fn new<E>(kind: ErrorKind, error: E) -> Error
    where
        E: Into<Box<dyn CoreError + Send + Sync>>,
    {
        Error {
            repr: Repr::Custom(Box::new(Custom {
                kind,
                error: error.into(),
            })),
        }
    }

    pub fn other<E>(error: E) -> Error
    where
        E: Into<Box<dyn CoreError + Send + Sync>>,
    {
        Self::new(ErrorKind::Other, error)
    }

    #[inline]
    pub const fn from_raw_os_error(code: i32) -> Error {
        Error {
            repr: Repr::Os(code),
        }
    }

    #[inline]
    pub fn last_os_error() -> Error {
        Error::from_raw_os_error(unix::errno())
    }

    #[inline]
    pub fn raw_os_error(&self) -> Option<i32> {
        match self.repr {
            Repr::Os(i) => Some(i),
            _ => None,
        }
    }

    #[inline]
    pub fn get_ref(&self) -> Option<&(dyn CoreError + Send + Sync + 'static)> {
        match self.repr {
            Repr::Custom(ref c) => Some(&*c.error),
            _ => None,
        }
    }

    #[inline]
    pub fn get_mut(&mut self) -> Option<&mut (dyn CoreError + Send + Sync + 'static)> {
        match self.repr {
            Repr::Custom(ref mut c) => Some(&mut *c.error),
            _ => None,
        }
    }

    #[inline]
    pub fn into_inner(self) -> Option<Box<dyn CoreError + Send + Sync>> {
        match self.repr {
            Repr::Custom(c) => Some(Box::into_inner(c).error),
            _ => None,
        }
    }

    pub fn kind(&self) -> ErrorKind {
        match self.repr {
            Repr::Os(code) => decode_os_error_kind(code),
            Repr::Simple(kind) | Repr::SimpleMessage(kind, _) => kind,
            Repr::Custom(ref c) => c.kind,
        }
    }

    #[inline]
    pub(crate) const fn new_const(kind: ErrorKind, message: &'static str) -> Error {
        Error {
            repr: Repr::SimpleMessage(kind, message),
        }
    }
}

pub(crate) fn decode_os_error_kind(errno: c_int) -> ErrorKind {
    match errno {
        unix::ENOENT => ErrorKind::NotFound,
        unix::EACCES | unix::EPERM => ErrorKind::PermissionDenied,
        unix::ECONNREFUSED => ErrorKind::ConnectionRefused,
        unix::ECONNRESET => ErrorKind::ConnectionReset,
        unix::ECONNABORTED => ErrorKind::ConnectionAborted,
        unix::ENOTCONN => ErrorKind::NotConnected,
        unix::EADDRINUSE => ErrorKind::AddrInUse,
        unix::EADDRNOTAVAIL => ErrorKind::AddrNotAvailable,
        unix::EPIPE => ErrorKind::BrokenPipe,
        unix::EEXIST => ErrorKind::AlreadyExists,
        unix::EAGAIN => ErrorKind::WouldBlock,
        unix::EINVAL => ErrorKind::InvalidInput,
        unix::ETIMEDOUT => ErrorKind::TimedOut,
        unix::EINTR => ErrorKind::Interrupted,
        unix::EOPNOTSUPP => ErrorKind::Unsupported,
        unix::ENOMEM => ErrorKind::OutOfMemory,
        unix::EISDIR => ErrorKind::IsADirectory,
        unix::ENOTDIR => ErrorKind::NotADirectory,
        unix::ENOTEMPTY => ErrorKind::DirectoryNotEmpty,
        _ => ErrorKind::Other,
    }
}

impl From<ErrorKind> for Error {
    #[inline]
    fn from(kind: ErrorKind) -> Error {
        Error {
            repr: Repr::Simple(kind),
        }
    }
}

impl fmt::Debug for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.repr {
            Repr::Os(code) => f
                .debug_struct("Os")
                .field("code", &code)
                .field("kind", &decode_os_error_kind(code))
                .finish(),
            Repr::Simple(kind) => f.debug_tuple("Kind").field(&kind).finish(),
            Repr::SimpleMessage(kind, msg) => f
                .debug_struct("Error")
                .field("kind", &kind)
                .field("message", &msg)
                .finish(),
            Repr::Custom(ref c) => f
                .debug_struct("Custom")
                .field("kind", &c.kind)
                .field("error", &c.error)
                .finish(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.repr {
            Repr::Os(code) => {
                let mut buf = [0u8; 128];
                let rc = unsafe {
                    unix::strerror_r(code, buf.as_mut_ptr() as *mut crate::ffi::c_char, buf.len())
                };
                if rc == 0 {
                    let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
                    let msg = String::from_utf8_lossy(&buf[..len]);
                    write!(f, "{} (os error {})", msg, code)
                } else {
                    write!(f, "os error {}", code)
                }
            }
            Repr::Simple(kind) => fmt::Display::fmt(&kind, f),
            Repr::SimpleMessage(_, msg) => f.write_str(msg),
            Repr::Custom(ref c) => fmt::Display::fmt(&c.error, f),
        }
    }
}

impl CoreError for Error {
    fn source(&self) -> Option<&(dyn CoreError + 'static)> {
        match self.repr {
            Repr::Custom(ref c) => c.error.source(),
            _ => None,
        }
    }
}

impl From<alloc_crate::collections::TryReserveError> for Error {
    fn from(e: alloc_crate::collections::TryReserveError) -> Self {
        Error::new(ErrorKind::OutOfMemory, e)
    }
}
