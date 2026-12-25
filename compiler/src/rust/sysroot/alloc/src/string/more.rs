//! `String` functions and conversions that build on the basic ones, and `Drain`.

use core::fmt;
use core::iter::FusedIterator;
use core::ops::RangeBounds;
use core::str;

use super::{FromUtf8Error, String};
use crate::borrow::Cow;
use crate::vec::{self, Vec};

/// The text is not UTF-16.
#[derive(Debug)]
pub struct FromUtf16Error {
    kind: FromUtf16ErrorKind,
}

#[derive(Debug)]
enum FromUtf16ErrorKind {
    LoneSurrogate,
    OddBytes,
}

impl fmt::Display for FromUtf16Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(match self.kind {
            FromUtf16ErrorKind::LoneSurrogate => "invalid utf-16: lone surrogate found",
            FromUtf16ErrorKind::OddBytes => "invalid utf-16: odd number of bytes",
        })
    }
}

impl core::error::Error for FromUtf16Error {}

/// The error of parsing a `String`, which cannot fail.
pub type ParseError = core::convert::Infallible;

fn decode(units: impl Iterator<Item = u16>, capacity: usize) -> Result<String, FromUtf16Error> {
    let mut text = String::with_capacity(capacity);
    for c in char::decode_utf16(units) {
        match c {
            Ok(c) => text.push(c),
            Err(_) => return Err(FromUtf16Error { kind: FromUtf16ErrorKind::LoneSurrogate }),
        }
    }
    Ok(text)
}

fn decode_lossy(units: impl Iterator<Item = u16>) -> String {
    char::decode_utf16(units).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)).collect()
}

impl String {
    /// The text with the UTF-16 encoding `v`.
    pub fn from_utf16(v: &[u16]) -> Result<String, FromUtf16Error> {
        decode(v.iter().copied(), v.len())
    }

    /// The text with the UTF-16 encoding `v`, with replacement characters for what is invalid.
    pub fn from_utf16_lossy(v: &[u16]) -> String {
        decode_lossy(v.iter().copied())
    }

    /// The text with the little-endian UTF-16 encoding `v`.
    pub fn from_utf16le(v: &[u8]) -> Result<String, FromUtf16Error> {
        match v.as_chunks::<2>() {
            (units, []) => decode(units.iter().map(|b| u16::from_le_bytes(*b)), units.len()),
            _ => Err(FromUtf16Error { kind: FromUtf16ErrorKind::OddBytes }),
        }
    }

    /// The text with the little-endian UTF-16 encoding `v`, with replacement characters for what is invalid.
    pub fn from_utf16le_lossy(v: &[u8]) -> String {
        let (units, rest) = v.as_chunks::<2>();
        let mut text = decode_lossy(units.iter().map(|b| u16::from_le_bytes(*b)));
        if !rest.is_empty() {
            text.push(char::REPLACEMENT_CHARACTER);
        }
        text
    }

    /// The text with the big-endian UTF-16 encoding `v`.
    pub fn from_utf16be(v: &[u8]) -> Result<String, FromUtf16Error> {
        match v.as_chunks::<2>() {
            (units, []) => decode(units.iter().map(|b| u16::from_be_bytes(*b)), units.len()),
            _ => Err(FromUtf16Error { kind: FromUtf16ErrorKind::OddBytes }),
        }
    }

    /// The text with the big-endian UTF-16 encoding `v`, with replacement characters for what is invalid.
    pub fn from_utf16be_lossy(v: &[u8]) -> String {
        let (units, rest) = v.as_chunks::<2>();
        let mut text = decode_lossy(units.iter().map(|b| u16::from_be_bytes(*b)));
        if !rest.is_empty() {
            text.push(char::REPLACEMENT_CHARACTER);
        }
        text
    }

    /// The bytes as text, with replacement characters for what is invalid.
    pub fn from_utf8_lossy_owned(v: Vec<u8>) -> String {
        match String::from_utf8(v) {
            Ok(text) => text,
            Err(e) => e.into_utf8_lossy(),
        }
    }

    /// Adds a copy of the part `src` at the end.
    #[track_caller]
    pub fn extend_from_within<R: RangeBounds<usize>>(&mut self, src: R) {
        let (start, end) = crate::vec::resolve_range(&src, self.len());
        assert!(self.is_char_boundary(start));
        assert!(self.is_char_boundary(end));
        self.vec.extend_from_within(start..end);
    }
}

impl FromUtf8Error {
    /// The bytes as text, with replacement characters for what is invalid.
    pub fn into_utf8_lossy(self) -> String {
        String::from_utf8_lossy(self.as_bytes()).into_owned()
    }
}

impl TryFrom<Vec<u8>> for String {
    type Error = FromUtf8Error;

    fn try_from(bytes: Vec<u8>) -> Result<Self, FromUtf8Error> {
        String::from_utf8(bytes)
    }
}

macro_rules! text_eq {
    ($($left:ty, $right:ty;)*) => {$(
        impl<'a, 'b> PartialEq<$right> for $left {
            #[inline]
            fn eq(&self, other: &$right) -> bool {
                self[..] == other[..]
            }
        }

        impl<'a, 'b> PartialEq<$left> for $right {
            #[inline]
            fn eq(&self, other: &$left) -> bool {
                self[..] == other[..]
            }
        }
    )*};
}
text_eq! {
    String, str;
    String, &'a str;
    Cow<'a, str>, str;
    Cow<'a, str>, &'b str;
    Cow<'a, str>, String;
}

/// Iterator that takes the characters of a part, see `String::drain`.
pub struct Drain<'a> {
    pub(super) bytes: vec::Drain<'a, u8>,
}

impl Drain<'_> {
    /// The text that is left.
    #[inline]
    pub fn as_str(&self) -> &str {
        unsafe { str::from_utf8_unchecked(self.bytes.as_slice()) }
    }
}

impl Iterator for Drain<'_> {
    type Item = char;

    #[inline]
    fn next(&mut self) -> Option<char> {
        let c = self.as_str().chars().next()?;
        for _ in 0..c.len_utf8() {
            let _ = self.bytes.next();
        }
        Some(c)
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.as_str().chars().size_hint()
    }
}

impl DoubleEndedIterator for Drain<'_> {
    #[inline]
    fn next_back(&mut self) -> Option<char> {
        let c = self.as_str().chars().next_back()?;
        for _ in 0..c.len_utf8() {
            let _ = self.bytes.next_back();
        }
        Some(c)
    }
}

impl FusedIterator for Drain<'_> {}

impl AsRef<str> for Drain<'_> {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl AsRef<[u8]> for Drain<'_> {
    fn as_ref(&self) -> &[u8] {
        self.as_str().as_bytes()
    }
}

impl fmt::Debug for Drain<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Drain").field(&self.as_str()).finish()
    }
}
