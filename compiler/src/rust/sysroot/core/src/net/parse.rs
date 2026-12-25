//! Addresses from text.

use crate::clone::Clone;
use crate::cmp::{Eq, PartialEq};
use crate::fmt;
use crate::option::Option::{self, None, Some};
use crate::result::Result::{self, Err, Ok};
use crate::str::FromStr;

use super::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, SocketAddrV6};

/// The text is not an address of the wanted kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddrParseError(AddrKind);

#[derive(Debug, Clone, PartialEq, Eq)]
enum AddrKind {
    Ip,
    Ipv4,
    Ipv6,
    Socket,
    SocketV4,
    SocketV6,
}

impl fmt::Display for AddrParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(match self.0 {
            AddrKind::Ip => "invalid IP address syntax",
            AddrKind::Ipv4 => "invalid IPv4 address syntax",
            AddrKind::Ipv6 => "invalid IPv6 address syntax",
            AddrKind::Socket => "invalid socket address syntax",
            AddrKind::SocketV4 => "invalid IPv4 socket address syntax",
            AddrKind::SocketV6 => "invalid IPv6 socket address syntax",
        })
    }
}

impl crate::error::Error for AddrParseError {}

/// The text that is left. Every method moves on only when it succeeds.
struct Reader<'a> {
    rest: &'a [u8],
}

impl<'a> Reader<'a> {
    /// Does `read`, and goes back if it fails.
    fn attempt<T, F: crate::ops::FnOnce(&mut Reader<'a>) -> Option<T>>(&mut self, read: F) -> Option<T> {
        let start = self.rest;
        let got = read(self);
        if got.is_none() {
            self.rest = start;
        }
        got
    }

    fn byte(&mut self, wanted: u8) -> Option<()> {
        match self.rest.split_first() {
            Some((b, rest)) if *b == wanted => {
                self.rest = rest;
                Some(())
            }
            _ => None,
        }
    }

    /// A number up to `max`, of at most `max_digits` digits. A decimal number of an IPv4 address may
    /// not start with a needless zero, which some programs read as octal.
    fn number(&mut self, radix: u32, max_digits: usize, max: u32, leading_zero: bool) -> Option<u32> {
        self.attempt(|r| {
            let mut value = 0u32;
            let mut digits = 0usize;
            let zero_first = r.rest.first() == Some(&b'0');
            while let Some((b, rest)) = r.rest.split_first() {
                let digit = match (*b as char).to_digit(radix) {
                    Some(d) => d,
                    None => break,
                };
                digits += 1;
                value = match value.checked_mul(radix).and_then(|v| v.checked_add(digit)) {
                    Some(v) if v <= max && digits <= max_digits => v,
                    _ => return None,
                };
                r.rest = rest;
            }
            if digits == 0 || (zero_first && digits > 1 && !leading_zero) { None } else { Some(value) }
        })
    }

    fn ipv4(&mut self) -> Option<Ipv4Addr> {
        self.attempt(|r| {
            let mut octets = [0u8; 4];
            let mut i = 0;
            while i < 4 {
                if i > 0 && r.byte(b'.').is_none() {
                    return None;
                }
                match r.number(10, 3, 255, false) {
                    Some(n) => octets[i] = n as u8,
                    None => return None,
                }
                i += 1;
            }
            Some(Ipv4Addr::from_octets(octets))
        })
    }

    /// Groups with colons between them, as many as there are and fit into `groups`. Returns how many,
    /// and whether the last two were written as an IPv4 address.
    fn groups(&mut self, groups: &mut [u16]) -> (usize, bool) {
        let limit = groups.len();
        let mut i = 0;
        while i < limit {
            if i + 1 < limit {
                let v4 = self.attempt(|r| {
                    if i > 0 && r.byte(b':').is_none() {
                        return None;
                    }
                    r.ipv4()
                });
                if let Some(v4) = v4 {
                    let bits = v4.to_bits();
                    groups[i] = (bits >> 16) as u16;
                    groups[i + 1] = bits as u16;
                    return (i + 2, true);
                }
            }
            let group = self.attempt(|r| {
                if i > 0 && r.byte(b':').is_none() {
                    return None;
                }
                r.number(16, 4, 0xffff, true)
            });
            match group {
                Some(g) => groups[i] = g as u16,
                None => return (i, false),
            }
            i += 1;
        }
        (i, false)
    }

    fn ipv6(&mut self) -> Option<Ipv6Addr> {
        self.attempt(|r| {
            let mut head = [0u16; 8];
            let (n, v4) = r.groups(&mut head);
            if n == 8 {
                return Some(Ipv6Addr::from_segments(head));
            }
            // An IPv4 address is only allowed at the end.
            if v4 || r.byte(b':').is_none() || r.byte(b':').is_none() {
                return None;
            }
            // `::` stands for at least one group.
            let mut tail = [0u16; 7];
            let limit = 7 - n;
            let (m, _) = r.groups(&mut tail[..limit]);
            head[8 - m..].copy_from_slice(&tail[..m]);
            Some(Ipv6Addr::from_segments(head))
        })
    }

    fn ip(&mut self) -> Option<IpAddr> {
        match self.ipv4() {
            Some(ip) => Some(IpAddr::V4(ip)),
            None => match self.ipv6() {
                Some(ip) => Some(IpAddr::V6(ip)),
                None => None,
            },
        }
    }

    fn port(&mut self) -> Option<u16> {
        self.attempt(|r| {
            if r.byte(b':').is_none() {
                return None;
            }
            r.number(10, usize::MAX, 65535, true).map(|n| n as u16)
        })
    }

    fn socket_v4(&mut self) -> Option<SocketAddrV4> {
        self.attempt(|r| {
            let ip = match r.ipv4() {
                Some(ip) => ip,
                None => return None,
            };
            r.port().map(|port| SocketAddrV4::new(ip, port))
        })
    }

    fn socket_v6(&mut self) -> Option<SocketAddrV6> {
        self.attempt(|r| {
            if r.byte(b'[').is_none() {
                return None;
            }
            let ip = match r.ipv6() {
                Some(ip) => ip,
                None => return None,
            };
            let mut scope_id = 0;
            if r.byte(b'%').is_some() {
                scope_id = match r.number(10, usize::MAX, u32::MAX, true) {
                    Some(n) => n,
                    None => return None,
                };
            }
            if r.byte(b']').is_none() {
                return None;
            }
            r.port().map(|port| SocketAddrV6::new(ip, port, 0, scope_id))
        })
    }
}

/// Reads all of `s` with `read`.
fn parse<'a, T, F: crate::ops::FnOnce(&mut Reader<'a>) -> Option<T>>(
    s: &'a str,
    kind: AddrKind,
    read: F,
) -> Result<T, AddrParseError> {
    let mut reader = Reader { rest: s.as_bytes() };
    match read(&mut reader) {
        Some(addr) if reader.rest.is_empty() => Ok(addr),
        _ => Err(AddrParseError(kind)),
    }
}

macro_rules! from_text {
    ($($ty:ident $kind:ident |$r:ident| $read:expr;)*) => {$(
        impl FromStr for $ty {
            type Err = AddrParseError;
            fn from_str(s: &str) -> Result<$ty, AddrParseError> {
                parse(s, AddrKind::$kind, |$r| $read)
            }
        }
    )*};
}

from_text! {
    IpAddr Ip |r| r.ip();
    Ipv4Addr Ipv4 |r| r.ipv4();
    Ipv6Addr Ipv6 |r| r.ipv6();
    SocketAddrV4 SocketV4 |r| r.socket_v4();
    SocketAddrV6 SocketV6 |r| r.socket_v6();
    SocketAddr Socket |r| match r.socket_v4() {
        Some(a) => Some(SocketAddr::V4(a)),
        None => match r.socket_v6() {
            Some(a) => Some(SocketAddr::V6(a)),
            None => None,
        },
    };
}
