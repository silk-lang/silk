//! Sockets that connect processes of one machine.

#[cfg(target_os = "linux")]
use alloc_crate::vec::Vec;
use core::ascii;
use core::fmt;
use core::time::Duration;

use crate::ffi::OsStr;
use crate::io::{Error, ErrorKind, IoSlice, IoSliceMut, Read, Result, Write};
use crate::net::Shutdown;
use crate::os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, IntoRawFd, OwnedFd, RawFd};
use crate::os::unix::ffi::OsStrExt;
use crate::path::Path;
use crate::sys::unix::net::{self, Socket, Storage};

/// Where the path begins in the C address.
const PATH_AT: usize = 2;

#[cfg(target_os = "linux")]
const PATH_MAX: usize = 108;
#[cfg(target_os = "macos")]
const PATH_MAX: usize = 104;

/// The address of a unix socket.
#[derive(Clone)]
pub struct SocketAddr {
    storage: Storage,
    len: u32,
}

enum Kind<'a> {
    Unnamed,
    Path(&'a Path),
    Abstract(&'a [u8]),
}

impl SocketAddr {
    fn with_name(name: &[u8], is_path: bool) -> SocketAddr {
        let mut storage = Storage { bytes: [0; net::STORAGE] };
        let len = PATH_AT + name.len() + is_path as usize;
        #[cfg(target_os = "linux")]
        storage.bytes[..2].copy_from_slice(&(net::AF_UNIX as u16).to_ne_bytes());
        #[cfg(target_os = "macos")]
        {
            storage.bytes[0] = len as u8;
            storage.bytes[1] = net::AF_UNIX as u8;
        }
        storage.bytes[PATH_AT..PATH_AT + name.len()].copy_from_slice(name);
        SocketAddr { storage, len: len as u32 }
    }

    fn from_parts(storage: Storage, len: u32) -> Result<SocketAddr> {
        // Datagrams of unnamed sockets come without an address.
        let len = if len == 0 { PATH_AT as u32 } else { len };
        if len as usize > PATH_AT && net::family_of(&storage.bytes) != net::AF_UNIX {
            return Err(Error::new_const(ErrorKind::InvalidInput, "file descriptor did not correspond to a Unix socket"));
        }
        Ok(SocketAddr { storage, len })
    }

    /// The address with a path.
    pub fn from_pathname<P: AsRef<Path>>(path: P) -> Result<SocketAddr> {
        let bytes = path.as_ref().as_os_str().as_bytes();
        if bytes.contains(&0) {
            return Err(Error::new_const(ErrorKind::InvalidInput, "paths must not contain interior null bytes"));
        }
        if bytes.len() >= PATH_MAX {
            return Err(Error::new_const(ErrorKind::InvalidInput, "path must be shorter than SUN_LEN"));
        }
        Ok(SocketAddr::with_name(bytes, true))
    }

    /// The address in the abstract namespace of Linux.
    #[cfg(target_os = "linux")]
    pub(crate) fn from_abstract(name: &[u8]) -> Result<SocketAddr> {
        if name.len() + 1 > PATH_MAX {
            return Err(Error::new_const(
                ErrorKind::InvalidInput,
                "abstract socket name must be shorter than SUN_LEN",
            ));
        }
        let mut bytes = Vec::with_capacity(name.len() + 1);
        bytes.push(0);
        bytes.extend_from_slice(name);
        Ok(SocketAddr::with_name(&bytes, false))
    }

    /// The name in the abstract namespace of Linux.
    #[cfg(target_os = "linux")]
    pub(crate) fn abstract_name(&self) -> Option<&[u8]> {
        match self.kind() {
            Kind::Abstract(name) => Some(name),
            _ => None,
        }
    }

    fn kind(&self) -> Kind<'_> {
        let len = self.len as usize;
        let name = &self.storage.bytes[PATH_AT..len.max(PATH_AT)];
        if name.is_empty() || (cfg!(not(target_os = "linux")) && name[0] == 0) {
            Kind::Unnamed
        } else if name[0] == 0 {
            Kind::Abstract(&name[1..])
        } else {
            let end = name.iter().position(|&b| b == 0).unwrap_or(name.len());
            Kind::Path(Path::new(OsStr::from_bytes(&name[..end])))
        }
    }

    /// Whether the socket has no address.
    pub fn is_unnamed(&self) -> bool {
        matches!(self.kind(), Kind::Unnamed)
    }

    /// The path of the address.
    pub fn as_pathname(&self) -> Option<&Path> {
        match self.kind() {
            Kind::Path(path) => Some(path),
            _ => None,
        }
    }

    fn parts(&self) -> (*const u8, u32) {
        (self.storage.bytes.as_ptr(), self.len)
    }
}

impl fmt::Debug for SocketAddr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind() {
            Kind::Unnamed => f.write_str("(unnamed)"),
            Kind::Path(path) => write!(f, "{path:?} (pathname)"),
            Kind::Abstract(name) => {
                f.write_str("\"")?;
                for b in name.iter().flat_map(|&b| ascii::escape_default(b)) {
                    write!(f, "{}", b as char)?;
                }
                f.write_str("\" (abstract)")
            }
        }
    }
}

fn local(socket: &Socket) -> Result<SocketAddr> {
    let (storage, len) = socket.name(net::getsockname)?;
    SocketAddr::from_parts(storage, len)
}

fn peer(socket: &Socket) -> Result<SocketAddr> {
    let (storage, len) = socket.name(net::getpeername)?;
    SocketAddr::from_parts(storage, len)
}

fn bound(kind: i32, addr: &SocketAddr) -> Result<Socket> {
    let socket = Socket::new(net::AF_UNIX, kind)?;
    let (data, len) = addr.parts();
    net::check(unsafe { net::bind(socket.raw(), data, len) })?;
    Ok(socket)
}

fn debug_socket(name: &str, socket: &Socket, with_peer: bool, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let mut out = f.debug_struct(name);
    out.field("fd", &socket.raw());
    if let Ok(addr) = local(socket) {
        out.field("local", &addr);
    }
    if with_peer {
        if let Ok(addr) = peer(socket) {
            out.field("peer", &addr);
        }
    }
    out.finish()
}

/// A connection between two processes.
pub struct UnixStream(Socket);

/// A socket that takes connections.
pub struct UnixListener(Socket);

/// A socket for messages.
pub struct UnixDatagram(Socket);

/// Iterator over the connections of a listener, which never ends.
#[derive(Debug)]
pub struct Incoming<'a> {
    listener: &'a UnixListener,
}

impl UnixStream {
    /// Connects to the socket at `path`.
    pub fn connect<P: AsRef<Path>>(path: P) -> Result<UnixStream> {
        UnixStream::connect_addr(&SocketAddr::from_pathname(path)?)
    }

    /// Connects to the socket at `addr`.
    pub fn connect_addr(addr: &SocketAddr) -> Result<UnixStream> {
        let socket = Socket::new(net::AF_UNIX, net::SOCK_STREAM)?;
        let (data, len) = addr.parts();
        socket.connect(data, len)?;
        Ok(UnixStream(socket))
    }

    /// Two streams that are connected to each other.
    pub fn pair() -> Result<(UnixStream, UnixStream)> {
        let (a, b) = Socket::pair(net::AF_UNIX, net::SOCK_STREAM)?;
        Ok((UnixStream(a), UnixStream(b)))
    }

    /// The address of this end.
    pub fn local_addr(&self) -> Result<SocketAddr> {
        local(&self.0)
    }

    /// The address of the other end.
    pub fn peer_addr(&self) -> Result<SocketAddr> {
        peer(&self.0)
    }

    /// Ends one or both directions of the connection.
    pub fn shutdown(&self, how: Shutdown) -> Result<()> {
        self.0.shutdown(how)
    }

    /// Another handle of the same socket.
    pub fn try_clone(&self) -> Result<Self> {
        Ok(UnixStream(self.0.duplicate()?))
    }

    /// The pending error of the socket, which is cleared.
    pub fn take_error(&self) -> Result<Option<Error>> {
        self.0.take_error()
    }

    /// Makes operations that would wait fail with `WouldBlock`, or not.
    pub fn set_nonblocking(&self, nonblocking: bool) -> Result<()> {
        self.0.set_nonblocking(nonblocking)
    }

    /// Sets how long a read waits, or `None` for no limit.
    pub fn set_read_timeout(&self, dur: Option<Duration>) -> Result<()> {
        self.0.set_timeout(dur, net::SO_RCVTIMEO)
    }

    /// Sets how long a write waits, or `None` for no limit.
    pub fn set_write_timeout(&self, dur: Option<Duration>) -> Result<()> {
        self.0.set_timeout(dur, net::SO_SNDTIMEO)
    }

    /// How long a read waits.
    pub fn read_timeout(&self) -> Result<Option<Duration>> {
        self.0.timeout(net::SO_RCVTIMEO)
    }

    /// How long a write waits.
    pub fn write_timeout(&self) -> Result<Option<Duration>> {
        self.0.timeout(net::SO_SNDTIMEO)
    }
}

impl Read for UnixStream {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        self.0.recv(buf, 0)
    }

    fn read_vectored(&mut self, bufs: &mut [IoSliceMut<'_>]) -> Result<usize> {
        crate::os::unix::io::read_vectored_fd(self.as_raw_fd(), bufs)
    }
}

impl Read for &UnixStream {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        self.0.recv(buf, 0)
    }

    fn read_vectored(&mut self, bufs: &mut [IoSliceMut<'_>]) -> Result<usize> {
        crate::os::unix::io::read_vectored_fd(self.as_raw_fd(), bufs)
    }
}

impl Write for UnixStream {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        self.0.send(buf)
    }

    fn write_vectored(&mut self, bufs: &[IoSlice<'_>]) -> Result<usize> {
        crate::os::unix::io::write_vectored_fd(self.as_raw_fd(), bufs)
    }

    #[inline]
    fn __is_write_vectored(&self) -> bool {
        true
    }

    #[inline]
    fn flush(&mut self) -> Result<()> {
        Ok(())
    }
}

impl Write for &UnixStream {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        self.0.send(buf)
    }

    fn write_vectored(&mut self, bufs: &[IoSlice<'_>]) -> Result<usize> {
        crate::os::unix::io::write_vectored_fd(self.as_raw_fd(), bufs)
    }

    #[inline]
    fn __is_write_vectored(&self) -> bool {
        true
    }

    #[inline]
    fn flush(&mut self) -> Result<()> {
        Ok(())
    }
}

impl AsFd for UnixStream {
    fn as_fd(&self) -> BorrowedFd<'_> {
        unsafe { BorrowedFd::borrow_raw(self.0.raw()) }
    }
}

impl AsRawFd for UnixStream {
    fn as_raw_fd(&self) -> RawFd {
        self.0.raw()
    }
}

impl IntoRawFd for UnixStream {
    fn into_raw_fd(self) -> RawFd {
        self.0.into_fd().into_raw_fd()
    }
}

impl FromRawFd for UnixStream {
    unsafe fn from_raw_fd(fd: RawFd) -> Self {
        UnixStream(Socket::from_fd(OwnedFd::from_raw_fd(fd)))
    }
}

impl From<UnixStream> for OwnedFd {
    fn from(socket: UnixStream) -> OwnedFd {
        socket.0.into_fd()
    }
}

impl From<OwnedFd> for UnixStream {
    fn from(fd: OwnedFd) -> Self {
        UnixStream(Socket::from_fd(fd))
    }
}

impl fmt::Debug for UnixStream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        debug_socket("UnixStream", &self.0, true, f)
    }
}

impl UnixListener {
    /// Listens at `path`, which must not exist yet.
    pub fn bind<P: AsRef<Path>>(path: P) -> Result<UnixListener> {
        UnixListener::bind_addr(&SocketAddr::from_pathname(path)?)
    }

    /// Listens at `addr`.
    pub fn bind_addr(addr: &SocketAddr) -> Result<UnixListener> {
        let socket = bound(net::SOCK_STREAM, addr)?;
        net::check(unsafe { net::listen(socket.raw(), 128) })?;
        Ok(UnixListener(socket))
    }

    /// Waits for a connection.
    pub fn accept(&self) -> Result<(UnixStream, SocketAddr)> {
        let mut storage = Storage { bytes: [0; net::STORAGE] };
        let mut len = net::STORAGE as u32;
        let socket = self.0.accept(&mut storage, &mut len)?;
        Ok((UnixStream(socket), SocketAddr::from_parts(storage, len)?))
    }

    /// The address that this listens at.
    pub fn local_addr(&self) -> Result<SocketAddr> {
        local(&self.0)
    }

    /// The connections, one after the other.
    pub fn incoming(&self) -> Incoming<'_> {
        Incoming { listener: self }
    }

    /// Another handle of the same socket.
    pub fn try_clone(&self) -> Result<Self> {
        Ok(UnixListener(self.0.duplicate()?))
    }

    /// The pending error of the socket, which is cleared.
    pub fn take_error(&self) -> Result<Option<Error>> {
        self.0.take_error()
    }

    /// Makes operations that would wait fail with `WouldBlock`, or not.
    pub fn set_nonblocking(&self, nonblocking: bool) -> Result<()> {
        self.0.set_nonblocking(nonblocking)
    }
}

impl AsFd for UnixListener {
    fn as_fd(&self) -> BorrowedFd<'_> {
        unsafe { BorrowedFd::borrow_raw(self.0.raw()) }
    }
}

impl AsRawFd for UnixListener {
    fn as_raw_fd(&self) -> RawFd {
        self.0.raw()
    }
}

impl IntoRawFd for UnixListener {
    fn into_raw_fd(self) -> RawFd {
        self.0.into_fd().into_raw_fd()
    }
}

impl FromRawFd for UnixListener {
    unsafe fn from_raw_fd(fd: RawFd) -> Self {
        UnixListener(Socket::from_fd(OwnedFd::from_raw_fd(fd)))
    }
}

impl From<UnixListener> for OwnedFd {
    fn from(socket: UnixListener) -> OwnedFd {
        socket.0.into_fd()
    }
}

impl From<OwnedFd> for UnixListener {
    fn from(fd: OwnedFd) -> Self {
        UnixListener(Socket::from_fd(fd))
    }
}

impl fmt::Debug for UnixListener {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        debug_socket("UnixListener", &self.0, false, f)
    }
}

impl<'a> IntoIterator for &'a UnixListener {
    type Item = Result<UnixStream>;
    type IntoIter = Incoming<'a>;

    fn into_iter(self) -> Incoming<'a> {
        self.incoming()
    }
}

impl Iterator for Incoming<'_> {
    type Item = Result<UnixStream>;

    fn next(&mut self) -> Option<Result<UnixStream>> {
        Some(self.listener.accept().map(|(stream, _)| stream))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (usize::MAX, None)
    }
}

impl UnixDatagram {
    /// A socket at `path`, which must not exist yet.
    pub fn bind<P: AsRef<Path>>(path: P) -> Result<UnixDatagram> {
        UnixDatagram::bind_addr(&SocketAddr::from_pathname(path)?)
    }

    /// A socket at `addr`.
    pub fn bind_addr(addr: &SocketAddr) -> Result<UnixDatagram> {
        Ok(UnixDatagram(bound(net::SOCK_DGRAM, addr)?))
    }

    /// A socket without an address.
    pub fn unbound() -> Result<UnixDatagram> {
        Ok(UnixDatagram(Socket::new(net::AF_UNIX, net::SOCK_DGRAM)?))
    }

    /// Two sockets that are connected to each other.
    pub fn pair() -> Result<(UnixDatagram, UnixDatagram)> {
        let (a, b) = Socket::pair(net::AF_UNIX, net::SOCK_DGRAM)?;
        Ok((UnixDatagram(a), UnixDatagram(b)))
    }

    /// Sets the address that `send` and `recv` talk to.
    pub fn connect<P: AsRef<Path>>(&self, path: P) -> Result<()> {
        self.connect_addr(&SocketAddr::from_pathname(path)?)
    }

    /// Sets the address that `send` and `recv` talk to.
    pub fn connect_addr(&self, addr: &SocketAddr) -> Result<()> {
        let (data, len) = addr.parts();
        self.0.connect(data, len)
    }

    /// The address of this socket.
    pub fn local_addr(&self) -> Result<SocketAddr> {
        local(&self.0)
    }

    /// The address that `connect` set.
    pub fn peer_addr(&self) -> Result<SocketAddr> {
        peer(&self.0)
    }

    /// Receives a message: its length and who sent it.
    pub fn recv_from(&self, buf: &mut [u8]) -> Result<(usize, SocketAddr)> {
        let (n, storage, len) = self.0.recv_from(buf, 0)?;
        Ok((n, SocketAddr::from_parts(storage, len)?))
    }

    /// Receives a message.
    pub fn recv(&self, buf: &mut [u8]) -> Result<usize> {
        self.0.recv(buf, 0)
    }

    /// Sends a message to the socket at `path`.
    pub fn send_to<P: AsRef<Path>>(&self, buf: &[u8], path: P) -> Result<usize> {
        self.send_to_addr(buf, &SocketAddr::from_pathname(path)?)
    }

    /// Sends a message to the socket at `addr`.
    pub fn send_to_addr(&self, buf: &[u8], addr: &SocketAddr) -> Result<usize> {
        let (data, len) = addr.parts();
        self.0.send_to(buf, data, len)
    }

    /// Sends a message to the connected address.
    pub fn send(&self, buf: &[u8]) -> Result<usize> {
        self.0.send(buf)
    }

    /// Ends one or both directions.
    pub fn shutdown(&self, how: Shutdown) -> Result<()> {
        self.0.shutdown(how)
    }

    /// Another handle of the same socket.
    pub fn try_clone(&self) -> Result<Self> {
        Ok(UnixDatagram(self.0.duplicate()?))
    }

    /// The pending error of the socket, which is cleared.
    pub fn take_error(&self) -> Result<Option<Error>> {
        self.0.take_error()
    }

    /// Makes operations that would wait fail with `WouldBlock`, or not.
    pub fn set_nonblocking(&self, nonblocking: bool) -> Result<()> {
        self.0.set_nonblocking(nonblocking)
    }

    /// Sets how long a read waits, or `None` for no limit.
    pub fn set_read_timeout(&self, dur: Option<Duration>) -> Result<()> {
        self.0.set_timeout(dur, net::SO_RCVTIMEO)
    }

    /// Sets how long a write waits, or `None` for no limit.
    pub fn set_write_timeout(&self, dur: Option<Duration>) -> Result<()> {
        self.0.set_timeout(dur, net::SO_SNDTIMEO)
    }

    /// How long a read waits.
    pub fn read_timeout(&self) -> Result<Option<Duration>> {
        self.0.timeout(net::SO_RCVTIMEO)
    }

    /// How long a write waits.
    pub fn write_timeout(&self) -> Result<Option<Duration>> {
        self.0.timeout(net::SO_SNDTIMEO)
    }
}

impl AsFd for UnixDatagram {
    fn as_fd(&self) -> BorrowedFd<'_> {
        unsafe { BorrowedFd::borrow_raw(self.0.raw()) }
    }
}

impl AsRawFd for UnixDatagram {
    fn as_raw_fd(&self) -> RawFd {
        self.0.raw()
    }
}

impl IntoRawFd for UnixDatagram {
    fn into_raw_fd(self) -> RawFd {
        self.0.into_fd().into_raw_fd()
    }
}

impl FromRawFd for UnixDatagram {
    unsafe fn from_raw_fd(fd: RawFd) -> Self {
        UnixDatagram(Socket::from_fd(OwnedFd::from_raw_fd(fd)))
    }
}

impl From<UnixDatagram> for OwnedFd {
    fn from(socket: UnixDatagram) -> OwnedFd {
        socket.0.into_fd()
    }
}

impl From<OwnedFd> for UnixDatagram {
    fn from(fd: OwnedFd) -> Self {
        UnixDatagram(Socket::from_fd(fd))
    }
}

impl fmt::Debug for UnixDatagram {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        debug_socket("UnixDatagram", &self.0, true, f)
    }
}
