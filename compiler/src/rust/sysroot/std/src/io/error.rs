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
    HostUnreachable,
    NetworkUnreachable,
    ConnectionAborted,
    NotConnected,
    AddrInUse,
    AddrNotAvailable,
    NetworkDown,
    BrokenPipe,
    AlreadyExists,
    WouldBlock,
    NotADirectory,
    IsADirectory,
    DirectoryNotEmpty,
    ReadOnlyFilesystem,
    FilesystemLoop,
    StaleNetworkFileHandle,
    InvalidInput,
    InvalidData,
    TimedOut,
    WriteZero,
    StorageFull,
    NotSeekable,
    QuotaExceeded,
    FileTooLarge,
    ResourceBusy,
    ExecutableFileBusy,
    Deadlock,
    CrossesDevices,
    TooManyLinks,
    InvalidFilename,
    ArgumentListTooLong,
    Interrupted,
    Unsupported,
    UnexpectedEof,
    OutOfMemory,
    InProgress,
    TooManyOpenFiles,
    InputOutputError,
    Other,
    #[doc(hidden)]
    Uncategorized,
}

impl ErrorKind {
    pub(crate) const fn as_str(&self) -> &'static str {
        match *self {
            ErrorKind::NotFound => "entity not found",
            ErrorKind::PermissionDenied => "permission denied",
            ErrorKind::ConnectionRefused => "connection refused",
            ErrorKind::ConnectionReset => "connection reset",
            ErrorKind::HostUnreachable => "host unreachable",
            ErrorKind::NetworkUnreachable => "network unreachable",
            ErrorKind::ConnectionAborted => "connection aborted",
            ErrorKind::NotConnected => "not connected",
            ErrorKind::AddrInUse => "address in use",
            ErrorKind::AddrNotAvailable => "address not available",
            ErrorKind::NetworkDown => "network down",
            ErrorKind::BrokenPipe => "broken pipe",
            ErrorKind::AlreadyExists => "entity already exists",
            ErrorKind::WouldBlock => "operation would block",
            ErrorKind::NotADirectory => "not a directory",
            ErrorKind::IsADirectory => "is a directory",
            ErrorKind::DirectoryNotEmpty => "directory not empty",
            ErrorKind::ReadOnlyFilesystem => "read-only filesystem or storage medium",
            ErrorKind::FilesystemLoop => "filesystem loop or indirection limit (e.g. symlink loop)",
            ErrorKind::StaleNetworkFileHandle => "stale network file handle",
            ErrorKind::InvalidInput => "invalid input parameter",
            ErrorKind::InvalidData => "invalid data",
            ErrorKind::TimedOut => "timed out",
            ErrorKind::WriteZero => "write zero",
            ErrorKind::StorageFull => "no storage space",
            ErrorKind::NotSeekable => "seek on unseekable file",
            ErrorKind::QuotaExceeded => "quota exceeded",
            ErrorKind::FileTooLarge => "file too large",
            ErrorKind::ResourceBusy => "resource busy",
            ErrorKind::ExecutableFileBusy => "executable file busy",
            ErrorKind::Deadlock => "deadlock",
            ErrorKind::CrossesDevices => "cross-device link or rename",
            ErrorKind::TooManyLinks => "too many links",
            ErrorKind::InvalidFilename => "invalid filename",
            ErrorKind::ArgumentListTooLong => "argument list too long",
            ErrorKind::Interrupted => "operation interrupted",
            ErrorKind::Unsupported => "unsupported",
            ErrorKind::UnexpectedEof => "unexpected end of file",
            ErrorKind::OutOfMemory => "out of memory",
            ErrorKind::InProgress => "in progress",
            ErrorKind::TooManyOpenFiles => "too many open files",
            ErrorKind::InputOutputError => "input/output error",
            ErrorKind::Other => "other error",
            ErrorKind::Uncategorized => "uncategorized error",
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

    /// The custom error as an `E`, or this error back when it holds none.
    pub fn downcast<E>(self) -> core::result::Result<E, Self>
    where
        E: CoreError + Send + Sync + 'static,
    {
        match self.repr {
            Repr::Custom(c) if c.error.is::<E>() => match c.error.downcast::<E>() {
                Ok(error) => Ok(Box::into_inner(error)),
                Err(_) => unreachable!(),
            },
            repr => Err(Error { repr }),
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

/// The system's text for an error number.
fn os_error_text(code: i32) -> String {
    let mut buf = [0u8; 128];
    unsafe {
        let _ = unix::strerror_r(code, buf.as_mut_ptr() as *mut crate::ffi::c_char, buf.len());
    }
    let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    String::from_utf8_lossy(&buf[..len]).into_owned()
}

pub(crate) fn decode_os_error_kind(errno: c_int) -> ErrorKind {
    match errno {
        unix::E2BIG => ErrorKind::ArgumentListTooLong,
        unix::EADDRINUSE => ErrorKind::AddrInUse,
        unix::EADDRNOTAVAIL => ErrorKind::AddrNotAvailable,
        unix::EBUSY => ErrorKind::ResourceBusy,
        unix::ECONNABORTED => ErrorKind::ConnectionAborted,
        unix::ECONNREFUSED => ErrorKind::ConnectionRefused,
        unix::ECONNRESET => ErrorKind::ConnectionReset,
        unix::EDEADLK => ErrorKind::Deadlock,
        unix::EDQUOT => ErrorKind::QuotaExceeded,
        unix::EEXIST => ErrorKind::AlreadyExists,
        unix::EFBIG => ErrorKind::FileTooLarge,
        unix::EHOSTUNREACH => ErrorKind::HostUnreachable,
        unix::EINTR => ErrorKind::Interrupted,
        unix::EINVAL => ErrorKind::InvalidInput,
        unix::EISDIR => ErrorKind::IsADirectory,
        unix::ELOOP => ErrorKind::FilesystemLoop,
        unix::ENOENT => ErrorKind::NotFound,
        unix::ENOMEM => ErrorKind::OutOfMemory,
        unix::ENOSPC => ErrorKind::StorageFull,
        unix::EMLINK => ErrorKind::TooManyLinks,
        unix::ENAMETOOLONG => ErrorKind::InvalidFilename,
        unix::ENETDOWN => ErrorKind::NetworkDown,
        unix::ENETUNREACH => ErrorKind::NetworkUnreachable,
        unix::ENOTCONN => ErrorKind::NotConnected,
        unix::ENOTDIR => ErrorKind::NotADirectory,
        unix::ENOTEMPTY => ErrorKind::DirectoryNotEmpty,
        unix::EPIPE => ErrorKind::BrokenPipe,
        unix::EROFS => ErrorKind::ReadOnlyFilesystem,
        unix::ESPIPE => ErrorKind::NotSeekable,
        unix::ESTALE => ErrorKind::StaleNetworkFileHandle,
        unix::ETIMEDOUT => ErrorKind::TimedOut,
        unix::ETXTBSY => ErrorKind::ExecutableFileBusy,
        unix::EXDEV => ErrorKind::CrossesDevices,
        unix::EINPROGRESS => ErrorKind::InProgress,
        unix::EMFILE | unix::ENFILE => ErrorKind::TooManyOpenFiles,
        unix::EIO => ErrorKind::InputOutputError,
        unix::EACCES | unix::EPERM => ErrorKind::PermissionDenied,
        unix::ENOSYS | unix::EOPNOTSUPP => ErrorKind::Unsupported,
        unix::EAGAIN => ErrorKind::WouldBlock,
        _ => ErrorKind::Uncategorized,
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
                .field("message", &os_error_text(code))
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
            Repr::Os(code) => write!(f, "{} (os error {})", os_error_text(code), code),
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

    #[allow(deprecated)]
    fn description(&self) -> &str {
        match self.repr {
            Repr::Os(..) | Repr::Simple(..) => self.kind().as_str(),
            Repr::SimpleMessage(_, msg) => msg,
            Repr::Custom(ref c) => c.error.description(),
        }
    }
}

impl From<alloc_crate::collections::TryReserveError> for Error {
    fn from(_: alloc_crate::collections::TryReserveError) -> Self {
        ErrorKind::OutOfMemory.into()
    }
}

impl From<alloc_crate::ffi::NulError> for Error {
    fn from(_: alloc_crate::ffi::NulError) -> Self {
        Error::new_const(ErrorKind::InvalidInput, "data provided contains a nul byte")
    }
}
