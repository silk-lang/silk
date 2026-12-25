//! Internet addresses: IPv4, IPv6 and socket addresses, their text and how it is parsed.

use crate::clone::Clone;
use crate::cmp::{Eq, Ord, Ordering, PartialEq, PartialOrd};
use crate::convert::From;
use crate::error::Error;
use crate::fmt::{self, Write};
use crate::hash::Hash;
use crate::iter::Iterator;
use crate::marker::Copy;
use crate::mem;
use crate::ops::{BitAnd, BitAndAssign, BitOr, BitOrAssign, FnOnce, Not};
use crate::option::Option::{self, None, Some};
use crate::result::Result::{self, Err, Ok};
use crate::str::FromStr;

#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Ipv4Addr {
    octets: [u8; 4],
}

#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Ipv6Addr {
    octets: [u8; 16],
}

#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum IpAddr {
    V4(Ipv4Addr),
    V6(Ipv6Addr),
}

#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SocketAddrV4 {
    ip: Ipv4Addr,
    port: u16,
}

#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SocketAddrV6 {
    ip: Ipv6Addr,
    port: u16,
    flowinfo: u32,
    scope_id: u32,
}

#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SocketAddr {
    V4(SocketAddrV4),
    V6(SocketAddrV6),
}

impl Ipv4Addr {
    pub const BITS: u32 = 32;
    pub const LOCALHOST: Self = Ipv4Addr::new(127, 0, 0, 1);
    pub const UNSPECIFIED: Self = Ipv4Addr::new(0, 0, 0, 0);
    pub const BROADCAST: Self = Ipv4Addr::new(255, 255, 255, 255);

    #[inline]
    pub const fn new(a: u8, b: u8, c: u8, d: u8) -> Ipv4Addr {
        Ipv4Addr { octets: [a, b, c, d] }
    }

    #[inline]
    pub const fn to_bits(self) -> u32 {
        u32::from_be_bytes(self.octets)
    }

    #[inline]
    pub const fn from_bits(bits: u32) -> Ipv4Addr {
        Ipv4Addr { octets: bits.to_be_bytes() }
    }

    #[inline]
    pub const fn octets(&self) -> [u8; 4] {
        self.octets
    }

    #[inline]
    pub const fn from_octets(octets: [u8; 4]) -> Ipv4Addr {
        Ipv4Addr { octets }
    }

    #[inline]
    pub const fn as_octets(&self) -> &[u8; 4] {
        &self.octets
    }

    pub const fn is_unspecified(&self) -> bool {
        self.to_bits() == 0
    }

    pub const fn is_loopback(&self) -> bool {
        self.octets[0] == 127
    }

    pub const fn is_private(&self) -> bool {
        match self.octets {
            [10, ..] => true,
            [172, b, ..] if b >= 16 && b <= 31 => true,
            [192, 168, ..] => true,
            _ => false,
        }
    }

    pub const fn is_link_local(&self) -> bool {
        self.octets[0] == 169 && self.octets[1] == 254
    }

    pub const fn is_multicast(&self) -> bool {
        self.octets[0] >= 224 && self.octets[0] <= 239
    }

    pub const fn is_broadcast(&self) -> bool {
        self.to_bits() == u32::MAX
    }

    pub const fn is_documentation(&self) -> bool {
        match self.octets {
            [192, 0, 2, _] | [198, 51, 100, _] | [203, 0, 113, _] => true,
            _ => false,
        }
    }

    pub const fn to_ipv6_compatible(&self) -> Ipv6Addr {
        Ipv6Addr::from_bits(self.to_bits() as u128)
    }

    pub const fn to_ipv6_mapped(&self) -> Ipv6Addr {
        Ipv6Addr::from_bits(0xffff_0000_0000 | self.to_bits() as u128)
    }
}

impl Ipv6Addr {
    pub const BITS: u32 = 128;
    pub const LOCALHOST: Self = Ipv6Addr::from_bits(1);
    pub const UNSPECIFIED: Self = Ipv6Addr::from_bits(0);

    #[inline]
    pub const fn new(a: u16, b: u16, c: u16, d: u16, e: u16, f: u16, g: u16, h: u16) -> Ipv6Addr {
        Ipv6Addr::from_segments([a, b, c, d, e, f, g, h])
    }

    #[inline]
    pub const fn to_bits(self) -> u128 {
        u128::from_be_bytes(self.octets)
    }

    #[inline]
    pub const fn from_bits(bits: u128) -> Ipv6Addr {
        Ipv6Addr { octets: bits.to_be_bytes() }
    }

    #[inline]
    pub const fn segments(&self) -> [u16; 8] {
        let mut r: [u16; 8] = unsafe { mem::transmute(self.octets) };
        let mut i = 0;
        while i < 8 {
            r[i] = u16::from_be(r[i]);
            i += 1;
        }
        r
    }

    #[inline]
    pub const fn from_segments(segments: [u16; 8]) -> Ipv6Addr {
        let mut r = segments;
        let mut i = 0;
        while i < 8 {
            r[i] = r[i].to_be();
            i += 1;
        }
        Ipv6Addr { octets: unsafe { mem::transmute(r) } }
    }

    #[inline]
    pub const fn octets(&self) -> [u8; 16] {
        self.octets
    }

    #[inline]
    pub const fn from_octets(octets: [u8; 16]) -> Ipv6Addr {
        Ipv6Addr { octets }
    }

    #[inline]
    pub const fn as_octets(&self) -> &[u8; 16] {
        &self.octets
    }

    pub const fn is_unspecified(&self) -> bool {
        self.to_bits() == 0
    }

    pub const fn is_loopback(&self) -> bool {
        self.to_bits() == 1
    }

    pub const fn is_unique_local(&self) -> bool {
        self.octets[0] & 0xfe == 0xfc
    }

    pub const fn is_unicast_link_local(&self) -> bool {
        self.octets[0] == 0xfe && self.octets[1] & 0xc0 == 0x80
    }

    pub const fn is_multicast(&self) -> bool {
        self.octets[0] == 0xff
    }

    pub const fn to_ipv4_mapped(&self) -> Option<Ipv4Addr> {
        if self.to_bits() >> 32 == 0xffff {
            Some(Ipv4Addr::from_bits(self.to_bits() as u32))
        } else {
            None
        }
    }

    pub const fn to_ipv4(&self) -> Option<Ipv4Addr> {
        let high = self.to_bits() >> 32;
        if high == 0xffff || high == 0 {
            Some(Ipv4Addr::from_bits(self.to_bits() as u32))
        } else {
            None
        }
    }

    pub const fn to_canonical(&self) -> IpAddr {
        match self.to_ipv4_mapped() {
            Some(v4) => IpAddr::V4(v4),
            None => IpAddr::V6(*self),
        }
    }
}

impl IpAddr {
    pub const fn is_unspecified(&self) -> bool {
        match self {
            IpAddr::V4(ip) => ip.is_unspecified(),
            IpAddr::V6(ip) => ip.is_unspecified(),
        }
    }

    pub const fn is_loopback(&self) -> bool {
        match self {
            IpAddr::V4(ip) => ip.is_loopback(),
            IpAddr::V6(ip) => ip.is_loopback(),
        }
    }

    pub const fn is_multicast(&self) -> bool {
        match self {
            IpAddr::V4(ip) => ip.is_multicast(),
            IpAddr::V6(ip) => ip.is_multicast(),
        }
    }

    pub const fn is_ipv4(&self) -> bool {
        matches!(self, IpAddr::V4(_))
    }

    pub const fn is_ipv6(&self) -> bool {
        matches!(self, IpAddr::V6(_))
    }

    pub const fn to_canonical(&self) -> IpAddr {
        match self {
            IpAddr::V4(_) => *self,
            IpAddr::V6(v6) => v6.to_canonical(),
        }
    }
}

impl SocketAddrV4 {
    pub const fn new(ip: Ipv4Addr, port: u16) -> SocketAddrV4 {
        SocketAddrV4 { ip, port }
    }

    pub const fn ip(&self) -> &Ipv4Addr {
        &self.ip
    }

    pub const fn set_ip(&mut self, new_ip: Ipv4Addr) {
        self.ip = new_ip;
    }

    pub const fn port(&self) -> u16 {
        self.port
    }

    pub const fn set_port(&mut self, new_port: u16) {
        self.port = new_port;
    }
}

impl SocketAddrV6 {
    pub const fn new(ip: Ipv6Addr, port: u16, flowinfo: u32, scope_id: u32) -> SocketAddrV6 {
        SocketAddrV6 { ip, port, flowinfo, scope_id }
    }

    pub const fn ip(&self) -> &Ipv6Addr {
        &self.ip
    }

    pub const fn set_ip(&mut self, new_ip: Ipv6Addr) {
        self.ip = new_ip;
    }

    pub const fn port(&self) -> u16 {
        self.port
    }

    pub const fn set_port(&mut self, new_port: u16) {
        self.port = new_port;
    }

    pub const fn flowinfo(&self) -> u32 {
        self.flowinfo
    }

    pub const fn set_flowinfo(&mut self, new_flowinfo: u32) {
        self.flowinfo = new_flowinfo;
    }

    pub const fn scope_id(&self) -> u32 {
        self.scope_id
    }

    pub const fn set_scope_id(&mut self, new_scope_id: u32) {
        self.scope_id = new_scope_id;
    }
}

impl SocketAddr {
    pub const fn new(ip: IpAddr, port: u16) -> SocketAddr {
        match ip {
            IpAddr::V4(a) => SocketAddr::V4(SocketAddrV4::new(a, port)),
            IpAddr::V6(a) => SocketAddr::V6(SocketAddrV6::new(a, port, 0, 0)),
        }
    }

    pub const fn ip(&self) -> IpAddr {
        match self {
            SocketAddr::V4(a) => IpAddr::V4(a.ip),
            SocketAddr::V6(a) => IpAddr::V6(a.ip),
        }
    }

    pub const fn set_ip(&mut self, new_ip: IpAddr) {
        *self = SocketAddr::new(new_ip, self.port());
    }

    pub const fn port(&self) -> u16 {
        match self {
            SocketAddr::V4(a) => a.port,
            SocketAddr::V6(a) => a.port,
        }
    }

    pub const fn set_port(&mut self, new_port: u16) {
        match self {
            SocketAddr::V4(a) => a.port = new_port,
            SocketAddr::V6(a) => a.port = new_port,
        }
    }

    pub const fn is_ipv4(&self) -> bool {
        matches!(self, SocketAddr::V4(_))
    }

    pub const fn is_ipv6(&self) -> bool {
        matches!(self, SocketAddr::V6(_))
    }
}

/// The text of an address, to be padded as a whole.
struct Text {
    bytes: [u8; 64],
    len: usize,
}

impl Text {
    const fn new() -> Self {
        Text { bytes: [0; 64], len: 0 }
    }

    fn as_str(&self) -> &str {
        unsafe { crate::str::from_utf8_unchecked(&self.bytes[..self.len]) }
    }
}

impl fmt::Write for Text {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.bytes[self.len..self.len + s.len()].copy_from_slice(s.as_bytes());
        self.len += s.len();
        Ok(())
    }
}

impl fmt::Display for Ipv4Addr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [a, b, c, d] = self.octets;
        if f.width().is_none() && f.precision().is_none() {
            return write!(f, "{}.{}.{}.{}", a, b, c, d);
        }
        let mut t = Text::new();
        write!(t, "{}.{}.{}.{}", a, b, c, d)?;
        f.pad(t.as_str())
    }
}

fn write_segments(f: &mut dyn fmt::Write, segments: &[u16]) -> fmt::Result {
    let mut i = 0;
    while i < segments.len() {
        if i > 0 {
            f.write_char(':')?;
        }
        write!(f, "{:x}", segments[i])?;
        i += 1;
    }
    Ok(())
}

fn write_ipv6(ip: &Ipv6Addr, f: &mut dyn fmt::Write) -> fmt::Result {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return write!(f, "::ffff:{}", v4);
    }
    // The first longest run of at least two zeros becomes `::`.
    let segments = ip.segments();
    let (mut start, mut len) = (0, 0);
    let mut i = 0;
    while i < 8 {
        let from = i;
        while i < 8 && segments[i] == 0 {
            i += 1;
        }
        if i - from > len {
            start = from;
            len = i - from;
        }
        i += 1;
    }
    if len < 2 {
        return write_segments(f, &segments);
    }
    write_segments(f, &segments[..start])?;
    f.write_str("::")?;
    write_segments(f, &segments[start + len..])
}

impl fmt::Display for Ipv6Addr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if f.width().is_none() && f.precision().is_none() {
            return write_ipv6(self, f);
        }
        let mut t = Text::new();
        write_ipv6(self, &mut t)?;
        f.pad(t.as_str())
    }
}

impl fmt::Display for IpAddr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IpAddr::V4(ip) => fmt::Display::fmt(ip, f),
            IpAddr::V6(ip) => fmt::Display::fmt(ip, f),
        }
    }
}

impl fmt::Display for SocketAddrV4 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut t = Text::new();
        write!(t, "{}:{}", self.ip, self.port)?;
        f.pad(t.as_str())
    }
}

impl fmt::Display for SocketAddrV6 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut t = Text::new();
        if self.scope_id == 0 {
            write!(t, "[{}]:{}", self.ip, self.port)?;
        } else {
            write!(t, "[{}%{}]:{}", self.ip, self.scope_id, self.port)?;
        }
        f.pad(t.as_str())
    }
}

impl fmt::Display for SocketAddr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SocketAddr::V4(a) => fmt::Display::fmt(a, f),
            SocketAddr::V6(a) => fmt::Display::fmt(a, f),
        }
    }
}

macro_rules! debug_as_display {
    ($($t:ident)*) => {$(
        impl fmt::Debug for $t {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Display::fmt(self, f)
            }
        }
    )*};
}

debug_as_display! { Ipv4Addr Ipv6Addr IpAddr SocketAddrV4 SocketAddrV6 SocketAddr }

macro_rules! conversions {
    ($($from:ty => $to:ty, $x:ident => $e:expr;)*) => {$(
        impl From<$from> for $to {
            #[inline]
            fn from($x: $from) -> $to {
                $e
            }
        }
    )*};
}

conversions! {
    Ipv4Addr => IpAddr, x => IpAddr::V4(x);
    Ipv6Addr => IpAddr, x => IpAddr::V6(x);
    Ipv4Addr => u32, x => x.to_bits();
    u32 => Ipv4Addr, x => Ipv4Addr::from_bits(x);
    [u8; 4] => Ipv4Addr, x => Ipv4Addr { octets: x };
    [u8; 4] => IpAddr, x => IpAddr::V4(Ipv4Addr { octets: x });
    Ipv6Addr => u128, x => x.to_bits();
    u128 => Ipv6Addr, x => Ipv6Addr::from_bits(x);
    [u8; 16] => Ipv6Addr, x => Ipv6Addr { octets: x };
    [u8; 16] => IpAddr, x => IpAddr::V6(Ipv6Addr { octets: x });
    [u16; 8] => Ipv6Addr, x => Ipv6Addr::from_segments(x);
    [u16; 8] => IpAddr, x => IpAddr::V6(Ipv6Addr::from_segments(x));
    SocketAddrV4 => SocketAddr, x => SocketAddr::V4(x);
    SocketAddrV6 => SocketAddr, x => SocketAddr::V6(x);
}

impl<I: crate::convert::Into<IpAddr>> From<(I, u16)> for SocketAddr {
    fn from(pieces: (I, u16)) -> SocketAddr {
        SocketAddr::new(pieces.0.into(), pieces.1)
    }
}

macro_rules! compare_with_ip {
    ($($t:ident $v:ident;)*) => {$(
        impl PartialEq<$t> for IpAddr {
            #[inline]
            fn eq(&self, other: &$t) -> bool {
                matches!(self, IpAddr::$v(ip) if ip == other)
            }
        }

        impl PartialEq<IpAddr> for $t {
            #[inline]
            fn eq(&self, other: &IpAddr) -> bool {
                other == self
            }
        }

        impl PartialOrd<$t> for IpAddr {
            #[inline]
            fn partial_cmp(&self, other: &$t) -> Option<Ordering> {
                self.partial_cmp(&IpAddr::$v(*other))
            }
        }

        impl PartialOrd<IpAddr> for $t {
            #[inline]
            fn partial_cmp(&self, other: &IpAddr) -> Option<Ordering> {
                IpAddr::$v(*self).partial_cmp(other)
            }
        }

        impl Not for $t {
            type Output = $t;
            #[inline]
            fn not(self) -> $t {
                $t::from_bits(!self.to_bits())
            }
        }

        impl BitAnd for $t {
            type Output = $t;
            #[inline]
            fn bitand(self, rhs: $t) -> $t {
                $t::from_bits(self.to_bits() & rhs.to_bits())
            }
        }

        impl BitOr for $t {
            type Output = $t;
            #[inline]
            fn bitor(self, rhs: $t) -> $t {
                $t::from_bits(self.to_bits() | rhs.to_bits())
            }
        }

        impl BitAndAssign for $t {
            #[inline]
            fn bitand_assign(&mut self, rhs: $t) {
                *self = *self & rhs;
            }
        }

        impl BitOrAssign for $t {
            #[inline]
            fn bitor_assign(&mut self, rhs: $t) {
                *self = *self | rhs;
            }
        }
    )*};
}

compare_with_ip! {
    Ipv4Addr V4;
    Ipv6Addr V6;
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum AddrKind {
    Ip,
    Ipv4,
    Ipv6,
    Socket,
    SocketV4,
    SocketV6,
}

/// The text is no address of the wanted kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddrParseError(AddrKind);

impl fmt::Display for AddrParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.0 {
            AddrKind::Ip => "invalid IP address syntax",
            AddrKind::Ipv4 => "invalid IPv4 address syntax",
            AddrKind::Ipv6 => "invalid IPv6 address syntax",
            AddrKind::Socket => "invalid socket address syntax",
            AddrKind::SocketV4 => "invalid IPv4 socket address syntax",
            AddrKind::SocketV6 => "invalid IPv6 socket address syntax",
        })
    }
}

impl Error for AddrParseError {}

struct Parser<'a> {
    rest: &'a [u8],
}

impl<'a> Parser<'a> {
    /// Runs `read`, and undoes what it consumed when it fails.
    fn attempt<T, F: FnOnce(&mut Self) -> Option<T>>(&mut self, read: F) -> Option<T> {
        let before = self.rest;
        let r = read(self);
        if r.is_none() {
            self.rest = before;
        }
        r
    }

    fn char(&mut self, c: u8) -> Option<()> {
        match self.rest {
            [first, rest @ ..] if *first == c => {
                self.rest = rest;
                Some(())
            }
            _ => None,
        }
    }

    /// A number up to `max` of at most `max_digits` digits; zeros in front count, and are allowed
    /// only with `zeros`.
    fn number(&mut self, radix: u32, max_digits: usize, zeros: bool, max: u32) -> Option<u32> {
        self.attempt(|p| {
            let mut value = 0u32;
            let mut digits = 0;
            let leading_zero = p.rest.first() == Some(&b'0');
            while let Some(&c) = p.rest.first() {
                let Some(d) = (c as char).to_digit(radix) else { break };
                value = value.checked_mul(radix)?.checked_add(d)?;
                digits += 1;
                if digits > max_digits || value > max {
                    return None;
                }
                p.rest = &p.rest[1..];
            }
            if digits == 0 || (leading_zero && digits > 1 && !zeros) {
                None
            } else {
                Some(value)
            }
        })
    }

    fn ipv4(&mut self) -> Option<Ipv4Addr> {
        self.attempt(|p| {
            let mut octets = [0u8; 4];
            let mut i = 0;
            while i < 4 {
                if i > 0 {
                    p.char(b'.')?;
                }
                octets[i] = p.number(10, 3, false, 255)? as u8;
                i += 1;
            }
            Some(Ipv4Addr { octets })
        })
    }

    /// Up to `limit` groups, and whether they end in an IPv4 address.
    fn groups(&mut self, groups: &mut [u16; 8], limit: usize) -> (usize, bool) {
        let mut i = 0;
        while i < limit {
            if i + 1 < limit {
                let v4 = self.attempt(|p| {
                    if i > 0 {
                        p.char(b':')?;
                    }
                    p.ipv4()
                });
                if let Some(v4) = v4 {
                    let [a, b, c, d] = v4.octets;
                    groups[i] = u16::from_be_bytes([a, b]);
                    groups[i + 1] = u16::from_be_bytes([c, d]);
                    return (i + 2, true);
                }
            }
            let group = self.attempt(|p| {
                if i > 0 {
                    p.char(b':')?;
                }
                p.number(16, 4, true, 0xffff)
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
        self.attempt(|p| {
            let mut head = [0u16; 8];
            let (n, v4) = p.groups(&mut head, 8);
            if n == 8 {
                return Some(Ipv6Addr::from_segments(head));
            }
            // An IPv4 address ends the text, and `::` stands for at least one group.
            if v4 {
                return None;
            }
            p.char(b':')?;
            p.char(b':')?;
            let mut tail = [0u16; 8];
            let (m, _) = p.groups(&mut tail, 7 - n);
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
        self.char(b':')?;
        match self.number(10, usize::MAX, true, 0xffff) {
            Some(n) => Some(n as u16),
            None => None,
        }
    }

    fn socket_v4(&mut self) -> Option<SocketAddrV4> {
        self.attempt(|p| Some(SocketAddrV4 { ip: p.ipv4()?, port: p.port()? }))
    }

    fn socket_v6(&mut self) -> Option<SocketAddrV6> {
        self.attempt(|p| {
            p.char(b'[')?;
            let ip = p.ipv6()?;
            let mut scope_id = 0;
            if p.char(b'%').is_some() {
                scope_id = p.number(10, usize::MAX, true, u32::MAX)?;
            }
            p.char(b']')?;
            Some(SocketAddrV6 { ip, port: p.port()?, flowinfo: 0, scope_id })
        })
    }

    fn socket(&mut self) -> Option<SocketAddr> {
        match self.socket_v4() {
            Some(a) => Some(SocketAddr::V4(a)),
            None => match self.socket_v6() {
                Some(a) => Some(SocketAddr::V6(a)),
                None => None,
            },
        }
    }
}

macro_rules! parse_addresses {
    ($($t:ident $read:ident $kind:ident;)*) => {$(
        impl $t {
            pub fn parse_ascii(b: &[u8]) -> Result<Self, AddrParseError> {
                let mut p = Parser { rest: b };
                match p.$read() {
                    Some(v) if p.rest.is_empty() => Ok(v),
                    _ => Err(AddrParseError(AddrKind::$kind)),
                }
            }
        }

        impl FromStr for $t {
            type Err = AddrParseError;
            fn from_str(s: &str) -> Result<$t, AddrParseError> {
                Self::parse_ascii(s.as_bytes())
            }
        }
    )*};
}

parse_addresses! {
    IpAddr ip Ip;
    Ipv4Addr ipv4 Ipv4;
    Ipv6Addr ipv6 Ipv6;
    SocketAddr socket Socket;
    SocketAddrV4 socket_v4 SocketV4;
    SocketAddrV6 socket_v6 SocketV6;
}
