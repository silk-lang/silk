use alloc_crate::string::String;
use alloc_crate::vec;
use core::{iter, option, slice};

use super::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, SocketAddrV6};
use crate::ffi::CString;
use crate::io::{Error, ErrorKind, Result};
use crate::sys::unix::net;

/// A value that stands for one or more socket addresses.
pub trait ToSocketAddrs {
    /// The iterator over the addresses.
    type Iter: Iterator<Item = SocketAddr>;

    /// The addresses, which a host name is looked up for.
    fn to_socket_addrs(&self) -> Result<Self::Iter>;
}

impl ToSocketAddrs for SocketAddr {
    type Iter = option::IntoIter<SocketAddr>;
    fn to_socket_addrs(&self) -> Result<option::IntoIter<SocketAddr>> {
        Ok(Some(*self).into_iter())
    }
}

macro_rules! one_address {
    ($($ty:ty, |$it:ident| $addr:expr;)*) => {$(
        impl ToSocketAddrs for $ty {
            type Iter = option::IntoIter<SocketAddr>;
            fn to_socket_addrs(&self) -> Result<option::IntoIter<SocketAddr>> {
                let $it = *self;
                $addr.to_socket_addrs()
            }
        }
    )*};
}
one_address! {
    SocketAddrV4, |a| SocketAddr::V4(a);
    SocketAddrV6, |a| SocketAddr::V6(a);
    (IpAddr, u16), |a| match a.0 {
        IpAddr::V4(ip) => SocketAddr::V4(SocketAddrV4::new(ip, a.1)),
        IpAddr::V6(ip) => SocketAddr::V6(SocketAddrV6::new(ip, a.1, 0, 0)),
    };
    (Ipv4Addr, u16), |a| SocketAddrV4::new(a.0, a.1);
    (Ipv6Addr, u16), |a| SocketAddrV6::new(a.0, a.1, 0, 0);
}

impl ToSocketAddrs for (&str, u16) {
    type Iter = vec::IntoIter<SocketAddr>;
    fn to_socket_addrs(&self) -> Result<vec::IntoIter<SocketAddr>> {
        let (host, port) = *self;
        if let Ok(ip) = host.parse::<IpAddr>() {
            return Ok(vec![SocketAddr::new(ip, port)].into_iter());
        }
        let host = CString::new(host)
            .map_err(|_| Error::new_const(ErrorKind::InvalidInput, "file name contained an unexpected NUL byte"))?;
        Ok(net::lookup(&host, port)?.into_iter())
    }
}

impl ToSocketAddrs for (String, u16) {
    type Iter = vec::IntoIter<SocketAddr>;
    fn to_socket_addrs(&self) -> Result<vec::IntoIter<SocketAddr>> {
        (&*self.0, self.1).to_socket_addrs()
    }
}

impl ToSocketAddrs for str {
    type Iter = vec::IntoIter<SocketAddr>;
    fn to_socket_addrs(&self) -> Result<vec::IntoIter<SocketAddr>> {
        if let Ok(addr) = self.parse() {
            return Ok(vec![addr].into_iter());
        }
        let Some((host, port)) = self.rsplit_once(':') else {
            return Err(Error::new_const(ErrorKind::InvalidInput, "invalid socket address"));
        };
        let Ok(port) = port.parse::<u16>() else {
            return Err(Error::new_const(ErrorKind::InvalidInput, "invalid port value"));
        };
        (host, port).to_socket_addrs()
    }
}

impl<'a> ToSocketAddrs for &'a [SocketAddr] {
    type Iter = iter::Cloned<slice::Iter<'a, SocketAddr>>;
    fn to_socket_addrs(&self) -> Result<Self::Iter> {
        Ok(self.iter().cloned())
    }
}

impl<T: ToSocketAddrs + ?Sized> ToSocketAddrs for &T {
    type Iter = T::Iter;
    fn to_socket_addrs(&self) -> Result<T::Iter> {
        (**self).to_socket_addrs()
    }
}

impl ToSocketAddrs for String {
    type Iter = vec::IntoIter<SocketAddr>;
    fn to_socket_addrs(&self) -> Result<vec::IntoIter<SocketAddr>> {
        (**self).to_socket_addrs()
    }
}
