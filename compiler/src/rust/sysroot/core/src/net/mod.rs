//! Internet addresses: `IpAddr`, `SocketAddr` and their kinds, with parsing and formatting.

use crate::fmt::{self, Write};

mod ip;
mod parse;
mod socket;

pub use ip::{IpAddr, Ipv4Addr, Ipv6Addr};
pub use parse::AddrParseError;
pub use socket::{SocketAddr, SocketAddrV4, SocketAddrV6};

/// Text of a known greatest length, to be written with padding.
struct ShortText<const N: usize> {
    bytes: [u8; N],
    len: usize,
}

impl<const N: usize> ShortText<N> {
    const fn new() -> Self {
        ShortText { bytes: [0; N], len: 0 }
    }

    fn as_str(&self) -> &str {
        unsafe { crate::str::from_utf8_unchecked(&self.bytes[..self.len]) }
    }
}

impl<const N: usize> Write for ShortText<N> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let end = self.len + s.len();
        if end > N {
            return crate::result::Result::Err(fmt::Error);
        }
        self.bytes[self.len..end].copy_from_slice(s.as_bytes());
        self.len = end;
        crate::result::Result::Ok(())
    }
}

/// Writes `args`, which are never longer than `N` bytes, with the width that `f` asks for.
fn pad_args<const N: usize>(f: &mut fmt::Formatter<'_>, args: fmt::Arguments<'_>) -> fmt::Result {
    if f.precision().is_none() && f.width().is_none() {
        return f.write_fmt(args);
    }
    let mut text = ShortText::<N>::new();
    try_res!(text.write_fmt(args));
    f.pad(text.as_str())
}
