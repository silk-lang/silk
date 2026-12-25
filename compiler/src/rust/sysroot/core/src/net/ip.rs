//! `IpAddr`, `Ipv4Addr` and `Ipv6Addr`.

use crate::clone::Clone;
use crate::cmp::{Eq, Ord, Ordering, PartialEq, PartialOrd};
use crate::convert::From;
use crate::fmt::{self, Write};
use crate::hash::{Hash, Hasher};
use crate::marker::Copy;
use crate::ops::{BitAnd, BitAndAssign, BitOr, BitOrAssign, Not};
use crate::option::Option::{self, None, Some};

/// An IP address, either of version 4 or of version 6.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum IpAddr {
    /// An IPv4 address.
    V4(Ipv4Addr),
    /// An IPv6 address.
    V6(Ipv6Addr),
}

/// An IPv4 address.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Ipv4Addr {
    octets: [u8; 4],
}

impl Hash for Ipv4Addr {
    fn hash<H: Hasher>(&self, state: &mut H) {
        u32::from_ne_bytes(self.octets).hash(state);
    }
}

/// An IPv6 address.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Ipv6Addr {
    octets: [u8; 16],
}

impl Hash for Ipv6Addr {
    fn hash<H: Hasher>(&self, state: &mut H) {
        u128::from_ne_bytes(self.octets).hash(state);
    }
}

impl IpAddr {
    /// Whether this is the address that stands for no particular one.
    #[inline]
    pub const fn is_unspecified(&self) -> bool {
        match self {
            IpAddr::V4(ip) => ip.is_unspecified(),
            IpAddr::V6(ip) => ip.is_unspecified(),
        }
    }

    /// Whether this is an address of the machine itself.
    #[inline]
    pub const fn is_loopback(&self) -> bool {
        match self {
            IpAddr::V4(ip) => ip.is_loopback(),
            IpAddr::V6(ip) => ip.is_loopback(),
        }
    }

    /// Whether this is a multicast address.
    #[inline]
    pub const fn is_multicast(&self) -> bool {
        match self {
            IpAddr::V4(ip) => ip.is_multicast(),
            IpAddr::V6(ip) => ip.is_multicast(),
        }
    }

    /// Whether this is an IPv4 address.
    #[inline]
    pub const fn is_ipv4(&self) -> bool {
        matches!(self, IpAddr::V4(_))
    }

    /// Whether this is an IPv6 address.
    #[inline]
    pub const fn is_ipv6(&self) -> bool {
        matches!(self, IpAddr::V6(_))
    }

    /// The IPv4 address that an IPv6 address maps, else the address itself.
    #[inline]
    pub const fn to_canonical(&self) -> IpAddr {
        match self {
            IpAddr::V4(_) => *self,
            IpAddr::V6(ip) => ip.to_canonical(),
        }
    }
}

impl Ipv4Addr {
    /// The number of bits of an address.
    pub const BITS: u32 = 32;
    /// The address of the machine itself, `127.0.0.1`.
    pub const LOCALHOST: Self = Ipv4Addr::new(127, 0, 0, 1);
    /// The address that stands for no particular one, `0.0.0.0`.
    pub const UNSPECIFIED: Self = Ipv4Addr::new(0, 0, 0, 0);
    /// The address of all machines of the network, `255.255.255.255`.
    pub const BROADCAST: Self = Ipv4Addr::new(255, 255, 255, 255);

    /// The address `a.b.c.d`.
    #[inline]
    pub const fn new(a: u8, b: u8, c: u8, d: u8) -> Ipv4Addr {
        Ipv4Addr { octets: [a, b, c, d] }
    }

    /// The address as a number.
    #[inline]
    pub const fn to_bits(self) -> u32 {
        u32::from_be_bytes(self.octets)
    }

    /// The address with the number `bits`.
    #[inline]
    pub const fn from_bits(bits: u32) -> Ipv4Addr {
        Ipv4Addr { octets: bits.to_be_bytes() }
    }

    /// The four numbers of the address.
    #[inline]
    pub const fn octets(&self) -> [u8; 4] {
        self.octets
    }

    /// The address with the four numbers `octets`.
    #[inline]
    pub const fn from_octets(octets: [u8; 4]) -> Ipv4Addr {
        Ipv4Addr { octets }
    }

    /// Whether this is `0.0.0.0`.
    #[inline]
    pub const fn is_unspecified(&self) -> bool {
        self.to_bits() == 0
    }

    /// Whether this is in `127.0.0.0/8`.
    #[inline]
    pub const fn is_loopback(&self) -> bool {
        self.octets[0] == 127
    }

    /// Whether this is for private networks: `10.0.0.0/8`, `172.16.0.0/12` or `192.168.0.0/16`.
    #[inline]
    pub const fn is_private(&self) -> bool {
        match self.octets {
            [10, _, _, _] => true,
            [172, b, _, _] => b >= 16 && b <= 31,
            [192, 168, _, _] => true,
            _ => false,
        }
    }

    /// Whether this is in `169.254.0.0/16`.
    #[inline]
    pub const fn is_link_local(&self) -> bool {
        matches!(self.octets, [169, 254, _, _])
    }

    /// Whether this is in `224.0.0.0/4`.
    #[inline]
    pub const fn is_multicast(&self) -> bool {
        self.octets[0] >= 224 && self.octets[0] <= 239
    }

    /// Whether this is `255.255.255.255`.
    #[inline]
    pub const fn is_broadcast(&self) -> bool {
        self.to_bits() == u32::MAX
    }

    /// Whether this is in one of the ranges for documentation.
    #[inline]
    pub const fn is_documentation(&self) -> bool {
        matches!(self.octets, [192, 0, 2, _] | [198, 51, 100, _] | [203, 0, 113, _])
    }

    /// The address as `::a.b.c.d`.
    #[inline]
    pub const fn to_ipv6_compatible(&self) -> Ipv6Addr {
        Ipv6Addr::from_bits(self.to_bits() as u128)
    }

    /// The address as `::ffff:a.b.c.d`.
    #[inline]
    pub const fn to_ipv6_mapped(&self) -> Ipv6Addr {
        Ipv6Addr::from_bits(0xffff_0000_0000 | self.to_bits() as u128)
    }
}

impl Ipv6Addr {
    /// The number of bits of an address.
    pub const BITS: u32 = 128;
    /// The address of the machine itself, `::1`.
    pub const LOCALHOST: Self = Ipv6Addr::new(0, 0, 0, 0, 0, 0, 0, 1);
    /// The address that stands for no particular one, `::`.
    pub const UNSPECIFIED: Self = Ipv6Addr::new(0, 0, 0, 0, 0, 0, 0, 0);

    /// The address `a:b:c:d:e:f:g:h`.
    #[inline]
    pub const fn new(a: u16, b: u16, c: u16, d: u16, e: u16, f: u16, g: u16, h: u16) -> Ipv6Addr {
        Ipv6Addr::from_segments([a, b, c, d, e, f, g, h])
    }

    /// The address as a number.
    #[inline]
    pub const fn to_bits(self) -> u128 {
        u128::from_be_bytes(self.octets)
    }

    /// The address with the number `bits`.
    #[inline]
    pub const fn from_bits(bits: u128) -> Ipv6Addr {
        Ipv6Addr { octets: bits.to_be_bytes() }
    }

    /// The eight numbers of the address.
    #[inline]
    pub const fn segments(&self) -> [u16; 8] {
        let mut segments = [0u16; 8];
        let mut i = 0;
        while i < 8 {
            segments[i] = u16::from_be_bytes([self.octets[2 * i], self.octets[2 * i + 1]]);
            i += 1;
        }
        segments
    }

    /// The address with the eight numbers `segments`.
    #[inline]
    pub const fn from_segments(segments: [u16; 8]) -> Ipv6Addr {
        let mut octets = [0u8; 16];
        let mut i = 0;
        while i < 8 {
            let [hi, lo] = segments[i].to_be_bytes();
            octets[2 * i] = hi;
            octets[2 * i + 1] = lo;
            i += 1;
        }
        Ipv6Addr { octets }
    }

    /// The bytes of the address.
    #[inline]
    pub const fn octets(&self) -> [u8; 16] {
        self.octets
    }

    /// The address with the bytes `octets`.
    #[inline]
    pub const fn from_octets(octets: [u8; 16]) -> Ipv6Addr {
        Ipv6Addr { octets }
    }

    /// Whether this is `::`.
    #[inline]
    pub const fn is_unspecified(&self) -> bool {
        self.to_bits() == 0
    }

    /// Whether this is `::1`.
    #[inline]
    pub const fn is_loopback(&self) -> bool {
        self.to_bits() == 1
    }

    /// Whether this is in `fc00::/7`.
    #[inline]
    pub const fn is_unique_local(&self) -> bool {
        self.octets[0] & 0xfe == 0xfc
    }

    /// Whether this is in `fe80::/10`.
    #[inline]
    pub const fn is_unicast_link_local(&self) -> bool {
        self.octets[0] == 0xfe && self.octets[1] & 0xc0 == 0x80
    }

    /// Whether this is in `ff00::/8`.
    #[inline]
    pub const fn is_multicast(&self) -> bool {
        self.octets[0] == 0xff
    }

    /// The IPv4 address that `::ffff:a.b.c.d` maps.
    #[inline]
    pub const fn to_ipv4_mapped(&self) -> Option<Ipv4Addr> {
        if self.to_bits() >> 32 == 0xffff {
            Some(Ipv4Addr::from_bits(self.to_bits() as u32))
        } else {
            None
        }
    }

    /// The IPv4 address in `::a.b.c.d` or `::ffff:a.b.c.d`.
    #[inline]
    pub const fn to_ipv4(&self) -> Option<Ipv4Addr> {
        let rest = self.to_bits() >> 32;
        if rest == 0 || rest == 0xffff {
            Some(Ipv4Addr::from_bits(self.to_bits() as u32))
        } else {
            None
        }
    }

    /// The IPv4 address that this one maps, else the address itself.
    #[inline]
    pub const fn to_canonical(&self) -> IpAddr {
        match self.to_ipv4_mapped() {
            Some(ip) => IpAddr::V4(ip),
            None => IpAddr::V6(*self),
        }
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

impl fmt::Display for Ipv4Addr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [a, b, c, d] = self.octets;
        super::pad_args::<15>(f, format_args!("{}.{}.{}.{}", a, b, c, d))
    }
}

/// The groups between colons.
fn write_groups(f: &mut dyn Write, groups: &[u16]) -> fmt::Result {
    let mut i = 0;
    while i < groups.len() {
        if i > 0 {
            try_res!(f.write_char(':'));
        }
        try_res!(f.write_fmt(format_args!("{:x}", groups[i])));
        i += 1;
    }
    crate::result::Result::Ok(())
}

/// The address with the first longest run of two or more zero groups left out.
fn write_ipv6(ip: &Ipv6Addr, f: &mut dyn Write) -> fmt::Result {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return f.write_fmt(format_args!("::ffff:{}", v4));
    }
    let groups = ip.segments();
    let (mut start, mut len) = (0, 0);
    let mut i = 0;
    while i < 8 {
        let mut end = i;
        while end < 8 && groups[end] == 0 {
            end += 1;
        }
        if end - i > len {
            start = i;
            len = end - i;
        }
        i = end + 1;
    }
    if len < 2 {
        return write_groups(f, &groups);
    }
    try_res!(write_groups(f, &groups[..start]));
    try_res!(f.write_str("::"));
    write_groups(f, &groups[start + len..])
}

impl fmt::Display for Ipv6Addr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if f.precision().is_none() && f.width().is_none() {
            return write_ipv6(self, f);
        }
        let mut text = super::ShortText::<45>::new();
        try_res!(write_ipv6(self, &mut text));
        f.pad(text.as_str())
    }
}

macro_rules! debug_as_display {
    ($($ty:ident)*) => {$(
        impl fmt::Debug for $ty {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Display::fmt(self, f)
            }
        }
    )*};
}
debug_as_display!(IpAddr Ipv4Addr Ipv6Addr);

macro_rules! into_ip {
    ($($from:ty => |$x:ident| $make:expr => $to:ty;)*) => {$(
        impl From<$from> for $to {
            #[inline]
            fn from($x: $from) -> $to {
                $make
            }
        }
    )*};
}

into_ip! {
    Ipv4Addr => |ip| IpAddr::V4(ip) => IpAddr;
    Ipv6Addr => |ip| IpAddr::V6(ip) => IpAddr;
    Ipv4Addr => |ip| ip.to_bits() => u32;
    u32 => |bits| Ipv4Addr::from_bits(bits) => Ipv4Addr;
    [u8; 4] => |octets| Ipv4Addr { octets } => Ipv4Addr;
    [u8; 4] => |octets| IpAddr::V4(Ipv4Addr { octets }) => IpAddr;
    Ipv6Addr => |ip| ip.to_bits() => u128;
    u128 => |bits| Ipv6Addr::from_bits(bits) => Ipv6Addr;
    [u8; 16] => |octets| Ipv6Addr { octets } => Ipv6Addr;
    [u16; 8] => |segments| Ipv6Addr::from_segments(segments) => Ipv6Addr;
    [u8; 16] => |octets| IpAddr::V6(Ipv6Addr { octets }) => IpAddr;
    [u16; 8] => |segments| IpAddr::V6(Ipv6Addr::from_segments(segments)) => IpAddr;
}

macro_rules! compare_with_ip {
    ($($ty:ident $variant:ident;)*) => {$(
        #[automatically_derived]
        impl PartialEq<$ty> for IpAddr {
            #[inline]
            fn eq(&self, other: &$ty) -> bool {
                *self == IpAddr::$variant(*other)
            }
        }

        impl PartialEq<IpAddr> for $ty {
            #[inline]
            fn eq(&self, other: &IpAddr) -> bool {
                IpAddr::$variant(*self) == *other
            }
        }

        impl PartialOrd<$ty> for IpAddr {
            #[inline]
            fn partial_cmp(&self, other: &$ty) -> crate::cmp::CmpOption<Ordering> {
                PartialOrd::<IpAddr>::partial_cmp(self, &IpAddr::$variant(*other))
            }
        }

        impl PartialOrd<IpAddr> for $ty {
            #[inline]
            fn partial_cmp(&self, other: &IpAddr) -> crate::cmp::CmpOption<Ordering> {
                PartialOrd::<IpAddr>::partial_cmp(&IpAddr::$variant(*self), other)
            }
        }
    )*};
}
compare_with_ip! {
    Ipv4Addr V4;
    Ipv6Addr V6;
}

macro_rules! bit_ops {
    ($($ty:ident: $($op:ident $method:ident $assign:ident $assign_method:ident $sign:tt)*;)*) => {$(
        impl Not for $ty {
            type Output = $ty;
            #[inline]
            fn not(self) -> $ty {
                $ty::from_bits(!self.to_bits())
            }
        }

        impl Not for &$ty {
            type Output = $ty;
            #[inline]
            fn not(self) -> $ty {
                !*self
            }
        }

        $(
            impl $op<$ty> for $ty {
                type Output = $ty;
                #[inline]
                fn $method(self, rhs: $ty) -> $ty {
                    $ty::from_bits(self.to_bits() $sign rhs.to_bits())
                }
            }

            impl $op<&$ty> for $ty {
                type Output = $ty;
                #[inline]
                fn $method(self, rhs: &$ty) -> $ty {
                    self $sign *rhs
                }
            }

            impl $op<$ty> for &$ty {
                type Output = $ty;
                #[inline]
                fn $method(self, rhs: $ty) -> $ty {
                    *self $sign rhs
                }
            }

            impl $op<&$ty> for &$ty {
                type Output = $ty;
                #[inline]
                fn $method(self, rhs: &$ty) -> $ty {
                    *self $sign *rhs
                }
            }

            impl $assign<$ty> for $ty {
                #[inline]
                fn $assign_method(&mut self, rhs: $ty) {
                    *self = *self $sign rhs;
                }
            }

            impl $assign<&$ty> for $ty {
                #[inline]
                fn $assign_method(&mut self, rhs: &$ty) {
                    *self = *self $sign *rhs;
                }
            }
        )*
    )*};
}
bit_ops! {
    Ipv4Addr: BitAnd bitand BitAndAssign bitand_assign & BitOr bitor BitOrAssign bitor_assign |;
    Ipv6Addr: BitAnd bitand BitAndAssign bitand_assign & BitOr bitor BitOrAssign bitor_assign |;
}
