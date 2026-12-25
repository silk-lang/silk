//! Networking with TCP and UDP, and internet addresses.

mod addrs;
mod tcp;
mod udp;

pub use addrs::ToSocketAddrs;
pub use core::net::{
    AddrParseError, IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, SocketAddrV6,
};
pub use tcp::{Incoming, TcpListener, TcpStream};
pub use udp::UdpSocket;

use crate::io::{Error, ErrorKind, Result};

/// The half of a connection that `shutdown` ends.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Shutdown {
    /// Nothing can be read any more.
    Read,
    /// Nothing can be written any more.
    Write,
    /// Both.
    Both,
}

/// The first success of `f` for the addresses, or the last error.
fn each_addr<A: ToSocketAddrs, T>(addr: A, mut f: impl FnMut(&SocketAddr) -> Result<T>) -> Result<T> {
    let mut last = None;
    for addr in addr.to_socket_addrs()? {
        match f(&addr) {
            Ok(value) => return Ok(value),
            Err(e) => last = Some(e),
        }
    }
    Err(last.unwrap_or_else(|| Error::new_const(ErrorKind::InvalidInput, "could not resolve to any addresses")))
}
