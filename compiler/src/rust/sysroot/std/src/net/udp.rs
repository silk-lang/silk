use core::fmt;
use core::time::Duration;

use super::{each_addr, Ipv4Addr, Ipv6Addr, SocketAddr, ToSocketAddrs};
use crate::ffi::c_int;
use crate::io::{Error, ErrorKind, Result};
use crate::os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, IntoRawFd, OwnedFd, RawFd};
use crate::sys::unix::net::{self, Socket};

/// A UDP socket.
pub struct UdpSocket(Socket);

impl UdpSocket {
    /// A socket at the first of the addresses that is free.
    pub fn bind<A: ToSocketAddrs>(addr: A) -> Result<UdpSocket> {
        each_addr(addr, |addr| {
            let socket = Socket::new(if addr.is_ipv4() { net::AF_INET } else { net::AF_INET6 }, net::SOCK_DGRAM)?;
            let (storage, len) = net::encode(addr);
            net::check(unsafe { net::bind(socket.raw(), storage.bytes.as_ptr(), len) })?;
            Ok(UdpSocket(socket))
        })
    }

    /// Receives a message: its length and who sent it.
    pub fn recv_from(&self, buf: &mut [u8]) -> Result<(usize, SocketAddr)> {
        let (n, storage, _) = self.0.recv_from(buf, 0)?;
        Ok((n, net::decode(&storage.bytes)?))
    }

    /// Receives a message without taking it from the queue.
    pub fn peek_from(&self, buf: &mut [u8]) -> Result<(usize, SocketAddr)> {
        let (n, storage, _) = self.0.recv_from(buf, net::MSG_PEEK)?;
        Ok((n, net::decode(&storage.bytes)?))
    }

    /// Sends a message to the first of the addresses.
    pub fn send_to<A: ToSocketAddrs>(&self, buf: &[u8], addr: A) -> Result<usize> {
        let Some(addr) = addr.to_socket_addrs()?.next() else {
            return Err(Error::new_const(ErrorKind::InvalidInput, "no addresses to send data to"));
        };
        let (storage, len) = net::encode(&addr);
        self.0.send_to(buf, storage.bytes.as_ptr(), len)
    }

    /// The address that `connect` set.
    pub fn peer_addr(&self) -> Result<SocketAddr> {
        net::decode(&self.0.name(net::getpeername)?.0.bytes)
    }

    /// The address of this socket.
    pub fn local_addr(&self) -> Result<SocketAddr> {
        net::decode(&self.0.name(net::getsockname)?.0.bytes)
    }

    /// Sets the only address that `send` and `recv` talk to.
    pub fn connect<A: ToSocketAddrs>(&self, addr: A) -> Result<()> {
        each_addr(addr, |addr| {
            let (storage, len) = net::encode(addr);
            self.0.connect(storage.bytes.as_ptr(), len)
        })
    }

    /// Sends a message to the connected address.
    pub fn send(&self, buf: &[u8]) -> Result<usize> {
        self.0.send(buf)
    }

    /// Receives a message from the connected address.
    pub fn recv(&self, buf: &mut [u8]) -> Result<usize> {
        self.0.recv(buf, 0)
    }

    /// Receives a message from the connected address without taking it from the queue.
    pub fn peek(&self, buf: &mut [u8]) -> Result<usize> {
        self.0.recv(buf, net::MSG_PEEK)
    }

    /// Allows messages to a broadcast address, or not.
    pub fn set_broadcast(&self, broadcast: bool) -> Result<()> {
        self.0.set_option(net::SOL_SOCKET, net::SO_BROADCAST, broadcast as c_int)
    }

    /// Whether messages to a broadcast address are allowed.
    pub fn broadcast(&self) -> Result<bool> {
        self.0.option::<c_int>(net::SOL_SOCKET, net::SO_BROADCAST).map(|on| on != 0)
    }

    /// Delivers multicast messages of this host to itself, or not.
    pub fn set_multicast_loop_v4(&self, on: bool) -> Result<()> {
        self.0.set_option(net::IPPROTO_IP, net::IP_MULTICAST_LOOP, on as c_int)
    }

    /// Whether multicast messages of this host are delivered to itself.
    pub fn multicast_loop_v4(&self) -> Result<bool> {
        self.0.option::<c_int>(net::IPPROTO_IP, net::IP_MULTICAST_LOOP).map(|on| on != 0)
    }

    /// Sets the time to live of multicast messages.
    pub fn set_multicast_ttl_v4(&self, ttl: u32) -> Result<()> {
        self.0.set_option(net::IPPROTO_IP, net::IP_MULTICAST_TTL, ttl as c_int)
    }

    /// The time to live of multicast messages.
    pub fn multicast_ttl_v4(&self) -> Result<u32> {
        self.0.option::<c_int>(net::IPPROTO_IP, net::IP_MULTICAST_TTL).map(|ttl| ttl as u32)
    }

    /// Delivers IPv6 multicast messages of this host to itself, or not.
    pub fn set_multicast_loop_v6(&self, on: bool) -> Result<()> {
        self.0.set_option(net::IPPROTO_IPV6, net::IPV6_MULTICAST_LOOP, on as c_int)
    }

    /// Whether IPv6 multicast messages of this host are delivered to itself.
    pub fn multicast_loop_v6(&self) -> Result<bool> {
        self.0.option::<c_int>(net::IPPROTO_IPV6, net::IPV6_MULTICAST_LOOP).map(|on| on != 0)
    }

    /// Joins the group `multiaddr` on `interface`.
    pub fn join_multicast_v4(&self, multiaddr: &Ipv4Addr, interface: &Ipv4Addr) -> Result<()> {
        self.0.set_option(net::IPPROTO_IP, net::IP_ADD_MEMBERSHIP, [multiaddr.octets(), interface.octets()])
    }

    /// Leaves the group `multiaddr` on `interface`.
    pub fn leave_multicast_v4(&self, multiaddr: &Ipv4Addr, interface: &Ipv4Addr) -> Result<()> {
        self.0.set_option(net::IPPROTO_IP, net::IP_DROP_MEMBERSHIP, [multiaddr.octets(), interface.octets()])
    }

    /// Joins the group `multiaddr` on `interface`.
    pub fn join_multicast_v6(&self, multiaddr: &Ipv6Addr, interface: u32) -> Result<()> {
        self.0.set_option(net::IPPROTO_IPV6, net::IPV6_ADD_MEMBERSHIP, Membership6(multiaddr.octets(), interface))
    }

    /// Leaves the group `multiaddr` on `interface`.
    pub fn leave_multicast_v6(&self, multiaddr: &Ipv6Addr, interface: u32) -> Result<()> {
        self.0.set_option(net::IPPROTO_IPV6, net::IPV6_DROP_MEMBERSHIP, Membership6(multiaddr.octets(), interface))
    }

    /// Another handle of the same socket.
    pub fn try_clone(&self) -> Result<Self> {
        Ok(UdpSocket(self.0.duplicate()?))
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

/// The C struct for joining an IPv6 group.
#[repr(C)]
struct Membership6([u8; 16], u32);

impl AsFd for UdpSocket {
    fn as_fd(&self) -> BorrowedFd<'_> {
        unsafe { BorrowedFd::borrow_raw(self.0.raw()) }
    }
}

impl AsRawFd for UdpSocket {
    fn as_raw_fd(&self) -> RawFd {
        self.0.raw()
    }
}

impl IntoRawFd for UdpSocket {
    fn into_raw_fd(self) -> RawFd {
        self.0.into_fd().into_raw_fd()
    }
}

impl FromRawFd for UdpSocket {
    unsafe fn from_raw_fd(fd: RawFd) -> Self {
        UdpSocket(Socket::from_fd(OwnedFd::from_raw_fd(fd)))
    }
}

impl From<UdpSocket> for OwnedFd {
    fn from(socket: UdpSocket) -> OwnedFd {
        socket.0.into_fd()
    }
}

impl From<OwnedFd> for UdpSocket {
    fn from(fd: OwnedFd) -> Self {
        UdpSocket(Socket::from_fd(fd))
    }
}

impl fmt::Debug for UdpSocket {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = f.debug_struct("UdpSocket");
        if let Ok(addr) = self.local_addr() {
            out.field("addr", &addr);
        }
        out.field("fd", &self.0.raw()).finish()
    }
}
