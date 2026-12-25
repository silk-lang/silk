//! `[u8]` as ASCII text.

use crate::ascii;
use crate::clone::Clone;
use crate::fmt::{self, Write};
use crate::iter::{DoubleEndedIterator, ExactSizeIterator, FusedIterator, Iterator};
use crate::option::Option::{self, None, Some};

#[cfg(silk_rustc)]
impl [u8] {
    /// Converts the ASCII letters to upper case in place.
    #[inline]
    pub const fn make_ascii_uppercase(&mut self) {
        let mut i = 0;
        while i < self.len() {
            self[i] = self[i].to_ascii_uppercase();
            i += 1;
        }
    }

    /// Converts the ASCII letters to lower case in place.
    #[inline]
    pub const fn make_ascii_lowercase(&mut self) {
        let mut i = 0;
        while i < self.len() {
            self[i] = self[i].to_ascii_lowercase();
            i += 1;
        }
    }

    /// The bytes with those outside printable ASCII escaped.
    #[inline]
    pub fn escape_ascii(&self) -> EscapeAscii<'_> {
        EscapeAscii { rest: self.iter(), front: None, back: None }
    }

    /// The slice without ASCII whitespace at the start.
    #[inline]
    pub const fn trim_ascii_start(&self) -> &[u8] {
        let mut bytes = self;
        while let [first, rest @ ..] = bytes {
            if !first.is_ascii_whitespace() {
                break;
            }
            bytes = rest;
        }
        bytes
    }

    /// The slice without ASCII whitespace at the end.
    #[inline]
    pub const fn trim_ascii_end(&self) -> &[u8] {
        let mut bytes = self;
        while let [rest @ .., last] = bytes {
            if !last.is_ascii_whitespace() {
                break;
            }
            bytes = rest;
        }
        bytes
    }

    /// The slice without ASCII whitespace at both ends.
    #[inline]
    pub const fn trim_ascii(&self) -> &[u8] {
        self.trim_ascii_start().trim_ascii_end()
    }
}

/// Iterator over escaped bytes, see `<[u8]>::escape_ascii`.
pub struct EscapeAscii<'a> {
    rest: super::Iter<'a, u8>,
    front: Option<ascii::EscapeDefault>,
    back: Option<ascii::EscapeDefault>,
}

impl<'a> Clone for EscapeAscii<'a> {
    fn clone(&self) -> Self {
        EscapeAscii { rest: self.rest.clone(), front: self.front.clone(), back: self.back.clone() }
    }
}

impl<'a> Iterator for EscapeAscii<'a> {
    type Item = u8;

    #[inline]
    fn next(&mut self) -> Option<u8> {
        loop {
            if let Some(e) = &mut self.front {
                if let Some(b) = e.next() {
                    return Some(b);
                }
            }
            match self.rest.next() {
                Some(b) => self.front = Some(ascii::escape_default(*b)),
                None => {
                    self.front = None;
                    return match &mut self.back {
                        Some(e) => e.next(),
                        None => None,
                    };
                }
            }
        }
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let count = |e: &Option<ascii::EscapeDefault>| match e {
            Some(e) => e.len(),
            None => 0,
        };
        let have = count(&self.front) + count(&self.back);
        let n = self.rest.len();
        (n + have, n.checked_mul(4).and_then(|m| m.checked_add(have)))
    }
}

impl<'a> DoubleEndedIterator for EscapeAscii<'a> {
    #[inline]
    fn next_back(&mut self) -> Option<u8> {
        loop {
            if let Some(e) = &mut self.back {
                if let Some(b) = e.next_back() {
                    return Some(b);
                }
            }
            match self.rest.next_back() {
                Some(b) => self.back = Some(ascii::escape_default(*b)),
                None => {
                    self.back = None;
                    return match &mut self.front {
                        Some(e) => e.next_back(),
                        None => None,
                    };
                }
            }
        }
    }
}

impl<'a> FusedIterator for EscapeAscii<'a> {}

impl<'a> fmt::Display for EscapeAscii<'a> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for b in self.clone() {
            try_res!(f.write_char(b as char));
        }
        crate::result::Result::Ok(())
    }
}

impl<'a> fmt::Debug for EscapeAscii<'a> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EscapeAscii").finish_non_exhaustive()
    }
}
