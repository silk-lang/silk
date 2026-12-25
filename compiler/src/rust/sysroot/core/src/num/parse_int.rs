//! Exact radix integer parsing (`from_str_radix`) for `i8..i128` and `u8..u128`.

use crate::clone::Clone;
use crate::cmp::{Eq, PartialEq};
use crate::fmt;
use crate::marker::Copy;
use crate::result::Result::{self, Err, Ok};

/// Enum to store the various types of errors that can cause parsing an integer to fail.
#[derive(Hash)]
pub enum IntErrorKind {
    Empty,
    InvalidDigit,
    PosOverflow,
    NegOverflow,
    Zero,
}

impl Clone for IntErrorKind {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}
impl Copy for IntErrorKind {}
#[automatically_derived]
impl PartialEq for IntErrorKind {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        (*self as u8) == (*other as u8)
    }
}
impl Eq for IntErrorKind {}

impl fmt::Debug for IntErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            IntErrorKind::Empty => f.write_str("Empty"),
            IntErrorKind::InvalidDigit => f.write_str("InvalidDigit"),
            IntErrorKind::PosOverflow => f.write_str("PosOverflow"),
            IntErrorKind::NegOverflow => f.write_str("NegOverflow"),
            IntErrorKind::Zero => f.write_str("Zero"),
        }
    }
}

/// An error which can be returned when parsing an integer.
pub struct ParseIntError {
    pub(crate) kind: IntErrorKind,
}

impl ParseIntError {
    /// Outputs the detailed cause of parsing an integer failing.
    #[inline]
    pub const fn kind(&self) -> &IntErrorKind {
        &self.kind
    }
}

impl Clone for ParseIntError {
    #[inline]
    fn clone(&self) -> Self {
        ParseIntError { kind: self.kind }
    }
}
#[automatically_derived]
impl PartialEq for ParseIntError {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind
    }
}
impl Eq for ParseIntError {}

impl fmt::Debug for ParseIntError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ParseIntError")
            .field("kind", &self.kind)
            .finish()
    }
}

impl fmt::Display for ParseIntError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let msg = match self.kind {
            IntErrorKind::Empty => "cannot parse integer from empty string",
            IntErrorKind::InvalidDigit => "invalid digit found in string",
            IntErrorKind::PosOverflow => "number too large to fit in target type",
            IntErrorKind::NegOverflow => "number too small to fit in target type",
            IntErrorKind::Zero => "number would be zero for non-zero type",
        };
        f.write_str(msg)
    }
}

impl crate::error::Error for ParseIntError {}

#[inline]
const fn char_to_digit(b: u8, radix: u32) -> crate::option::Option<u32> {
    let d = match b {
        b'0'..=b'9' => (b - b'0') as u32,
        b'a'..=b'z' => (b - b'a') as u32 + 10,
        b'A'..=b'Z' => (b - b'A') as u32 + 10,
        _ => return crate::option::Option::None,
    };
    if d < radix {
        crate::option::Option::Some(d)
    } else {
        crate::option::Option::None
    }
}

#[cold]
#[inline(never)]
#[cfg_attr(silk_rustc, track_caller)]
const fn radix_fail(radix: u32) -> ! {
    let args = [fmt::ArgumentV1::new(&radix, fmt::Display::fmt)];
    let pieces = ["from_ascii_bytes_radix: radix must lie in the range `[2, 36]` - found ", ""];
    crate::panicking::panic_fmt(fmt::Arguments::new_v1(&pieces, &args))
}

/// Parses a number whose magnitude is at most `neg` behind a `-`, if `signed`, and `pos` otherwise.
/// The result is the number as the low 64 bits of two's complement.
pub(crate) const fn parse_u64(
    src: &str,
    radix: u32,
    signed: bool,
    neg: u64,
    pos: u64,
) -> Result<u64, ParseIntError> {
    if radix < 2 || radix > 36 {
        radix_fail(radix)
    }
    let bytes = src.as_bytes();
    let len = bytes.len();
    if len == 0 {
        return Err(ParseIntError { kind: IntErrorKind::Empty });
    }
    let is_neg = signed && bytes[0] == b'-';
    let mut i = if is_neg || bytes[0] == b'+' { 1 } else { 0 };
    if i == len {
        return Err(ParseIntError { kind: IntErrorKind::InvalidDigit });
    }
    let limit = if is_neg { neg } else { pos };
    let r = radix as u64;
    let cut = limit / r;
    let mut acc = 0u64;
    while i < len {
        let mut d = (bytes[i] ^ b'0') as u64;
        if d > 9 {
            let letter = bytes[i] | 0x20;
            if letter < b'a' || letter > b'z' {
                return Err(ParseIntError { kind: IntErrorKind::InvalidDigit });
            }
            d = (letter - b'a') as u64 + 10;
        }
        if d >= r {
            return Err(ParseIntError { kind: IntErrorKind::InvalidDigit });
        }
        if acc > cut || (acc == cut && d > limit - cut * r) {
            return Err(ParseIntError {
                kind: if is_neg { IntErrorKind::NegOverflow } else { IntErrorKind::PosOverflow },
            });
        }
        acc = acc * r + d;
        i += 1;
    }
    Ok(if is_neg { (!acc).wrapping_add(1) } else { acc })
}

pub(crate) const fn parse_unsigned_u128(
    src: &str,
    radix: u32,
    max_val: u128,
) -> Result<u128, ParseIntError> {
    if radix < 2 || radix > 36 {
        radix_fail(radix)
    }
    let bytes = src.as_bytes();
    if bytes.is_empty() {
        return Err(ParseIntError {
            kind: IntErrorKind::Empty,
        });
    }
    let start = if bytes[0] == b'+' {
        if bytes.len() == 1 {
            return Err(ParseIntError {
                kind: IntErrorKind::InvalidDigit,
            });
        }
        1
    } else {
        0
    };

    let mut acc: u128 = 0;
    let r = radix as u128;
    let mut i = start;
    while i < bytes.len() {
        let d = match char_to_digit(bytes[i], radix) {
            crate::option::Option::Some(v) => v as u128,
            crate::option::Option::None => {
                return Err(ParseIntError {
                    kind: IntErrorKind::InvalidDigit,
                });
            }
        };
        if acc > (max_val - d) / r {
            return Err(ParseIntError {
                kind: IntErrorKind::PosOverflow,
            });
        }
        acc = acc * r + d;
        i += 1;
    }
    Ok(acc)
}

pub(crate) const fn parse_signed_i128(
    src: &str,
    radix: u32,
    min_abs: u128,
    max_val: u128,
) -> Result<i128, ParseIntError> {
    if radix < 2 || radix > 36 {
        radix_fail(radix)
    }
    let bytes = src.as_bytes();
    if bytes.is_empty() {
        return Err(ParseIntError {
            kind: IntErrorKind::Empty,
        });
    }
    let (is_neg, start) = match bytes[0] {
        b'-' => (true, 1usize),
        b'+' => (false, 1usize),
        _ => (false, 0usize),
    };
    if start >= bytes.len() {
        return Err(ParseIntError {
            kind: IntErrorKind::InvalidDigit,
        });
    }

    let limit = if is_neg { min_abs } else { max_val };
    let mut acc: u128 = 0;
    let r = radix as u128;
    let mut i = start;
    while i < bytes.len() {
        let d = match char_to_digit(bytes[i], radix) {
            crate::option::Option::Some(v) => v as u128,
            crate::option::Option::None => {
                return Err(ParseIntError {
                    kind: IntErrorKind::InvalidDigit,
                });
            }
        };
        if acc > (limit - d) / r {
            return Err(ParseIntError {
                kind: if is_neg { IntErrorKind::NegOverflow } else { IntErrorKind::PosOverflow },
            });
        }
        acc = acc * r + d;
        i += 1;
    }

    if is_neg {
        if acc == 0 {
            Ok(0)
        } else if acc == (i128::MIN as u128) {
            Ok(i128::MIN)
        } else {
            Ok(-(acc as i128))
        }
    } else {
        Ok(acc as i128)
    }
}
