use core::fmt;
use core::iter::FusedIterator;
use core::time::Duration;

use super::{each_addr, Shutdown, SocketAddr, ToSocketAddrs};
use crate::ffi::c_int;
use crate::io::{Error, IoSlice, IoSliceMut, Read, Result, Write};
use crate::os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, IntoRawFd, OwnedFd, RawFd};
use crate::sys::unix::net::{self, Socket};

fn family(addr: &SocketAddr) -> c_int {
    if addr.is_ipv4() { net::AF_INET } else { net::AF_INET6 }
}

fn local(socket: &Socket) -> Result<SocketAddr> {
    net::decode(&socket.name(net::getsockname)?.0.bytes)
}

fn peer(socket: &Socket) -> Result<SocketAddr> {
    net::decode(&socket.name(net::getpeername)?.0.bytes)
}

/// A TCP connection.
pub struct TcpStream(Socket);

/// A socket that takes TCP connections.
pub struct TcpListener(Socket);

/// Iterator over the connections of a listener, which never ends.
#[derive(Debug)]
pub struct Incoming<'a> {
    listener: &'a TcpListener,
}

impl TcpStream {
    /// Connects to the first of the addresses that answers.
    pub fn connect<A: ToSocketAddrs>(addr: A) -> Result<TcpStream> {
        each_addr(addr, |addr| {
            let socket = Socket::new(family(addr), net::SOCK_STREAM)?;
            let (storage, len) = net::encode(addr);
            socket.connect(storage.bytes.as_ptr(), len)?;
            Ok(TcpStream(socket))
        })
    }

    /// Connects to `addr`, or fails after `timeout`.
    pub fn connect_timeout(addr: &SocketAddr, timeout: Duration) -> Result<TcpStream> {
        let socket = Socket::new(family(addr), net::SOCK_STREAM)?;
        socket.connect_timeout(addr, timeout)?;
        Ok(TcpStream(socket))
    }

    /// The address of the other end.
    pub fn peer_addr(&self) -> Result<SocketAddr> {
        peer(&self.0)
    }

    /// The address of this end.
    pub fn local_addr(&self) -> Result<SocketAddr> {
        local(&self.0)
    }

    /// Ends one or both directions of the connection.
    pub fn shutdown(&self, how: Shutdown) -> Result<()> {
        self.0.shutdown(how)
    }

    /// Reads without taking the bytes from the connection.
    pub fn peek(&self, buf: &mut [u8]) -> Result<usize> {
        self.0.recv(buf, net::MSG_PEEK)
    }

    /// Sends small writes at once, or collects them.
    pub fn set_nodelay(&self, nodelay: bool) -> Result<()> {
        self.0.set_option(net::IPPROTO_TCP, net::TCP_NODELAY, nodelay as c_int)
    }

    /// Whether small writes are sent at once.
    pub fn nodelay(&self) -> Result<bool> {
        self.0.option::<c_int>(net::IPPROTO_TCP, net::TCP_NODELAY).map(|on| on != 0)
    }

    /// Another handle of the same socket.
    pub fn try_clone(&self) -> Result<Self> {
        Ok(TcpStream(self.0.duplicate()?))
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

    /// Sets the time to live of the packets that are sent.
    pub fn set_ttl(&self, ttl: u32) -> Result<()> {
        self.0.set_option(net::IPPROTO_IP, net::IP_TTL, ttl as c_int)
    }

    /// The time to live of the packets that are sent.
    pub fn ttl(&self) -> Result<u32> {
        self.0.option::<c_int>(net::IPPROTO_IP, net::IP_TTL).map(|ttl| ttl as u32)
    }
}

impl Read for TcpStream {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        self.0.recv(buf, 0)
    }

    fn read_vectored(&mut self, bufs: &mut [IoSliceMut<'_>]) -> Result<usize> {
        crate::os::unix::io::read_vectored_fd(self.as_raw_fd(), bufs)
    }
}

impl Read for &TcpStream {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        self.0.recv(buf, 0)
    }

    fn read_vectored(&mut self, bufs: &mut [IoSliceMut<'_>]) -> Result<usize> {
        crate::os::unix::io::read_vectored_fd(self.as_raw_fd(), bufs)
    }
}

impl Write for TcpStream {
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

impl Write for &TcpStream {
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

impl AsFd for TcpStream {
    fn as_fd(&self) -> BorrowedFd<'_> {
        unsafe { BorrowedFd::borrow_raw(self.0.raw()) }
    }
}

impl AsRawFd for TcpStream {
    fn as_raw_fd(&self) -> RawFd {
        self.0.raw()
    }
}

impl IntoRawFd for TcpStream {
    fn into_raw_fd(self) -> RawFd {
        self.0.into_fd().into_raw_fd()
    }
}

impl FromRawFd for TcpStream {
    unsafe fn from_raw_fd(fd: RawFd) -> Self {
        TcpStream(Socket::from_fd(OwnedFd::from_raw_fd(fd)))
    }
}

impl From<TcpStream> for OwnedFd {
    fn from(socket: TcpStream) -> OwnedFd {
        socket.0.into_fd()
    }
}

impl From<OwnedFd> for TcpStream {
    fn from(fd: OwnedFd) -> Self {
        TcpStream(Socket::from_fd(fd))
    }
}

impl fmt::Debug for TcpStream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = f.debug_struct("TcpStream");
        if let Ok(addr) = self.local_addr() {
            out.field("addr", &addr);
        }
        if let Ok(addr) = self.peer_addr() {
            out.field("peer", &addr);
        }
        out.field("fd", &self.0.raw()).finish()
    }
}

impl TcpListener {
    /// Listens at the first of the addresses that is free.
    pub fn bind<A: ToSocketAddrs>(addr: A) -> Result<TcpListener> {
        each_addr(addr, |addr| {
            let socket = Socket::new(family(addr), net::SOCK_STREAM)?;
            // A server can start again while old connections end.
            socket.set_option(net::SOL_SOCKET, net::SO_REUSEADDR, 1 as c_int)?;
            let (storage, len) = net::encode(addr);
            net::check(unsafe { net::bind(socket.raw(), storage.bytes.as_ptr(), len) })?;
            net::check(unsafe { net::listen(socket.raw(), 128) })?;
            Ok(TcpListener(socket))
        })
    }

    /// The address that this listens at.
    pub fn local_addr(&self) -> Result<SocketAddr> {
        local(&self.0)
    }

    /// Waits for a connection.
    pub fn accept(&self) -> Result<(TcpStream, SocketAddr)> {
        let mut storage = net::Storage { bytes: [0; net::STORAGE] };
        let mut len = net::STORAGE as u32;
        let socket = self.0.accept(&mut storage, &mut len)?;
        Ok((TcpStream(socket), net::decode(&storage.bytes)?))
    }

    /// The connections, one after the other.
    pub fn incoming(&self) -> Incoming<'_> {
        Incoming { listener: self }
    }

    #[allow(missing_docs)]
    #[deprecated(since = "1.16.0", note = "this option can only be set before the socket is bound")]
    pub fn set_only_v6(&self, only_v6: bool) -> Result<()> {
        self.0.set_option(net::IPPROTO_IPV6, net::IPV6_V6ONLY, only_v6 as c_int)
    }

    #[allow(missing_docs)]
    #[deprecated(since = "1.16.0", note = "this option can only be set before the socket is bound")]
    pub fn only_v6(&self) -> Result<bool> {
        self.0.option::<c_int>(net::IPPROTO_IPV6, net::IPV6_V6ONLY).map(|on| on != 0)
    }

    /// Another handle of the same socket.
    pub fn try_clone(&self) -> Result<Self> {
        Ok(TcpListener(self.0.duplicate()?))
    }

    /// The pending error of the socket, which is cleared.
    pub fn take_error(&self) -> Result<Option<Error>> {
        self.0.take_error()
    }

    /// Makes operations that would wait fail with `WouldBlock`, or not.
    pub fn set_nonblocking(&self, nonblocking: bool) -> Result<()> {
        self.0.set_nonblocking(nonblocking)
    }

    /// Sets the time to live of the packets that are sent.
    pub fn set_ttl(&self, ttl: u32) -> Result<()> {
        self.0.set_option(net::IPPROTO_IP, net::IP_TTL, ttl as c_int)
    }

    /// The time to live of the packets that are sent.
    pub fn ttl(&self) -> Result<u32> {
        self.0.option::<c_int>(net::IPPROTO_IP, net::IP_TTL).map(|ttl| ttl as u32)
    }
}

impl AsFd for TcpListener {
    fn as_fd(&self) -> BorrowedFd<'_> {
        unsafe { BorrowedFd::borrow_raw(self.0.raw()) }
    }
}

impl AsRawFd for TcpListener {
    fn as_raw_fd(&self) -> RawFd {
        self.0.raw()
    }
}

impl IntoRawFd for TcpListener {
    fn into_raw_fd(self) -> RawFd {
        self.0.into_fd().into_raw_fd()
    }
}

impl FromRawFd for TcpListener {
    unsafe fn from_raw_fd(fd: RawFd) -> Self {
        TcpListener(Socket::from_fd(OwnedFd::from_raw_fd(fd)))
    }
}

impl From<TcpListener> for OwnedFd {
    fn from(socket: TcpListener) -> OwnedFd {
        socket.0.into_fd()
    }
}

impl From<OwnedFd> for TcpListener {
    fn from(fd: OwnedFd) -> Self {
        TcpListener(Socket::from_fd(fd))
    }
}

impl fmt::Debug for TcpListener {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = f.debug_struct("TcpListener");
        if let Ok(addr) = self.local_addr() {
            out.field("addr", &addr);
        }
        out.field("fd", &self.0.raw()).finish()
    }
}

impl Iterator for Incoming<'_> {
    type Item = Result<TcpStream>;

    fn next(&mut self) -> Option<Result<TcpStream>> {
        Some(self.listener.accept().map(|(stream, _)| stream))
    }
}

impl FusedIterator for Incoming<'_> {}
