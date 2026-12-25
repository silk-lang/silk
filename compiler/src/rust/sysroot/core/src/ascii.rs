//! Operations on ASCII strings and characters.

use crate::clone::Clone;
use crate::fmt;
use crate::iter::{DoubleEndedIterator, ExactSizeIterator, FusedIterator, Iterator};
use crate::option::Option::{self, None, Some};
use crate::result::Result::{Err, Ok};

/// An iterator over the escaped version of a byte (`ascii::escape_default`).
pub struct EscapeDefault {
    range: usize,
    len: usize,
    data: [u8; 4],
}

impl Clone for EscapeDefault {
    #[inline]
    fn clone(&self) -> Self {
        EscapeDefault {
            range: self.range,
            len: self.len,
            data: self.data,
        }
    }
}

/// Returns an iterator that produces an escaped version of a `u8`.
#[inline]
pub fn escape_default(c: u8) -> EscapeDefault {
    let (data, len) = match c {
        b'\t' => ([b'\\', b't', 0, 0], 2usize),
        b'\r' => ([b'\\', b'r', 0, 0], 2usize),
        b'\n' => ([b'\\', b'n', 0, 0], 2usize),
        b'\\' => ([b'\\', b'\\', 0, 0], 2usize),
        b'\'' => ([b'\\', b'\'', 0, 0], 2usize),
        b'"' => ([b'\\', b'"', 0, 0], 2usize),
        0x20..=0x7e => ([c, 0, 0, 0], 1usize),
        _ => {
            const HEX: &[u8; 16] = b"0123456789abcdef";
            (
                [
                    b'\\',
                    b'x',
                    HEX[(c >> 4) as usize],
                    HEX[(c & 0xf) as usize],
                ],
                4usize,
            )
        }
    };
    EscapeDefault {
        range: 0,
        len,
        data,
    }
}

impl Iterator for EscapeDefault {
    type Item = u8;

    #[inline]
    fn next(&mut self) -> Option<u8> {
        if self.range < self.len {
            let b = self.data[self.range];
            self.range += 1;
            Some(b)
        } else {
            None
        }
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let rem = self.len - self.range;
        (rem, Some(rem))
    }
}

impl DoubleEndedIterator for EscapeDefault {
    #[inline]
    fn next_back(&mut self) -> Option<u8> {
        if self.range < self.len {
            self.len -= 1;
            Some(self.data[self.len])
        } else {
            None
        }
    }
}

impl ExactSizeIterator for EscapeDefault {}
impl FusedIterator for EscapeDefault {}

impl fmt::Display for EscapeDefault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = unsafe { crate::str::from_utf8_unchecked(&self.data[self.range..self.len]) };
        f.write_str(s)
    }
}

impl fmt::Debug for EscapeDefault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EscapeDefault").finish_non_exhaustive()
    }
}
