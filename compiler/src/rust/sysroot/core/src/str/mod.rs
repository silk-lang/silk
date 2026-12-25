//! String slice manipulation, UTF-8 validation, iterators, and `FromStr`.

use crate::clone::Clone;
use crate::cmp::{Eq, Ord, Ordering, PartialEq, PartialOrd};
use crate::fmt;
use crate::iter::{DoubleEndedIterator, ExactSizeIterator, FusedIterator, Iterator};
use crate::marker::Copy;
use crate::ops::{
    FnMut, Index, IndexMut, Range, RangeFrom, RangeFull, RangeInclusive, RangeTo, RangeToInclusive,
};
use crate::option::Option::{self, None, Some};
use crate::result::Result::{self, Err, Ok};
use crate::slice::SliceIndex;

mod lossy;
mod more;

pub use crate::prim::ParseBoolError;
pub use lossy::{Utf8Chunk, Utf8Chunks};
#[allow(deprecated)]
pub use more::LinesAny;
pub use more::{EncodeUtf16, RMatchIndices, RMatches, RSplitTerminator};

/// Errors which can occur when attempting to interpret a sequence of `u8` as a string.
pub struct Utf8Error {
    valid_up_to: usize,
    error_len: Option<u8>,
}

impl Utf8Error {
    /// Returns the index in the given string up to which valid UTF-8 was verified.
    #[inline]
    pub const fn valid_up_to(&self) -> usize {
        self.valid_up_to
    }

    /// Provides more information about the failure: `None` means EOF, `Some(n)` is unexpected byte length.
    #[inline]
    pub const fn error_len(&self) -> Option<usize> {
        match self.error_len {
            Some(l) => Some(l as usize),
            None => None,
        }
    }
}

impl Clone for Utf8Error {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}
impl Copy for Utf8Error {}
#[automatically_derived]
impl PartialEq for Utf8Error {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.valid_up_to == other.valid_up_to && self.error_len == other.error_len
    }
}
impl Eq for Utf8Error {}

impl fmt::Debug for Utf8Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Utf8Error")
            .field("valid_up_to", &self.valid_up_to)
            .field("error_len", &self.error_len())
            .finish()
    }
}

impl fmt::Display for Utf8Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.error_len {
            Some(len) => {
                try_res!(f.write_str("invalid utf-8 sequence of "));
                try_res!(fmt::Display::fmt(&len, f));
                try_res!(f.write_str(" bytes from index "));
                fmt::Display::fmt(&self.valid_up_to, f)
            }
            None => {
                try_res!(f.write_str("incomplete utf-8 byte sequence from index "));
                fmt::Display::fmt(&self.valid_up_to, f)
            }
        }
    }
}

impl crate::error::Error for Utf8Error {}

/// Validates a byte slice as UTF-8, returning `Ok(())` or `Err(Utf8Error)`.
pub const fn run_utf8_validation(v: &[u8]) -> Result<(), Utf8Error> {
    let mut index = 0usize;
    let len = v.len();

    while index < len {
        // SWAR / fast ASCII scan in 8-byte blocks when possible
        while index + 8 <= len {
            let chunk = unsafe {
                let p = v.as_ptr().add(index) as *const u64;
                crate::ptr::read_unaligned(p)
            };
            if (chunk & 0x8080_8080_8080_8080u64) != 0 {
                break;
            }
            index += 8;
        }
        while index < len && v[index] < 0x80 {
            index += 1;
        }
        if index >= len {
            break;
        }

        let start = index;
        let first = v[index];
        if first < 0xC2 {
            return Err(Utf8Error {
                valid_up_to: start,
                error_len: Some(1),
            });
        } else if first < 0xE0 {
            if index + 1 >= len {
                return Err(Utf8Error {
                    valid_up_to: start,
                    error_len: None,
                });
            }
            let b1 = v[index + 1];
            if (b1 & 0xC0) != 0x80 {
                return Err(Utf8Error {
                    valid_up_to: start,
                    error_len: Some(1),
                });
            }
            index += 2;
        } else if first < 0xF0 {
            if index + 1 >= len {
                return Err(Utf8Error {
                    valid_up_to: start,
                    error_len: None,
                });
            }
            let b1 = v[index + 1];
            let valid_b1 = match first {
                0xE0 => (0xA0..=0xBF).contains(&b1),
                0xED => (0x80..=0x9F).contains(&b1),
                _ => (0x80..=0xBF).contains(&b1),
            };
            if !valid_b1 {
                return Err(Utf8Error {
                    valid_up_to: start,
                    error_len: Some(1),
                });
            }
            if index + 2 >= len {
                return Err(Utf8Error {
                    valid_up_to: start,
                    error_len: None,
                });
            }
            let b2 = v[index + 2];
            if (b2 & 0xC0) != 0x80 {
                return Err(Utf8Error {
                    valid_up_to: start,
                    error_len: Some(2),
                });
            }
            index += 3;
        } else if first <= 0xF4 {
            if index + 1 >= len {
                return Err(Utf8Error {
                    valid_up_to: start,
                    error_len: None,
                });
            }
            let b1 = v[index + 1];
            let valid_b1 = match first {
                0xF0 => (0x90..=0xBF).contains(&b1),
                0xF4 => (0x80..=0x8F).contains(&b1),
                _ => (0x80..=0xBF).contains(&b1),
            };
            if !valid_b1 {
                return Err(Utf8Error {
                    valid_up_to: start,
                    error_len: Some(1),
                });
            }
            if index + 2 >= len {
                return Err(Utf8Error {
                    valid_up_to: start,
                    error_len: None,
                });
            }
            let b2 = v[index + 2];
            if (b2 & 0xC0) != 0x80 {
                return Err(Utf8Error {
                    valid_up_to: start,
                    error_len: Some(2),
                });
            }
            if index + 3 >= len {
                return Err(Utf8Error {
                    valid_up_to: start,
                    error_len: None,
                });
            }
            let b3 = v[index + 3];
            if (b3 & 0xC0) != 0x80 {
                return Err(Utf8Error {
                    valid_up_to: start,
                    error_len: Some(3),
                });
            }
            index += 4;
        } else {
            return Err(Utf8Error {
                valid_up_to: start,
                error_len: Some(1),
            });
        }
    }

    Ok(())
}

/// Converts a slice of bytes to a string slice.
#[inline]
pub const fn from_utf8(v: &[u8]) -> Result<&str, Utf8Error> {
    match run_utf8_validation(v) {
        Ok(()) => Ok(unsafe { from_utf8_unchecked(v) }),
        Err(e) => Err(e),
    }
}

/// Converts a mutable slice of bytes to a mutable string slice.
#[inline]
pub const fn from_utf8_mut(v: &mut [u8]) -> Result<&mut str, Utf8Error> {
    match run_utf8_validation(v) {
        Ok(()) => Ok(unsafe { from_utf8_unchecked_mut(v) }),
        Err(e) => Err(e),
    }
}

/// Converts a slice of bytes to a string slice without checking that the string contains valid UTF-8.
#[inline(always)]
pub const unsafe fn from_utf8_unchecked(v: &[u8]) -> &str {
    &*(v as *const [u8] as *const str)
}

/// Converts a mutable slice of bytes to a mutable string slice without checking UTF-8 validity.
#[inline(always)]
pub const unsafe fn from_utf8_unchecked_mut(v: &mut [u8]) -> &mut str {
    &mut *(v as *mut [u8] as *mut str)
}

/// A trait to abstract the idea of creating a new instance of a type from a string slice.
pub trait FromStr: Sized {
    type Err;
    fn from_str(s: &str) -> Result<Self, Self::Err>;
}

#[inline]
pub(crate) fn str_eq(a: &str, b: &str) -> bool {
    crate::slice::bytes_eq(a.as_bytes(), b.as_bytes())
}

#[inline]
pub(crate) fn str_cmp(a: &str, b: &str) -> Ordering {
    crate::slice::bytes_cmp(a.as_bytes(), b.as_bytes())
}

// --- Chars, CharIndices, Bytes ---

#[inline]
fn next_code_point(bytes: &[u8]) -> Option<(u32, usize)> {
    if bytes.is_empty() {
        return None;
    }
    let b0 = bytes[0];
    if b0 < 0x80 {
        return Some((b0 as u32, 1));
    }
    if b0 < 0xE0 {
        let ch = (((b0 & 0x1F) as u32) << 6) | ((bytes[1] & 0x3F) as u32);
        return Some((ch, 2));
    }
    if b0 < 0xF0 {
        let ch = (((b0 & 0x0F) as u32) << 12)
            | (((bytes[1] & 0x3F) as u32) << 6)
            | ((bytes[2] & 0x3F) as u32);
        return Some((ch, 3));
    }
    let ch = (((b0 & 0x07) as u32) << 18)
        | (((bytes[1] & 0x3F) as u32) << 12)
        | (((bytes[2] & 0x3F) as u32) << 6)
        | ((bytes[3] & 0x3F) as u32);
    Some((ch, 4))
}

#[inline]
fn next_code_point_back(bytes: &[u8]) -> Option<(u32, usize)> {
    if bytes.is_empty() {
        return None;
    }
    let mut i = bytes.len() - 1;
    while i > 0 && (bytes[i] & 0xC0) == 0x80 {
        i -= 1;
    }
    match next_code_point(&bytes[i..]) {
        Some((cp, width)) => Some((cp, width)),
        None => None,
    }
}

/// An iterator over the `char`s of a string slice.
#[derive(Clone)]
pub struct Chars<'a> {
    bytes: &'a [u8],
}

impl<'a> Chars<'a> {
    #[inline]
    pub fn new(s: &'a str) -> Self {
        Chars {
            bytes: s.as_bytes(),
        }
    }

    #[inline]
    pub fn as_str(&self) -> &'a str {
        unsafe { from_utf8_unchecked(self.bytes) }
    }
}

impl<'a> Iterator for Chars<'a> {
    type Item = char;
    #[inline]
    fn next(&mut self) -> Option<char> {
        if let [first, rest @ ..] = self.bytes {
            if *first < 0x80 {
                self.bytes = rest;
                return Some(*first as char);
            }
        }
        let (cp, width) = match next_code_point(self.bytes) {
            Some(v) => v,
            None => return None,
        };
        self.bytes = &self.bytes[width..];
        Some(unsafe { crate::char::from_u32_unchecked(cp) })
    }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let len = self.bytes.len();
        ((len + 3) / 4, Some(len))
    }
}

impl<'a> DoubleEndedIterator for Chars<'a> {
    #[inline]
    fn next_back(&mut self) -> Option<char> {
        if let [rest @ .., last] = self.bytes {
            if *last < 0x80 {
                self.bytes = rest;
                return Some(*last as char);
            }
        }
        let (cp, width) = match next_code_point_back(self.bytes) {
            Some(v) => v,
            None => return None,
        };
        self.bytes = &self.bytes[..self.bytes.len() - width];
        Some(unsafe { crate::char::from_u32_unchecked(cp) })
    }
}
impl FusedIterator for Chars<'_> {}

impl fmt::Debug for Chars<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Chars(")?;
        f.debug_list().entries(self.clone()).finish()?;
        f.write_str(")")
    }
}

/// An iterator over the `char`s of a string slice, and their positions.
#[derive(Clone, Debug)]
pub struct CharIndices<'a> {
    front_offset: usize,
    iter: Chars<'a>,
}

impl<'a> CharIndices<'a> {
    #[inline]
    pub fn as_str(&self) -> &'a str {
        self.iter.as_str()
    }
}

impl<'a> CharIndices<'a> {
    /// The position of the next character, or the length of the string at the end.
    #[inline]
    pub fn offset(&self) -> usize {
        self.front_offset
    }
}

impl<'a> Iterator for CharIndices<'a> {
    type Item = (usize, char);
    #[inline]
    fn next(&mut self) -> Option<(usize, char)> {
        let pre = self.iter.bytes.len();
        let ch = match self.iter.next() {
            Some(c) => c,
            None => return None,
        };
        let idx = self.front_offset;
        self.front_offset += pre - self.iter.bytes.len();
        Some((idx, ch))
    }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.iter.size_hint()
    }
}

impl<'a> DoubleEndedIterator for CharIndices<'a> {
    #[inline]
    fn next_back(&mut self) -> Option<(usize, char)> {
        let ch = match self.iter.next_back() {
            Some(c) => c,
            None => return None,
        };
        let idx = self.front_offset + self.iter.bytes.len();
        Some((idx, ch))
    }
}
impl FusedIterator for CharIndices<'_> {}

/// An iterator over the bytes of a string slice.
#[derive(Clone)]
pub struct Bytes<'a> {
    iter: crate::slice::Iter<'a, u8>,
}

impl fmt::Debug for Bytes<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Bytes").field(&self.iter.clone().copied()).finish()
    }
}

impl<'a> Iterator for Bytes<'a> {
    type Item = u8;
    #[inline]
    fn next(&mut self) -> Option<u8> {
        self.iter.next().copied()
    }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.iter.size_hint()
    }
}

impl<'a> DoubleEndedIterator for Bytes<'a> {
    #[inline]
    fn next_back(&mut self) -> Option<u8> {
        self.iter.next_back().copied()
    }
}
impl ExactSizeIterator for Bytes<'_> {}
impl FusedIterator for Bytes<'_> {}

// --- Pattern Searching & Splitting ---
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SearchStep {
    Match(usize, usize),
    Reject(usize, usize),
    Done,
}

pub unsafe trait Searcher<'a> {
    fn haystack(&self) -> &'a str;
    fn next(&mut self) -> SearchStep;
    fn next_match(&mut self) -> Option<(usize, usize)> {
        loop {
            match self.next() {
                SearchStep::Match(a, b) => return Some((a, b)),
                SearchStep::Reject(_, _) => continue,
                SearchStep::Done => return None,
            }
        }
    }
}

/// A searcher that finds the same matches from both ends.
pub trait DoubleEndedSearcher<'a>: ReverseSearcher<'a> {}

pub unsafe trait ReverseSearcher<'a>: Searcher<'a> {
    fn next_back(&mut self) -> SearchStep;
    fn next_match_back(&mut self) -> Option<(usize, usize)> {
        loop {
            match self.next_back() {
                SearchStep::Match(a, b) => return Some((a, b)),
                SearchStep::Reject(_, _) => continue,
                SearchStep::Done => return None,
            }
        }
    }
}

pub trait Pattern<'a>: Sized {
    type Searcher: Searcher<'a>;
    fn into_searcher(self, haystack: &'a str) -> Self::Searcher;

    #[inline]
    fn is_contained_in(self, haystack: &'a str) -> bool {
        self.into_searcher(haystack).next_match().is_some()
    }

    #[inline]
    fn is_prefix_of(self, haystack: &'a str) -> bool {
        matches!(self.into_searcher(haystack).next(), SearchStep::Match(0, _))
    }

    #[inline]
    fn strip_prefix_of(self, haystack: &'a str) -> Option<&'a str> {
        match self.into_searcher(haystack).next() {
            SearchStep::Match(0, end) => Some(&haystack.as_bytes()[end..]).map(|b| unsafe { from_utf8_unchecked(b) }),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CharSearcher<'a> {
    haystack: &'a str,
    finger: usize,
    finger_back: usize,
    needle: char,
    utf8_size: usize,
    utf8_encoded: [u8; 4],
}

unsafe impl<'a> Searcher<'a> for CharSearcher<'a> {
    #[inline]
    fn haystack(&self) -> &'a str {
        self.haystack
    }

    #[inline]
    fn next(&mut self) -> SearchStep {
        let bytes = self.haystack.as_bytes();
        if self.finger >= self.finger_back {
            return SearchStep::Done;
        }
        let old = self.finger;
        let (cp, width) = unsafe {
            match next_code_point(&bytes[old..self.finger_back]) {
                Some(v) => v,
                None => return SearchStep::Done,
            }
        };
        self.finger += width;
        if cp == self.needle as u32 {
            SearchStep::Match(old, self.finger)
        } else {
            SearchStep::Reject(old, self.finger)
        }
    }
}

impl<'a> DoubleEndedSearcher<'a> for CharSearcher<'a> {}
unsafe impl<'a> ReverseSearcher<'a> for CharSearcher<'a> {
    #[inline]
    fn next_back(&mut self) -> SearchStep {
        let bytes = self.haystack.as_bytes();
        if self.finger >= self.finger_back {
            return SearchStep::Done;
        }
        let old_back = self.finger_back;
        let (cp, width) = match next_code_point_back(&bytes[self.finger..old_back]) {
            Some(v) => v,
            None => return SearchStep::Done,
        };
        self.finger_back -= width;
        if cp == self.needle as u32 {
            SearchStep::Match(self.finger_back, old_back)
        } else {
            SearchStep::Reject(self.finger_back, old_back)
        }
    }
}

impl<'a> Pattern<'a> for char {
    type Searcher = CharSearcher<'a>;
    #[inline]
    fn into_searcher(self, haystack: &'a str) -> CharSearcher<'a> {
        let mut utf8_encoded = [0u8; 4];
        let utf8_size = crate::char::encode_utf8_raw(self, &mut utf8_encoded).len();
        CharSearcher {
            haystack,
            finger: 0,
            finger_back: haystack.len(),
            needle: self,
            utf8_size,
            utf8_encoded,
        }
    }
}

#[derive(Debug, Clone)]
pub struct StrSearcher<'a, 'b> {
    haystack: &'a str,
    needle: &'b str,
    pos: usize,
    back_pos: usize,
    empty_done: bool,
}

unsafe impl<'a, 'b> Searcher<'a> for StrSearcher<'a, 'b> {
    #[inline]
    fn haystack(&self) -> &'a str {
        self.haystack
    }

    fn next(&mut self) -> SearchStep {
        let hb = self.haystack.as_bytes();
        let nb = self.needle.as_bytes();
        if nb.is_empty() {
            if self.pos > self.back_pos || self.empty_done {
                return SearchStep::Done;
            }
            let p = self.pos;
            if p < self.back_pos {
                let (_, w) = match next_code_point(&hb[p..]) {
                    Some(v) => v,
                    None => (0, 1),
                };
                self.pos += w;
            } else {
                self.empty_done = true;
            }
            return SearchStep::Match(p, p);
        }

        if self.pos + nb.len() > self.back_pos {
            if self.pos >= self.back_pos {
                return SearchStep::Done;
            }
            let old = self.pos;
            self.pos = self.back_pos;
            return SearchStep::Reject(old, self.back_pos);
        }

        if crate::slice::bytes_eq(&hb[self.pos..self.pos + nb.len()], nb) {
            let start = self.pos;
            self.pos += nb.len();
            SearchStep::Match(start, self.pos)
        } else {
            let old = self.pos;
            self.pos += 1;
            SearchStep::Reject(old, self.pos)
        }
    }
}

unsafe impl<'a, 'b> ReverseSearcher<'a> for StrSearcher<'a, 'b> {
    fn next_back(&mut self) -> SearchStep {
        let hb = self.haystack.as_bytes();
        let nb = self.needle.as_bytes();
        if nb.is_empty() {
            if self.back_pos < self.pos || self.empty_done {
                return SearchStep::Done;
            }
            let p = self.back_pos;
            if p > self.pos {
                let (_, w) = match next_code_point_back(&hb[self.pos..p]) {
                    Some(v) => v,
                    None => (0, 1),
                };
                self.back_pos -= w;
            } else {
                self.empty_done = true;
            }
            return SearchStep::Match(p, p);
        }

        if self.back_pos < self.pos + nb.len() {
            if self.pos >= self.back_pos {
                return SearchStep::Done;
            }
            let old = self.back_pos;
            self.back_pos = self.pos;
            return SearchStep::Reject(self.pos, old);
        }

        let start = self.back_pos - nb.len();
        if crate::slice::bytes_eq(&hb[start..self.back_pos], nb) {
            self.back_pos = start;
            SearchStep::Match(start, start + nb.len())
        } else {
            let old = self.back_pos;
            self.back_pos -= 1;
            SearchStep::Reject(self.back_pos, old)
        }
    }
}

impl<'a, 'b> Pattern<'a> for &'b str {
    type Searcher = StrSearcher<'a, 'b>;
    #[inline]
    fn into_searcher(self, haystack: &'a str) -> StrSearcher<'a, 'b> {
        StrSearcher {
            haystack,
            needle: self,
            pos: 0,
            back_pos: haystack.len(),
            empty_done: false,
        }
    }
}

impl<'a, 'b, 'c> Pattern<'a> for &'c &'b str {
    type Searcher = StrSearcher<'a, 'b>;
    #[inline]
    fn into_searcher(self, haystack: &'a str) -> StrSearcher<'a, 'b> {
        (*self).into_searcher(haystack)
    }
}

#[derive(Clone)]
pub struct CharPredicateSearcher<'a, F> {
    haystack: &'a str,
    finger: usize,
    finger_back: usize,
    pred: F,
}

unsafe impl<'a, F: FnMut(char) -> bool> Searcher<'a> for CharPredicateSearcher<'a, F> {
    #[inline]
    fn haystack(&self) -> &'a str {
        self.haystack
    }

    #[inline]
    fn next(&mut self) -> SearchStep {
        let bytes = self.haystack.as_bytes();
        if self.finger >= self.finger_back {
            return SearchStep::Done;
        }
        let old = self.finger;
        let (cp, width) = match next_code_point(&bytes[old..self.finger_back]) {
            Some(v) => v,
            None => return SearchStep::Done,
        };
        self.finger += width;
        let c = unsafe { crate::char::from_u32_unchecked(cp) };
        if (self.pred)(c) {
            SearchStep::Match(old, self.finger)
        } else {
            SearchStep::Reject(old, self.finger)
        }
    }
}

impl<'a, F: FnMut(char) -> bool> DoubleEndedSearcher<'a> for CharPredicateSearcher<'a, F> {}
unsafe impl<'a, F: FnMut(char) -> bool> ReverseSearcher<'a> for CharPredicateSearcher<'a, F> {
    #[inline]
    fn next_back(&mut self) -> SearchStep {
        let bytes = self.haystack.as_bytes();
        if self.finger >= self.finger_back {
            return SearchStep::Done;
        }
        let old_back = self.finger_back;
        let (cp, width) = match next_code_point_back(&bytes[self.finger..old_back]) {
            Some(v) => v,
            None => return SearchStep::Done,
        };
        self.finger_back -= width;
        let c = unsafe { crate::char::from_u32_unchecked(cp) };
        if (self.pred)(c) {
            SearchStep::Match(self.finger_back, old_back)
        } else {
            SearchStep::Reject(self.finger_back, old_back)
        }
    }
}

impl<'a, F: FnMut(char) -> bool> Pattern<'a> for F {
    type Searcher = CharPredicateSearcher<'a, F>;
    #[inline]
    fn into_searcher(self, haystack: &'a str) -> CharPredicateSearcher<'a, F> {
        CharPredicateSearcher {
            haystack,
            finger: 0,
            finger_back: haystack.len(),
            pred: self,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CharSliceSearcher<'a, 'b> {
    haystack: &'a str,
    finger: usize,
    finger_back: usize,
    chars: &'b [char],
}

unsafe impl<'a, 'b> Searcher<'a> for CharSliceSearcher<'a, 'b> {
    #[inline]
    fn haystack(&self) -> &'a str {
        self.haystack
    }

    #[inline]
    fn next(&mut self) -> SearchStep {
        let bytes = self.haystack.as_bytes();
        if self.finger >= self.finger_back {
            return SearchStep::Done;
        }
        let old = self.finger;
        let (cp, width) = match next_code_point(&bytes[old..self.finger_back]) {
            Some(v) => v,
            None => return SearchStep::Done,
        };
        self.finger += width;
        let c = unsafe { crate::char::from_u32_unchecked(cp) };
        if crate::slice::slice_contains(self.chars, &c) {
            SearchStep::Match(old, self.finger)
        } else {
            SearchStep::Reject(old, self.finger)
        }
    }
}

impl<'a, 'b> DoubleEndedSearcher<'a> for CharSliceSearcher<'a, 'b> {}
unsafe impl<'a, 'b> ReverseSearcher<'a> for CharSliceSearcher<'a, 'b> {
    #[inline]
    fn next_back(&mut self) -> SearchStep {
        let bytes = self.haystack.as_bytes();
        if self.finger >= self.finger_back {
            return SearchStep::Done;
        }
        let old_back = self.finger_back;
        let (cp, width) = match next_code_point_back(&bytes[self.finger..old_back]) {
            Some(v) => v,
            None => return SearchStep::Done,
        };
        self.finger_back -= width;
        let c = unsafe { crate::char::from_u32_unchecked(cp) };
        if crate::slice::slice_contains(self.chars, &c) {
            SearchStep::Match(self.finger_back, old_back)
        } else {
            SearchStep::Reject(self.finger_back, old_back)
        }
    }
}

impl<'a, 'b> Pattern<'a> for &'b [char] {
    type Searcher = CharSliceSearcher<'a, 'b>;
    #[inline]
    fn into_searcher(self, haystack: &'a str) -> CharSliceSearcher<'a, 'b> {
        CharSliceSearcher {
            haystack,
            finger: 0,
            finger_back: haystack.len(),
            chars: self,
        }
    }
}

impl<'a, 'b, const N: usize> Pattern<'a> for &'b [char; N] {
    type Searcher = CharSliceSearcher<'a, 'b>;
    #[inline]
    fn into_searcher(self, haystack: &'a str) -> CharSliceSearcher<'a, 'b> {
        (&self[..]).into_searcher(haystack)
    }
}

// --- Split / RSplit / Lines / Whitespace Iterators ---

pub struct Split<'a, P: Pattern<'a>> {
    start: usize,
    end: usize,
    matcher: P::Searcher,
    finished: bool,
    allow_trailing_empty: bool,
}

impl<'a, P: Pattern<'a>> Iterator for Split<'a, P> {
    type Item = &'a str;

    #[inline]
    fn next(&mut self) -> Option<&'a str> {
        if self.finished {
            return None;
        }
        match self.matcher.next_match() {
            Some((a, b)) => {
                let s = unsafe {
                    from_utf8_unchecked(&self.matcher.haystack().as_bytes()[self.start..a])
                };
                self.start = b;
                Some(s)
            }
            None => {
                self.finished = true;
                if self.allow_trailing_empty || self.start < self.end {
                    Some(unsafe {
                        from_utf8_unchecked(
                            &self.matcher.haystack().as_bytes()[self.start..self.end],
                        )
                    })
                } else {
                    None
                }
            }
        }
    }
}

impl<'a, P: Pattern<'a>> Split<'a, P>
where
    P::Searcher: ReverseSearcher<'a>,
{
    #[inline]
    fn from_back(&mut self) -> Option<&'a str> {
        if self.finished {
            return None;
        }
        if !self.allow_trailing_empty {
            self.allow_trailing_empty = true;
            let s = self.from_back();
            if let Some("") = s {
                return self.from_back();
            }
            return s;
        }
        match self.matcher.next_match_back() {
            Some((a, b)) => {
                let s = unsafe {
                    from_utf8_unchecked(&self.matcher.haystack().as_bytes()[b..self.end])
                };
                self.end = a;
                Some(s)
            }
            None => {
                self.finished = true;
                Some(unsafe {
                    from_utf8_unchecked(
                        &self.matcher.haystack().as_bytes()[self.start..self.end],
                    )
                })
            }
        }
    }
}

impl<'a, P: Pattern<'a>> DoubleEndedIterator for Split<'a, P>
where
    P::Searcher: DoubleEndedSearcher<'a>,
{
    #[inline]
    fn next_back(&mut self) -> Option<&'a str> {
        self.from_back()
    }
}
impl<'a, P: Pattern<'a>> FusedIterator for Split<'a, P> {}
impl<'a, P: Pattern<'a>> FusedIterator for RSplit<'a, P> where P::Searcher: ReverseSearcher<'a> {}
impl<'a, P: Pattern<'a>> FusedIterator for SplitN<'a, P> {}

pub struct RSplit<'a, P: Pattern<'a>> {
    inner: Split<'a, P>,
}

impl<'a, P: Pattern<'a>> Iterator for RSplit<'a, P>
where
    P::Searcher: ReverseSearcher<'a>,
{
    type Item = &'a str;
    #[inline]
    fn next(&mut self) -> Option<&'a str> {
        self.inner.from_back()
    }
}

impl<'a, P: Pattern<'a>> DoubleEndedIterator for RSplit<'a, P>
where
    P::Searcher: DoubleEndedSearcher<'a>,
{
    #[inline]
    fn next_back(&mut self) -> Option<&'a str> {
        self.inner.next()
    }
}

pub struct SplitN<'a, P: Pattern<'a>> {
    inner: Split<'a, P>,
    count: usize,
}

impl<'a, P: Pattern<'a>> Iterator for SplitN<'a, P> {
    type Item = &'a str;
    #[inline]
    fn next(&mut self) -> Option<&'a str> {
        if self.count == 0 || self.inner.finished {
            return None;
        }
        self.count -= 1;
        if self.count == 0 {
            self.inner.finished = true;
            Some(unsafe {
                from_utf8_unchecked(
                    &self.inner.matcher.haystack().as_bytes()[self.inner.start..self.inner.end],
                )
            })
        } else {
            self.inner.next()
        }
    }
}

impl<'a, P: Pattern<'a>> Split<'a, P> {
    #[inline]
    fn get_end(&mut self) -> Option<&'a str> {
        if !self.finished {
            self.finished = true;
            if self.allow_trailing_empty || self.start < self.end {
                return Some(unsafe {
                    from_utf8_unchecked(&self.matcher.haystack().as_bytes()[self.start..self.end])
                });
            }
        }
        None
    }
}

pub struct SplitTerminator<'a, P: Pattern<'a>> {
    inner: Split<'a, P>,
}

impl<'a, P: Pattern<'a>> Iterator for SplitTerminator<'a, P> {
    type Item = &'a str;
    #[inline]
    fn next(&mut self) -> Option<&'a str> {
        self.inner.next()
    }
}

impl<'a, P: Pattern<'a>> SplitTerminator<'a, P>
where
    P::Searcher: ReverseSearcher<'a>,
{
    #[inline]
    fn from_back(&mut self) -> Option<&'a str> {
        self.inner.from_back()
    }
}

impl<'a, P: Pattern<'a>> DoubleEndedIterator for SplitTerminator<'a, P>
where
    P::Searcher: DoubleEndedSearcher<'a>,
{
    #[inline]
    fn next_back(&mut self) -> Option<&'a str> {
        self.from_back()
    }
}
impl<'a, P: Pattern<'a>> FusedIterator for SplitTerminator<'a, P> {}

pub struct RSplitN<'a, P: Pattern<'a>> {
    inner: Split<'a, P>,
    count: usize,
}

impl<'a, P: Pattern<'a>> Iterator for RSplitN<'a, P>
where
    P::Searcher: ReverseSearcher<'a>,
{
    type Item = &'a str;
    #[inline]
    fn next(&mut self) -> Option<&'a str> {
        match self.count {
            0 => None,
            1 => {
                self.count = 0;
                self.inner.get_end()
            }
            _ => {
                self.count -= 1;
                self.inner.from_back()
            }
        }
    }
}
impl<'a, P: Pattern<'a>> FusedIterator for RSplitN<'a, P> where P::Searcher: ReverseSearcher<'a> {}

pub struct SplitInclusive<'a, P: Pattern<'a>> {
    inner: Split<'a, P>,
}

impl<'a, P: Pattern<'a>> Iterator for SplitInclusive<'a, P> {
    type Item = &'a str;
    #[inline]
    fn next(&mut self) -> Option<&'a str> {
        if self.inner.finished {
            return None;
        }
        let haystack = self.inner.matcher.haystack();
        match self.inner.matcher.next_match() {
            Some((_, b)) => {
                let elt = unsafe { from_utf8_unchecked(&haystack.as_bytes()[self.inner.start..b]) };
                self.inner.start = b;
                Some(elt)
            }
            None => self.inner.get_end(),
        }
    }
}

impl<'a, P: Pattern<'a>> SplitInclusive<'a, P>
where
    P::Searcher: ReverseSearcher<'a>,
{
    #[inline]
    fn from_back(&mut self) -> Option<&'a str> {
        if self.inner.finished {
            return None;
        }
        if !self.inner.allow_trailing_empty {
            self.inner.allow_trailing_empty = true;
            match self.from_back() {
                Some(elt) if !elt.is_empty() => return Some(elt),
                _ => {
                    if self.inner.finished {
                        return None;
                    }
                }
            }
        }
        let haystack = self.inner.matcher.haystack();
        match self.inner.matcher.next_match_back() {
            Some((_, b)) => {
                let elt = unsafe { from_utf8_unchecked(&haystack.as_bytes()[b..self.inner.end]) };
                self.inner.end = b;
                Some(elt)
            }
            None => {
                self.inner.finished = true;
                Some(unsafe {
                    from_utf8_unchecked(&haystack.as_bytes()[self.inner.start..self.inner.end])
                })
            }
        }
    }
}

impl<'a, P: Pattern<'a>> DoubleEndedIterator for SplitInclusive<'a, P>
where
    P::Searcher: DoubleEndedSearcher<'a>,
{
    #[inline]
    fn next_back(&mut self) -> Option<&'a str> {
        self.from_back()
    }
}
impl<'a, P: Pattern<'a>> FusedIterator for SplitInclusive<'a, P> {}

pub struct Matches<'a, P: Pattern<'a>> {
    matcher: P::Searcher,
}

impl<'a, P: Pattern<'a>> Iterator for Matches<'a, P> {
    type Item = &'a str;
    #[inline]
    fn next(&mut self) -> Option<&'a str> {
        let haystack = self.matcher.haystack();
        match self.matcher.next_match() {
            Some((a, b)) => Some(unsafe { from_utf8_unchecked(&haystack.as_bytes()[a..b]) }),
            None => None,
        }
    }
}

impl<'a, P: Pattern<'a>> Matches<'a, P>
where
    P::Searcher: ReverseSearcher<'a>,
{
    #[inline]
    fn from_back(&mut self) -> Option<&'a str> {
        let haystack = self.matcher.haystack();
        match self.matcher.next_match_back() {
            Some((a, b)) => Some(unsafe { from_utf8_unchecked(&haystack.as_bytes()[a..b]) }),
            None => None,
        }
    }
}

impl<'a, P: Pattern<'a>> DoubleEndedIterator for Matches<'a, P>
where
    P::Searcher: DoubleEndedSearcher<'a>,
{
    #[inline]
    fn next_back(&mut self) -> Option<&'a str> {
        self.from_back()
    }
}
impl<'a, P: Pattern<'a>> FusedIterator for Matches<'a, P> {}

pub struct MatchIndices<'a, P: Pattern<'a>> {
    matcher: P::Searcher,
}

impl<'a, P: Pattern<'a>> Iterator for MatchIndices<'a, P> {
    type Item = (usize, &'a str);
    #[inline]
    fn next(&mut self) -> Option<(usize, &'a str)> {
        let haystack = self.matcher.haystack();
        match self.matcher.next_match() {
            Some((a, b)) => Some((a, unsafe { from_utf8_unchecked(&haystack.as_bytes()[a..b]) })),
            None => None,
        }
    }
}

impl<'a, P: Pattern<'a>> MatchIndices<'a, P>
where
    P::Searcher: ReverseSearcher<'a>,
{
    #[inline]
    fn from_back(&mut self) -> Option<(usize, &'a str)> {
        let haystack = self.matcher.haystack();
        match self.matcher.next_match_back() {
            Some((a, b)) => Some((a, unsafe { from_utf8_unchecked(&haystack.as_bytes()[a..b]) })),
            None => None,
        }
    }
}

impl<'a, P: Pattern<'a>> DoubleEndedIterator for MatchIndices<'a, P>
where
    P::Searcher: DoubleEndedSearcher<'a>,
{
    #[inline]
    fn next_back(&mut self) -> Option<(usize, &'a str)> {
        self.from_back()
    }
}
impl<'a, P: Pattern<'a>> FusedIterator for MatchIndices<'a, P> {}

#[derive(Clone)]
pub struct EscapeDebug<'a> {
    chars: Chars<'a>,
    cur: Option<crate::char::EscapeDebug>,
}

impl<'a> Iterator for EscapeDebug<'a> {
    type Item = char;
    #[inline]
    fn next(&mut self) -> Option<char> {
        loop {
            if let Some(cur) = &mut self.cur {
                if let Some(c) = cur.next() {
                    return Some(c);
                }
            }
            match self.chars.next() {
                Some(c) => self.cur = Some(crate::char::escape_debug(c)),
                None => return None,
            }
        }
    }
}
impl<'a> FusedIterator for EscapeDebug<'a> {}

impl<'a> fmt::Display for EscapeDebug<'a> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(cur) = &self.cur {
            try_res!(fmt::Display::fmt(cur, f));
        }
        let mut chars = self.chars.clone();
        while let Some(c) = chars.next() {
            try_res!(fmt::Display::fmt(&crate::char::escape_debug(c), f));
        }
        Ok(())
    }
}

impl<'a> fmt::Debug for EscapeDebug<'a> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EscapeDebug").finish_non_exhaustive()
    }
}

#[derive(Clone)]
pub struct EscapeDefault<'a> {
    chars: Chars<'a>,
    cur: Option<crate::char::EscapeDefault>,
}

impl<'a> Iterator for EscapeDefault<'a> {
    type Item = char;
    #[inline]
    fn next(&mut self) -> Option<char> {
        loop {
            if let Some(cur) = &mut self.cur {
                if let Some(c) = cur.next() {
                    return Some(c);
                }
            }
            match self.chars.next() {
                Some(c) => self.cur = Some(crate::char::escape_default(c)),
                None => return None,
            }
        }
    }
}
impl<'a> FusedIterator for EscapeDefault<'a> {}

impl<'a> fmt::Display for EscapeDefault<'a> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(cur) = &self.cur {
            try_res!(fmt::Display::fmt(cur, f));
        }
        let mut chars = self.chars.clone();
        while let Some(c) = chars.next() {
            try_res!(fmt::Display::fmt(&crate::char::escape_default(c), f));
        }
        Ok(())
    }
}

impl<'a> fmt::Debug for EscapeDefault<'a> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EscapeDefault").finish_non_exhaustive()
    }
}

#[derive(Clone)]
pub struct EscapeUnicode<'a> {
    chars: Chars<'a>,
    cur: Option<crate::char::EscapeUnicode>,
}

impl<'a> Iterator for EscapeUnicode<'a> {
    type Item = char;
    #[inline]
    fn next(&mut self) -> Option<char> {
        loop {
            if let Some(cur) = &mut self.cur {
                if let Some(c) = cur.next() {
                    return Some(c);
                }
            }
            match self.chars.next() {
                Some(c) => self.cur = Some(crate::char::escape_unicode(c)),
                None => return None,
            }
        }
    }
}
impl<'a> FusedIterator for EscapeUnicode<'a> {}

impl<'a> fmt::Display for EscapeUnicode<'a> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(cur) = &self.cur {
            try_res!(fmt::Display::fmt(cur, f));
        }
        let mut chars = self.chars.clone();
        while let Some(c) = chars.next() {
            try_res!(fmt::Display::fmt(&crate::char::escape_unicode(c), f));
        }
        Ok(())
    }
}

impl<'a> fmt::Debug for EscapeUnicode<'a> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EscapeUnicode").finish_non_exhaustive()
    }
}

#[derive(Clone)]
#[derive(Debug)]
pub struct Lines<'a> {
    bytes: &'a [u8],
}

impl<'a> Iterator for Lines<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<&'a str> {
        if self.bytes.is_empty() {
            return None;
        }
        let mut i = 0;
        while i < self.bytes.len() {
            if self.bytes[i] == b'\n' {
                let line_end = if i > 0 && self.bytes[i - 1] == b'\r' {
                    i - 1
                } else {
                    i
                };
                let line = unsafe { from_utf8_unchecked(&self.bytes[..line_end]) };
                self.bytes = &self.bytes[i + 1..];
                return Some(line);
            }
            i += 1;
        }
        let line = unsafe { from_utf8_unchecked(self.bytes) };
        self.bytes = &[];
        Some(line)
    }
}

impl FusedIterator for Lines<'_> {}

#[derive(Clone)]
#[derive(Debug)]
pub struct SplitWhitespace<'a> {
    s: &'a str,
}

impl<'a> Iterator for SplitWhitespace<'a> {
    type Item = &'a str;
    fn next(&mut self) -> Option<&'a str> {
        self.s = str_trim_start(self.s);
        if self.s.is_empty() {
            return None;
        }
        let mut ci = Chars::new(self.s);
        let mut end = 0usize;
        while let Some(c) = ci.next() {
            if crate::char::is_whitespace(c) {
                break;
            }
            end += crate::char::len_utf8(c);
        }
        let (tok, rest) = str_split_at(self.s, end);
        self.s = rest;
        Some(tok)
    }
}

impl FusedIterator for SplitWhitespace<'_> {}

impl<'a> DoubleEndedIterator for SplitWhitespace<'a> {
    fn next_back(&mut self) -> Option<&'a str> {
        self.s = str_trim_end(self.s);
        if self.s.is_empty() {
            return None;
        }
        let mut ci = Chars::new(self.s);
        let mut pos = 0usize;
        let mut start = 0usize;
        while let Some(c) = ci.next() {
            pos += crate::char::len_utf8(c);
            if crate::char::is_whitespace(c) {
                start = pos;
            }
        }
        let (rest, tok) = str_split_at(self.s, start);
        self.s = rest;
        Some(tok)
    }
}

#[derive(Clone)]
#[derive(Debug)]
pub struct SplitAsciiWhitespace<'a> {
    s: &'a str,
}

impl<'a> Iterator for SplitAsciiWhitespace<'a> {
    type Item = &'a str;
    fn next(&mut self) -> Option<&'a str> {
        let mut bytes = self.s.as_bytes();
        let mut start = 0usize;
        while start < bytes.len() && bytes[start].is_ascii_whitespace() {
            start += 1;
        }
        if start >= bytes.len() {
            self.s = "";
            return None;
        }
        let mut end = start;
        while end < bytes.len() && !bytes[end].is_ascii_whitespace() {
            end += 1;
        }
        let tok = unsafe { from_utf8_unchecked(&bytes[start..end]) };
        self.s = unsafe { from_utf8_unchecked(&bytes[end..]) };
        Some(tok)
    }
}

// --- Portable `str` Algorithm Functions ---

#[inline]
pub const fn str_is_char_boundary(s: &str, index: usize) -> bool {
    if index == 0 {
        return true;
    }
    let bytes = s.as_bytes();
    if index == bytes.len() {
        return true;
    }
    if index > bytes.len() {
        return false;
    }
    (bytes[index] as i8) >= -0x40
}

#[cold]
#[inline(never)]
#[cfg_attr(silk_rustc, track_caller)]
fn str_index_oob_fail(which: &'static str, index: usize, len: usize) -> ! {
    let args = [
        crate::fmt::ArgumentV1::new(&which, crate::fmt::Display::fmt),
        crate::fmt::ArgumentV1::new(&index, crate::fmt::Display::fmt),
        crate::fmt::ArgumentV1::new(&len, crate::fmt::Display::fmt),
    ];
    let pieces = ["", " byte index ", " is out of bounds for string of length ", ""];
    crate::panicking::panic_fmt(crate::fmt::Arguments::new_v1(&pieces, &args))
}

#[cold]
#[inline(never)]
#[cfg_attr(silk_rustc, track_caller)]
fn str_index_boundary_fail(s: &str, which: &'static str, index: usize) -> ! {
    let mut floor = index;
    while !str_is_char_boundary(s, floor) {
        floor -= 1;
    }
    let ch = unsafe { from_utf8_unchecked(&s.as_bytes()[floor..]) }
        .chars()
        .next()
        .unwrap_or('\0');
    let ch_end = floor + ch.len_utf8();
    let args = [
        crate::fmt::ArgumentV1::new(&which, crate::fmt::Display::fmt),
        crate::fmt::ArgumentV1::new(&index, crate::fmt::Display::fmt),
        crate::fmt::ArgumentV1::new(&ch, crate::fmt::Debug::fmt),
        crate::fmt::ArgumentV1::new(&floor, crate::fmt::Display::fmt),
        crate::fmt::ArgumentV1::new(&ch_end, crate::fmt::Display::fmt),
    ];
    let pieces = [
        "",
        " byte index ",
        " is not a char boundary; it is inside ",
        " (bytes ",
        "..",
        " of string)",
    ];
    crate::panicking::panic_fmt(crate::fmt::Arguments::new_v1(&pieces, &args))
}

/// Panics for a failed `str` slice of `begin..end`, with rustc's library text.
#[cold]
#[inline(never)]
#[cfg_attr(silk_rustc, track_caller)]
pub(crate) fn str_slice_error_fail(s: &str, begin: usize, end: usize) -> ! {
    let len = s.len();
    if begin > len {
        str_index_oob_fail("start", begin, len)
    }
    if end > len {
        str_index_oob_fail("end", end, len)
    }
    if begin > end {
        let args = [
            crate::fmt::ArgumentV1::new(&begin, crate::fmt::Display::fmt),
            crate::fmt::ArgumentV1::new(&end, crate::fmt::Display::fmt),
        ];
        let pieces = ["byte range starts at ", " but ends at ", ""];
        crate::panicking::panic_fmt(crate::fmt::Arguments::new_v1(&pieces, &args))
    }
    if !str_is_char_boundary(s, begin) {
        str_index_boundary_fail(s, "start", begin)
    }
    if !str_is_char_boundary(s, end) {
        str_index_boundary_fail(s, "end", end)
    }
    // Only an inclusive range whose end equals `len` gets here.
    str_index_oob_fail("end", end, len)
}

#[inline]
#[cfg_attr(silk_rustc, track_caller)]
pub const fn str_split_at(s: &str, mid: usize) -> (&str, &str) {
    if !str_is_char_boundary(s, mid) {
        str_slice_error_fail(s, 0, mid)
    }
    let (a, b) = s.as_bytes().split_at(mid);
    unsafe { (from_utf8_unchecked(a), from_utf8_unchecked(b)) }
}

#[inline]
#[cfg_attr(silk_rustc, track_caller)]
pub const fn str_split_at_mut(s: &mut str, mid: usize) -> (&mut str, &mut str) {
    if !str_is_char_boundary(s, mid) {
        str_slice_error_fail(s, 0, mid)
    }
    let bytes = unsafe { s.as_bytes_mut() };
    let (a, b) = bytes.split_at_mut(mid);
    unsafe { (from_utf8_unchecked_mut(a), from_utf8_unchecked_mut(b)) }
}

#[inline]
pub fn str_chars(s: &str) -> Chars<'_> {
    Chars::new(s)
}

#[inline]
pub fn str_char_indices(s: &str) -> CharIndices<'_> {
    CharIndices {
        front_offset: 0,
        iter: Chars::new(s),
    }
}

#[inline]
pub fn str_bytes(s: &str) -> Bytes<'_> {
    Bytes {
        iter: crate::slice::Iter::new(s.as_bytes()),
    }
}

#[inline]
pub fn str_split<'a, P: Pattern<'a>>(s: &'a str, pat: P) -> Split<'a, P> {
    Split {
        start: 0,
        end: s.len(),
        matcher: pat.into_searcher(s),
        finished: false,
        allow_trailing_empty: true,
    }
}

#[inline]
pub fn str_rsplit<'a, P: Pattern<'a>>(s: &'a str, pat: P) -> RSplit<'a, P>
where
    P::Searcher: ReverseSearcher<'a>,
{
    RSplit {
        inner: str_split(s, pat),
    }
}

#[inline]
pub fn str_splitn<'a, P: Pattern<'a>>(s: &'a str, n: usize, pat: P) -> SplitN<'a, P> {
    SplitN {
        inner: str_split(s, pat),
        count: n,
    }
}

#[inline]
pub fn str_split_terminator<'a, P: Pattern<'a>>(s: &'a str, pat: P) -> SplitTerminator<'a, P> {
    let mut inner = str_split(s, pat);
    inner.allow_trailing_empty = false;
    SplitTerminator { inner }
}

#[inline]
pub fn str_rsplitn<'a, P: Pattern<'a>>(s: &'a str, n: usize, pat: P) -> RSplitN<'a, P>
where
    P::Searcher: ReverseSearcher<'a>,
{
    RSplitN {
        inner: str_split(s, pat),
        count: n,
    }
}

#[inline]
pub fn str_split_inclusive<'a, P: Pattern<'a>>(s: &'a str, pat: P) -> SplitInclusive<'a, P> {
    let mut inner = str_split(s, pat);
    inner.allow_trailing_empty = false;
    SplitInclusive { inner }
}

#[inline]
pub fn str_matches<'a, P: Pattern<'a>>(s: &'a str, pat: P) -> Matches<'a, P> {
    Matches {
        matcher: pat.into_searcher(s),
    }
}

#[inline]
pub fn str_match_indices<'a, P: Pattern<'a>>(s: &'a str, pat: P) -> MatchIndices<'a, P> {
    MatchIndices {
        matcher: pat.into_searcher(s),
    }
}

#[inline]
pub fn str_escape_debug(s: &str) -> EscapeDebug<'_> {
    EscapeDebug {
        chars: str_chars(s),
        cur: None,
    }
}

#[inline]
pub fn str_escape_default(s: &str) -> EscapeDefault<'_> {
    EscapeDefault {
        chars: str_chars(s),
        cur: None,
    }
}

#[inline]
pub fn str_escape_unicode(s: &str) -> EscapeUnicode<'_> {
    EscapeUnicode {
        chars: str_chars(s),
        cur: None,
    }
}

#[inline]
pub fn str_split_once<'a, P: Pattern<'a>>(s: &'a str, delimiter: P) -> Option<(&'a str, &'a str)> {
    let (start, end) = match delimiter.into_searcher(s).next_match() {
        Some(v) => v,
        None => return None,
    };
    let bytes = s.as_bytes();
    unsafe {
        Some((
            from_utf8_unchecked(&bytes[..start]),
            from_utf8_unchecked(&bytes[end..]),
        ))
    }
}

#[inline]
pub fn str_rsplit_once<'a, P: Pattern<'a>>(
    s: &'a str,
    delimiter: P,
) -> Option<(&'a str, &'a str)>
where
    P::Searcher: ReverseSearcher<'a>,
{
    let (start, end) = match delimiter.into_searcher(s).next_match_back() {
        Some(v) => v,
        None => return None,
    };
    let bytes = s.as_bytes();
    unsafe {
        Some((
            from_utf8_unchecked(&bytes[..start]),
            from_utf8_unchecked(&bytes[end..]),
        ))
    }
}

#[inline]
pub fn str_trim_start_matches<'a, P: Pattern<'a>>(s: &'a str, pat: P) -> &'a str {
    let mut searcher = pat.into_searcher(s);
    let mut i = 0usize;
    loop {
        match searcher.next() {
            SearchStep::Match(a, b) if a == i => i = b,
            _ => break,
        }
    }
    unsafe { from_utf8_unchecked(&s.as_bytes()[i..]) }
}

#[inline]
pub fn str_trim_end_matches<'a, P: Pattern<'a>>(s: &'a str, pat: P) -> &'a str
where
    P::Searcher: ReverseSearcher<'a>,
{
    let mut searcher = pat.into_searcher(s);
    let mut i = s.len();
    loop {
        match searcher.next_back() {
            SearchStep::Match(a, b) if b == i => i = a,
            _ => break,
        }
    }
    unsafe { from_utf8_unchecked(&s.as_bytes()[..i]) }
}

#[inline]
pub fn str_trim_matches<'a, P: Pattern<'a>>(s: &'a str, pat: P) -> &'a str
where
    P::Searcher: ReverseSearcher<'a>,
{
    let mut searcher = pat.into_searcher(s);
    let mut front = 0usize;
    let mut back = s.len();
    loop {
        match searcher.next() {
            SearchStep::Match(a, b) if a == front => front = b,
            _ => break,
        }
    }
    if front < back {
        // Re-search remaining slice from the back so `next_back` doesn't collide
        let mut back_pos = back - front;
        let rem = unsafe { from_utf8_unchecked(&s.as_bytes()[front..back]) };
        let mut bytes = rem.as_bytes();
        // Actually we need `pat` only once! Notice `searcher` ALREADY knows `finger`..`finger_back` or `pos`..`back_pos`!
        let _ = (bytes, &mut back_pos);
        loop {
            match searcher.next_back() {
                SearchStep::Match(a, b) if b == back => back = a,
                _ => break,
            }
        }
    }
    if front > back {
        back = front;
    }
    unsafe { from_utf8_unchecked(&s.as_bytes()[front..back]) }
}

#[inline]
pub fn str_trim_start(s: &str) -> &str {
    str_trim_start_matches(s, crate::char::is_whitespace)
}

#[inline]
pub fn str_trim_end(s: &str) -> &str {
    str_trim_end_matches(s, crate::char::is_whitespace)
}

#[inline]
pub fn str_trim(s: &str) -> &str {
    str_trim_matches(s, crate::char::is_whitespace)
}

#[inline]
pub fn str_starts_with<'a, P: Pattern<'a>>(s: &'a str, pat: P) -> bool {
    pat.is_prefix_of(s)
}

#[inline]
pub fn str_ends_with<'a, P: Pattern<'a>>(s: &'a str, pat: P) -> bool
where
    P::Searcher: ReverseSearcher<'a>,
{
    matches!(
        pat.into_searcher(s).next_back(),
        SearchStep::Match(_, end) if end == s.len()
    )
}

#[inline]
pub fn str_contains<'a, P: Pattern<'a>>(s: &'a str, pat: P) -> bool {
    pat.is_contained_in(s)
}

#[inline]
pub fn str_find<'a, P: Pattern<'a>>(s: &'a str, pat: P) -> Option<usize> {
    match pat.into_searcher(s).next_match() {
        Some((start, _)) => Some(start),
        None => None,
    }
}

#[inline]
pub fn str_rfind<'a, P: Pattern<'a>>(s: &'a str, pat: P) -> Option<usize>
where
    P::Searcher: ReverseSearcher<'a>,
{
    match pat.into_searcher(s).next_match_back() {
        Some((start, _)) => Some(start),
        None => None,
    }
}

#[inline]
pub fn str_strip_prefix<'a, P: Pattern<'a>>(s: &'a str, pat: P) -> Option<&'a str> {
    pat.strip_prefix_of(s)
}

#[inline]
pub fn str_strip_suffix<'a, P: Pattern<'a>>(s: &'a str, pat: P) -> Option<&'a str>
where
    P::Searcher: ReverseSearcher<'a>,
{
    match pat.into_searcher(s).next_back() {
        SearchStep::Match(start, end) if end == s.len() => {
            Some(unsafe { from_utf8_unchecked(&s.as_bytes()[..start]) })
        }
        _ => None,
    }
}

#[inline]
pub fn str_lines(s: &str) -> Lines<'_> {
    Lines {
        bytes: s.as_bytes(),
    }
}

#[inline]
pub fn str_split_whitespace(s: &str) -> SplitWhitespace<'_> {
    SplitWhitespace { s }
}

#[inline]
pub fn str_split_ascii_whitespace(s: &str) -> SplitAsciiWhitespace<'_> {
    SplitAsciiWhitespace { s }
}

#[inline]
pub fn str_parse<T: FromStr>(s: &str) -> Result<T, T::Err> {
    T::from_str(s)
}

#[inline]
pub const fn str_eq_ignore_ascii_case(a: &str, b: &str) -> bool {
    let ba = a.as_bytes();
    let bb = b.as_bytes();
    if ba.len() != bb.len() {
        return false;
    }
    let mut i = 0;
    while i < ba.len() {
        let mut ca = ba[i];
        let mut cb = bb[i];
        if ca >= b'A' && ca <= b'Z' {
            ca += 32;
        }
        if cb >= b'A' && cb <= b'Z' {
            cb += 32;
        }
        if ca != cb {
            return false;
        }
        i += 1;
    }
    true
}

#[cfg(silk_rustc)]
impl SliceIndex<str> for Range<usize> {
    type Output = str;

    #[inline]
    fn get(self, slice: &str) -> Option<&str> {
        if self.start <= self.end
            && str_is_char_boundary(slice, self.start)
            && str_is_char_boundary(slice, self.end)
        {
            Some(unsafe { &*self.get_unchecked(slice) })
        } else {
            None
        }
    }

    #[inline]
    fn get_mut(self, slice: &mut str) -> Option<&mut str> {
        if self.start <= self.end
            && str_is_char_boundary(slice, self.start)
            && str_is_char_boundary(slice, self.end)
        {
            Some(unsafe { &mut *self.get_unchecked_mut(slice) })
        } else {
            None
        }
    }

    #[inline]
    unsafe fn get_unchecked(self, slice: *const str) -> *const str {
        let p = (slice as *const u8).add(self.start);
        crate::ptr::slice_from_raw_parts(p, self.end - self.start) as *const str
    }

    #[inline]
    unsafe fn get_unchecked_mut(self, slice: *mut str) -> *mut str {
        let p = (slice as *mut u8).add(self.start);
        crate::ptr::slice_from_raw_parts_mut(p, self.end - self.start) as *mut str
    }

    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    fn index(self, slice: &str) -> &str {
        let (start, end) = (self.start, self.end);
        match self.get(slice) {
            Some(s) => s,
            None => str_slice_error_fail(slice, start, end),
        }
    }

    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    fn index_mut(self, slice: &mut str) -> &mut str {
        if self.start <= self.end
            && str_is_char_boundary(slice, self.start)
            && str_is_char_boundary(slice, self.end)
        {
            return unsafe { &mut *self.get_unchecked_mut(slice) };
        }
        str_slice_error_fail(slice, self.start, self.end)
    }
}

#[cfg(silk_rustc)]
impl SliceIndex<str> for RangeTo<usize> {
    type Output = str;

    #[inline]
    fn get(self, slice: &str) -> Option<&str> {
        (0..self.end).get(slice)
    }

    #[inline]
    fn get_mut(self, slice: &mut str) -> Option<&mut str> {
        (0..self.end).get_mut(slice)
    }

    #[inline]
    unsafe fn get_unchecked(self, slice: *const str) -> *const str {
        (0..self.end).get_unchecked(slice)
    }

    #[inline]
    unsafe fn get_unchecked_mut(self, slice: *mut str) -> *mut str {
        (0..self.end).get_unchecked_mut(slice)
    }

    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    fn index(self, slice: &str) -> &str {
        (0..self.end).index(slice)
    }

    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    fn index_mut(self, slice: &mut str) -> &mut str {
        (0..self.end).index_mut(slice)
    }
}

#[cfg(silk_rustc)]
impl SliceIndex<str> for RangeFrom<usize> {
    type Output = str;

    #[inline]
    fn get(self, slice: &str) -> Option<&str> {
        (self.start..slice.len()).get(slice)
    }

    #[inline]
    fn get_mut(self, slice: &mut str) -> Option<&mut str> {
        let len = slice.len();
        (self.start..len).get_mut(slice)
    }

    #[inline]
    unsafe fn get_unchecked(self, slice: *const str) -> *const str {
        let len = (&*slice).len();
        (self.start..len).get_unchecked(slice)
    }

    #[inline]
    unsafe fn get_unchecked_mut(self, slice: *mut str) -> *mut str {
        let len = (&*slice).len();
        (self.start..len).get_unchecked_mut(slice)
    }

    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    fn index(self, slice: &str) -> &str {
        (self.start..slice.len()).index(slice)
    }

    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    fn index_mut(self, slice: &mut str) -> &mut str {
        let len = slice.len();
        (self.start..len).index_mut(slice)
    }
}

#[cfg(silk_rustc)]
impl SliceIndex<str> for RangeFull {
    type Output = str;

    #[inline]
    fn get(self, slice: &str) -> Option<&str> {
        Some(slice)
    }

    #[inline]
    fn get_mut(self, slice: &mut str) -> Option<&mut str> {
        Some(slice)
    }

    #[inline]
    unsafe fn get_unchecked(self, slice: *const str) -> *const str {
        slice
    }

    #[inline]
    unsafe fn get_unchecked_mut(self, slice: *mut str) -> *mut str {
        slice
    }

    #[inline]
    fn index(self, slice: &str) -> &str {
        slice
    }

    #[inline]
    fn index_mut(self, slice: &mut str) -> &mut str {
        slice
    }
}

#[cfg(silk_rustc)]
impl SliceIndex<str> for RangeInclusive<usize> {
    type Output = str;

    #[inline]
    fn get(self, slice: &str) -> Option<&str> {
        if *self.end() == usize::MAX {
            return None;
        }
        (*self.start()..(*self.end() + 1)).get(slice)
    }

    #[inline]
    fn get_mut(self, slice: &mut str) -> Option<&mut str> {
        if *self.end() == usize::MAX {
            return None;
        }
        (*self.start()..(*self.end() + 1)).get_mut(slice)
    }

    #[inline]
    unsafe fn get_unchecked(self, slice: *const str) -> *const str {
        (*self.start()..(*self.end() + 1)).get_unchecked(slice)
    }

    #[inline]
    unsafe fn get_unchecked_mut(self, slice: *mut str) -> *mut str {
        (*self.start()..(*self.end() + 1)).get_unchecked_mut(slice)
    }

    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    fn index(self, slice: &str) -> &str {
        let (start, end) = (*self.start(), *self.end());
        if end >= slice.len() {
            str_slice_error_fail(slice, start, end)
        }
        // An exhausted range is empty at `end + 1`.
        let start = if start <= end && self.is_empty() { end + 1 } else { start };
        (start..end + 1).index(slice)
    }

    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    fn index_mut(self, slice: &mut str) -> &mut str {
        let (start, end) = (*self.start(), *self.end());
        if end >= slice.len() {
            str_slice_error_fail(slice, start, end)
        }
        // An exhausted range is empty at `end + 1`.
        let start = if start <= end && self.is_empty() { end + 1 } else { start };
        (start..end + 1).index_mut(slice)
    }
}

#[cfg(silk_rustc)]
impl SliceIndex<str> for RangeToInclusive<usize> {
    type Output = str;

    #[inline]
    fn get(self, slice: &str) -> Option<&str> {
        (0..=self.end).get(slice)
    }

    #[inline]
    fn get_mut(self, slice: &mut str) -> Option<&mut str> {
        (0..=self.end).get_mut(slice)
    }

    #[inline]
    unsafe fn get_unchecked(self, slice: *const str) -> *const str {
        (0..=self.end).get_unchecked(slice)
    }

    #[inline]
    unsafe fn get_unchecked_mut(self, slice: *mut str) -> *mut str {
        (0..=self.end).get_unchecked_mut(slice)
    }

    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    fn index(self, slice: &str) -> &str {
        (0..=self.end).index(slice)
    }

    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    fn index_mut(self, slice: &mut str) -> &mut str {
        (0..=self.end).index_mut(slice)
    }
}

#[cfg(silk_rustc)]
impl<I: SliceIndex<str>> Index<I> for str {
    type Output = I::Output;
    #[inline]
    fn index(&self, index: I) -> &I::Output {
        index.index(self)
    }
}

#[cfg(silk_rustc)]
impl<I: SliceIndex<str>> IndexMut<I> for str {
    #[inline]
    fn index_mut(&mut self, index: I) -> &mut I::Output {
        index.index_mut(self)
    }
}

#[cfg(silk_rustc)]
impl str {
    #[inline]
    pub const fn len(&self) -> usize {
        self.as_bytes().len()
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[inline]
    pub const fn is_char_boundary(&self, index: usize) -> bool {
        str_is_char_boundary(self, index)
    }

    #[inline]
    pub const fn as_bytes(&self) -> &[u8] {
        unsafe { crate::mem::transmute(self) }
    }

    #[inline]
    pub const unsafe fn as_bytes_mut(&mut self) -> &mut [u8] {
        &mut *(self as *mut str as *mut [u8])
    }

    #[inline]
    pub const fn as_ptr(&self) -> *const u8 {
        self.as_bytes().as_ptr()
    }

    #[inline]
    pub const fn as_mut_ptr(&mut self) -> *mut u8 {
        unsafe { self.as_bytes_mut().as_mut_ptr() }
    }

    #[inline]
    pub fn get<I: SliceIndex<str>>(&self, i: I) -> Option<&I::Output> {
        i.get(self)
    }

    #[inline]
    pub fn get_mut<I: SliceIndex<str>>(&mut self, i: I) -> Option<&mut I::Output> {
        i.get_mut(self)
    }

    #[inline]
    pub unsafe fn get_unchecked<I: SliceIndex<str>>(&self, i: I) -> &I::Output {
        unsafe { &*i.get_unchecked(self) }
    }

    #[inline]
    pub unsafe fn get_unchecked_mut<I: SliceIndex<str>>(&mut self, i: I) -> &mut I::Output {
        unsafe { &mut *i.get_unchecked_mut(self) }
    }

    #[inline]
    pub const fn split_at(&self, mid: usize) -> (&str, &str) {
        str_split_at(self, mid)
    }

    #[inline]
    pub const fn split_at_mut(&mut self, mid: usize) -> (&mut str, &mut str) {
        str_split_at_mut(self, mid)
    }

    #[inline]
    pub fn chars(&self) -> Chars<'_> {
        str_chars(self)
    }

    #[inline]
    pub fn char_indices(&self) -> CharIndices<'_> {
        str_char_indices(self)
    }

    #[inline]
    pub fn bytes(&self) -> Bytes<'_> {
        str_bytes(self)
    }

    #[inline]
    pub fn split<'a, P: Pattern<'a>>(&'a self, pat: P) -> Split<'a, P> {
        str_split(self, pat)
    }

    #[inline]
    pub fn rsplit<'a, P: Pattern<'a>>(&'a self, pat: P) -> RSplit<'a, P>
    where
        P::Searcher: ReverseSearcher<'a>,
    {
        str_rsplit(self, pat)
    }

    #[inline]
    pub fn splitn<'a, P: Pattern<'a>>(&'a self, n: usize, pat: P) -> SplitN<'a, P> {
        str_splitn(self, n, pat)
    }

    #[inline]
    pub fn split_terminator<'a, P: Pattern<'a>>(&'a self, pat: P) -> SplitTerminator<'a, P> {
        str_split_terminator(self, pat)
    }

    #[inline]
    pub fn rsplitn<'a, P: Pattern<'a>>(&'a self, n: usize, pat: P) -> RSplitN<'a, P>
    where
        P::Searcher: ReverseSearcher<'a>,
    {
        str_rsplitn(self, n, pat)
    }

    #[inline]
    pub fn split_inclusive<'a, P: Pattern<'a>>(&'a self, pat: P) -> SplitInclusive<'a, P> {
        str_split_inclusive(self, pat)
    }

    #[inline]
    pub fn matches<'a, P: Pattern<'a>>(&'a self, pat: P) -> Matches<'a, P> {
        str_matches(self, pat)
    }

    #[inline]
    pub fn match_indices<'a, P: Pattern<'a>>(&'a self, pat: P) -> MatchIndices<'a, P> {
        str_match_indices(self, pat)
    }

    #[inline]
    pub fn escape_debug(&self) -> EscapeDebug<'_> {
        str_escape_debug(self)
    }

    #[inline]
    pub fn escape_default(&self) -> EscapeDefault<'_> {
        str_escape_default(self)
    }

    #[inline]
    pub fn escape_unicode(&self) -> EscapeUnicode<'_> {
        str_escape_unicode(self)
    }

    #[inline]
    pub fn split_once<'a, P: Pattern<'a>>(&'a self, delimiter: P) -> Option<(&'a str, &'a str)> {
        str_split_once(self, delimiter)
    }

    #[inline]
    pub fn rsplit_once<'a, P: Pattern<'a>>(&'a self, delimiter: P) -> Option<(&'a str, &'a str)>
    where
        P::Searcher: ReverseSearcher<'a>,
    {
        str_rsplit_once(self, delimiter)
    }

    #[inline]
    pub fn trim(&self) -> &str {
        str_trim(self)
    }

    #[inline]
    pub fn trim_start(&self) -> &str {
        str_trim_start(self)
    }

    #[inline]
    pub fn trim_end(&self) -> &str {
        str_trim_end(self)
    }

    #[inline]
    pub fn trim_matches<'a, P: Pattern<'a>>(&'a self, pat: P) -> &'a str
    where
        P::Searcher: ReverseSearcher<'a>,
    {
        str_trim_matches(self, pat)
    }

    #[inline]
    pub fn trim_start_matches<'a, P: Pattern<'a>>(&'a self, pat: P) -> &'a str {
        str_trim_start_matches(self, pat)
    }

    #[inline]
    pub fn trim_end_matches<'a, P: Pattern<'a>>(&'a self, pat: P) -> &'a str
    where
        P::Searcher: ReverseSearcher<'a>,
    {
        str_trim_end_matches(self, pat)
    }

    #[inline]
    pub fn strip_prefix<'a, P: Pattern<'a>>(&'a self, prefix: P) -> Option<&'a str> {
        str_strip_prefix(self, prefix)
    }

    #[inline]
    pub fn strip_suffix<'a, P: Pattern<'a>>(&'a self, suffix: P) -> Option<&'a str>
    where
        P::Searcher: ReverseSearcher<'a>,
    {
        str_strip_suffix(self, suffix)
    }

    #[inline]
    pub fn starts_with<'a, P: Pattern<'a>>(&'a self, pat: P) -> bool {
        str_starts_with(self, pat)
    }

    #[inline]
    pub fn ends_with<'a, P: Pattern<'a>>(&'a self, pat: P) -> bool
    where
        P::Searcher: ReverseSearcher<'a>,
    {
        str_ends_with(self, pat)
    }

    #[inline]
    pub fn contains<'a, P: Pattern<'a>>(&'a self, pat: P) -> bool {
        str_contains(self, pat)
    }

    #[inline]
    pub fn find<'a, P: Pattern<'a>>(&'a self, pat: P) -> Option<usize> {
        str_find(self, pat)
    }

    #[inline]
    pub fn rfind<'a, P: Pattern<'a>>(&'a self, pat: P) -> Option<usize>
    where
        P::Searcher: ReverseSearcher<'a>,
    {
        str_rfind(self, pat)
    }

    #[inline]
    pub fn lines(&self) -> Lines<'_> {
        str_lines(self)
    }

    #[inline]
    pub fn split_whitespace(&self) -> SplitWhitespace<'_> {
        str_split_whitespace(self)
    }

    #[inline]
    pub fn split_ascii_whitespace(&self) -> SplitAsciiWhitespace<'_> {
        str_split_ascii_whitespace(self)
    }

    #[inline]
    pub const fn is_ascii(&self) -> bool {
        let bytes = self.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] >= 0x80 {
                return false;
            }
            i += 1;
        }
        true
    }

    #[inline]
    pub const fn eq_ignore_ascii_case(&self, other: &str) -> bool {
        str_eq_ignore_ascii_case(self, other)
    }

    #[inline]
    pub fn parse<F: FromStr>(&self) -> Result<F, F::Err> {
        str_parse(self)
    }
}

#[cfg(silk_rustc)]
impl crate::default::Default for &str {
    #[inline]
    fn default() -> Self {
        ""
    }
}

#[cfg(silk_rustc)]
impl crate::default::Default for &mut str {
    #[inline]
    fn default() -> Self {
        // SAFETY: an empty byte slice is valid UTF-8.
        unsafe { from_utf8_unchecked_mut(&mut []) }
    }
}

#[cfg(silk_rustc)]
impl PartialEq for str {
    #[inline]
    fn eq(&self, other: &str) -> bool {
        str_eq(self, other)
    }
}

#[cfg(silk_rustc)]
impl Eq for str {}

#[cfg(silk_rustc)]
impl PartialOrd for str {
    #[inline]
    fn partial_cmp(&self, other: &str) -> Option<Ordering> {
        Some(str_cmp(self, other))
    }
}

#[cfg(silk_rustc)]
impl Ord for str {
    #[inline]
    fn cmp(&self, other: &str) -> Ordering {
        str_cmp(self, other)
    }
}
