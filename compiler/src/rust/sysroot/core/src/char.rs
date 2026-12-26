//! Utilities for the `char` primitive type.

use crate::char_tables as tbl;
use crate::clone::Clone;
use crate::cmp::{Eq, PartialEq};
use crate::convert::TryFrom;
use crate::fmt;
use crate::iter::{DoubleEndedIterator, ExactSizeIterator, FusedIterator, Iterator};
use crate::marker::Copy;
use crate::option::Option::{self, None, Some};
use crate::result::Result::{self, Err, Ok};

/// The highest valid code point a `char` can have (`'\u{10FFFF}'`).
pub const MAX: char = '\u{10FFFF}';

/// `U+FFFD REPLACEMENT CHARACTER` (`'\u{FFFD}'`).
pub const REPLACEMENT_CHARACTER: char = '\u{FFFD}';

/// The version of Unicode that the Unicode parts of `char` methods are based on.
pub const UNICODE_VERSION: (u8, u8, u8) = (16, 0, 0);

/// Converts a `u32` to a `char`.
#[inline]
pub const fn from_u32(i: u32) -> Option<char> {
    if (i <= 0xD7FF) || (i >= 0xE000 && i <= 0x10_FFFF) {
        Some(unsafe { from_u32_unchecked(i) })
    } else {
        None
    }
}

/// Converts a `u32` to a `char`, ignoring that not all `u32` values are valid Unicode scalar values.
#[inline(always)]
pub const unsafe fn from_u32_unchecked(i: u32) -> char {
    crate::mem::transmute(i)
}

/// Converts a digit in the given radix to a `char`.
#[inline]
pub const fn from_digit(num: u32, radix: u32) -> Option<char> {
    if radix > 36 {
        crate::panicking::panic("from_digit: radix is too high (maximum 36)");
    }
    if num < radix {
        let c = if num < 10 {
            b'0' + (num as u8)
        } else {
            b'a' + ((num - 10) as u8)
        };
        Some(c as char)
    } else {
        None
    }
}

/// Error returned when converting a `u32` to a `char` fails.
pub struct CharTryFromError(pub(crate) ());

impl Clone for CharTryFromError {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}
impl Copy for CharTryFromError {}
#[automatically_derived]
impl PartialEq for CharTryFromError {
    #[inline]
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}
impl Eq for CharTryFromError {}
impl fmt::Debug for CharTryFromError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("CharTryFromError").field(&self.0).finish()
    }
}
impl fmt::Display for CharTryFromError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("converted integer out of range for `char`")
    }
}
impl crate::error::Error for CharTryFromError {}

impl TryFrom<u32> for char {
    type Error = CharTryFromError;
    #[inline]
    fn try_from(c: u32) -> Result<char, CharTryFromError> {
        match from_u32(c) {
            Some(ch) => Ok(ch),
            None => Err(CharTryFromError(())),
        }
    }
}

/// Error returned when converting a `char` to an integer fails.
pub struct TryFromCharError(pub(crate) ());

impl Clone for TryFromCharError {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}
impl Copy for TryFromCharError {}
#[automatically_derived]
impl PartialEq for TryFromCharError {
    #[inline]
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}
impl Eq for TryFromCharError {}
impl fmt::Debug for TryFromCharError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("TryFromCharError").field(&self.0).finish()
    }
}
impl fmt::Display for TryFromCharError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("converted character out of range for target type")
    }
}
impl crate::error::Error for TryFromCharError {}

impl TryFrom<char> for u8 {
    type Error = TryFromCharError;
    #[inline]
    fn try_from(c: char) -> Result<u8, TryFromCharError> {
        let code = c as u32;
        if code <= 0xFF {
            Ok(code as u8)
        } else {
            Err(TryFromCharError(()))
        }
    }
}

impl TryFrom<char> for usize {
    type Error = TryFromCharError;
    #[inline]
    fn try_from(c: char) -> Result<usize, TryFromCharError> {
        Ok(c as u32 as usize)
    }
}

impl TryFrom<char> for u16 {
    type Error = TryFromCharError;
    #[inline]
    fn try_from(c: char) -> Result<u16, TryFromCharError> {
        let code = c as u32;
        if code <= 0xFFFF {
            Ok(code as u16)
        } else {
            Err(TryFromCharError(()))
        }
    }
}

/// An error which can be returned when parsing a char.
pub struct ParseCharError {
    kind: CharErrorKind,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CharErrorKind {
    EmptyString,
    TooManyChars,
}

impl Clone for ParseCharError {
    #[inline]
    fn clone(&self) -> Self {
        ParseCharError { kind: self.kind }
    }
}
#[automatically_derived]
impl PartialEq for ParseCharError {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind
    }
}
impl Eq for ParseCharError {}
impl fmt::Debug for CharErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            CharErrorKind::EmptyString => "EmptyString",
            CharErrorKind::TooManyChars => "TooManyChars",
        })
    }
}
impl fmt::Debug for ParseCharError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ParseCharError")
            .field("kind", &self.kind)
            .finish()
    }
}
impl fmt::Display for ParseCharError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            CharErrorKind::EmptyString => f.write_str("cannot parse char from empty string"),
            CharErrorKind::TooManyChars => f.write_str("too many characters in string"),
        }
    }
}
impl crate::error::Error for ParseCharError {}

impl crate::str::FromStr for char {
    type Err = ParseCharError;
    fn from_str(s: &str) -> Result<char, ParseCharError> {
        let mut chars = crate::str::str_chars(s);
        match (chars.next(), chars.next()) {
            (None, _) => Err(ParseCharError {
                kind: CharErrorKind::EmptyString,
            }),
            (Some(c), None) => Ok(c),
            (Some(_), Some(_)) => Err(ParseCharError {
                kind: CharErrorKind::TooManyChars,
            }),
        }
    }
}

// --- UTF-8 / UTF-16 encoding helpers ---

#[inline]
pub const fn len_utf8(c: char) -> usize {
    let code = c as u32;
    if code < 0x80 {
        1
    } else if code < 0x800 {
        2
    } else if code < 0x1_0000 {
        3
    } else {
        4
    }
}

#[inline]
pub const fn len_utf16(c: char) -> usize {
    if (c as u32) < 0x1_0000 {
        1
    } else {
        2
    }
}

#[inline]
pub const fn encode_utf8_raw(c: char, dst: &mut [u8]) -> &mut str {
    let code = c as u32;
    let len = len_utf8(c);
    if dst.len() < len {
        crate::panicking::panic("encode_utf8: need more bytes");
    }
    match len {
        1 => dst[0] = code as u8,
        2 => {
            dst[0] = ((code >> 6) & 0x1F) as u8 | 0xC0;
            dst[1] = (code & 0x3F) as u8 | 0x80;
        }
        3 => {
            dst[0] = ((code >> 12) & 0x0F) as u8 | 0xE0;
            dst[1] = ((code >> 6) & 0x3F) as u8 | 0x80;
            dst[2] = (code & 0x3F) as u8 | 0x80;
        }
        _ => {
            dst[0] = ((code >> 18) & 0x07) as u8 | 0xF0;
            dst[1] = ((code >> 12) & 0x3F) as u8 | 0x80;
            dst[2] = ((code >> 6) & 0x3F) as u8 | 0x80;
            dst[3] = (code & 0x3F) as u8 | 0x80;
        }
    }
    unsafe { crate::str::from_utf8_unchecked_mut(dst.split_at_mut(len).0) }
}

#[inline]
pub const fn encode_utf16_raw(c: char, dst: &mut [u16]) -> &mut [u16] {
    let code = c as u32;
    if code < 0x1_0000 {
        if dst.is_empty() {
            crate::panicking::panic("encode_utf16: need 1 u16");
        }
        dst[0] = code as u16;
        dst.split_at_mut(1).0
    } else {
        if dst.len() < 2 {
            crate::panicking::panic("encode_utf16: need 2 u16s");
        }
        let n = code - 0x1_0000;
        dst[0] = (0xD800 + (n >> 10)) as u16;
        dst[1] = (0xDC00 + (n & 0x3FF)) as u16;
        dst.split_at_mut(2).0
    }
}

#[inline]
pub const fn to_digit(c: char, radix: u32) -> Option<u32> {
    if radix < 2 || radix > 36 {
        crate::panicking::panic("to_digit: invalid radix -- radix must be in the range 2 to 36 inclusive");
    }
    let val = if c >= '0' && c <= '9' {
        (c as u32) - ('0' as u32)
    } else if c >= 'a' && c <= 'z' && radix > 10 {
        (c as u32) - ('a' as u32) + 10
    } else if c >= 'A' && c <= 'Z' && radix > 10 {
        (c as u32) - ('A' as u32) + 10
    } else {
        return None;
    };
    if val < radix {
        Some(val)
    } else {
        None
    }
}

#[inline]
pub const fn is_digit(c: char, radix: u32) -> bool {
    to_digit(c, radix).is_some()
}

// --- Unicode Property Lookups ---

#[inline]
const fn range_table_contains(table: &[(u32, u32)], cp: u32) -> bool {
    let mut lo = 0usize;
    let mut hi = table.len();
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let (s, e) = table[mid];
        if cp < s {
            hi = mid;
        } else if cp > e {
            lo = mid + 1;
        } else {
            return true;
        }
    }
    false
}

#[inline]
pub const fn is_whitespace(c: char) -> bool {
    let cp = c as u32;
    if cp < 0x80 {
        matches!(cp as u8, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
    } else {
        range_table_contains(tbl::WHITESPACE_NONASCII, cp)
    }
}

#[inline]
pub const fn is_control(c: char) -> bool {
    let cp = c as u32;
    if cp < 0x80 {
        cp < 0x20 || cp == 0x7f
    } else {
        range_table_contains(tbl::CONTROL_NONASCII, cp)
    }
}

#[inline]
pub fn is_numeric(c: char) -> bool {
    let cp = c as u32;
    if cp < 0x80 {
        cp >= b'0' as u32 && cp <= b'9' as u32
    } else {
        range_table_contains(tbl::NUMERIC_NONASCII, cp)
    }
}

#[inline]
pub const fn is_lowercase(c: char) -> bool {
    let cp = c as u32;
    if cp < 0x80 {
        cp >= b'a' as u32 && cp <= b'z' as u32
    } else {
        range_table_contains(tbl::LOWERCASE_NONASCII, cp)
    }
}

#[inline]
pub const fn is_uppercase(c: char) -> bool {
    let cp = c as u32;
    if cp < 0x80 {
        cp >= b'A' as u32 && cp <= b'Z' as u32
    } else {
        range_table_contains(tbl::UPPERCASE_NONASCII, cp)
    }
}

#[inline]
pub fn is_alphabetic(c: char) -> bool {
    let cp = c as u32;
    if cp < 0x80 {
        (cp >= b'a' as u32 && cp <= b'z' as u32) || (cp >= b'A' as u32 && cp <= b'Z' as u32)
    } else {
        range_table_contains(tbl::ALPHABETIC_NONASCII, cp)
    }
}

#[inline]
pub fn is_alphanumeric(c: char) -> bool {
    is_alphabetic(c) || is_numeric(c)
}

fn lookup_case(
    cp: u32,
    runs: &[(u32, u32, u8, i32)],
    multi: &[(u32, [u32; 3], u8)],
) -> ([char; 3], u8) {
    // Check multi table first
    let mut lo = 0usize;
    let mut hi = multi.len();
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let m_cp = multi[mid].0;
        if cp < m_cp {
            hi = mid;
        } else if cp > m_cp {
            lo = mid + 1;
        } else {
            let arr = multi[mid].1;
            let n = multi[mid].2;
            let c0 = unsafe { from_u32_unchecked(arr[0]) };
            let c1 = if n > 1 {
                unsafe { from_u32_unchecked(arr[1]) }
            } else {
                '\0'
            };
            let c2 = if n > 2 {
                unsafe { from_u32_unchecked(arr[2]) }
            } else {
                '\0'
            };
            return ([c0, c1, c2], n);
        }
    }

    // Check runs table
    lo = 0;
    hi = runs.len();
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let (s, e, step, delta) = runs[mid];
        if cp < s {
            hi = mid;
        } else if cp > e {
            lo = mid + 1;
        } else {
            if step == 1 || ((cp - s) & 1) == 0 {
                let mapped = ((cp as i64) + (delta as i64)) as u32;
                return ([unsafe { from_u32_unchecked(mapped) }, '\0', '\0'], 1);
            }
            break;
        }
    }
    ([unsafe { from_u32_unchecked(cp) }, '\0', '\0'], 1)
}

/// Iterator yielded by `char::to_lowercase`.
#[derive(Clone)]
pub struct ToLowercase {
    chars: [char; 3],
    pos: u8,
    len: u8,
}

impl Iterator for ToLowercase {
    type Item = char;
    #[inline]
    fn next(&mut self) -> Option<char> {
        if self.pos < self.len {
            let c = self.chars[self.pos as usize];
            self.pos += 1;
            Some(c)
        } else {
            None
        }
    }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let r = (self.len - self.pos) as usize;
        (r, Some(r))
    }
}
impl DoubleEndedIterator for ToLowercase {
    #[inline]
    fn next_back(&mut self) -> Option<char> {
        if self.pos < self.len {
            self.len -= 1;
            Some(self.chars[self.len as usize])
        } else {
            None
        }
    }
}
impl ExactSizeIterator for ToLowercase {}
impl FusedIterator for ToLowercase {}
impl fmt::Display for ToLowercase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut i = self.pos;
        while i < self.len {
            try_res!(fmt::Display::fmt(&self.chars[i as usize], f));
            i += 1;
        }
        Ok(())
    }
}
impl fmt::Debug for ToLowercase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ToLowercase").finish_non_exhaustive()
    }
}

/// Iterator yielded by `char::to_uppercase`.
#[derive(Clone)]
pub struct ToUppercase {
    chars: [char; 3],
    pos: u8,
    len: u8,
}

impl Iterator for ToUppercase {
    type Item = char;
    #[inline]
    fn next(&mut self) -> Option<char> {
        if self.pos < self.len {
            let c = self.chars[self.pos as usize];
            self.pos += 1;
            Some(c)
        } else {
            None
        }
    }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let r = (self.len - self.pos) as usize;
        (r, Some(r))
    }
}
impl DoubleEndedIterator for ToUppercase {
    #[inline]
    fn next_back(&mut self) -> Option<char> {
        if self.pos < self.len {
            self.len -= 1;
            Some(self.chars[self.len as usize])
        } else {
            None
        }
    }
}
impl ExactSizeIterator for ToUppercase {}
impl FusedIterator for ToUppercase {}
impl fmt::Display for ToUppercase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut i = self.pos;
        while i < self.len {
            try_res!(fmt::Display::fmt(&self.chars[i as usize], f));
            i += 1;
        }
        Ok(())
    }
}
impl fmt::Debug for ToUppercase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ToUppercase").finish_non_exhaustive()
    }
}

#[inline]
pub fn to_lowercase(c: char) -> ToLowercase {
    let cp = c as u32;
    if cp < 0x80 {
        let lc = if cp >= b'A' as u32 && cp <= b'Z' as u32 {
            unsafe { from_u32_unchecked(cp + 32) }
        } else {
            c
        };
        ToLowercase {
            chars: [lc, '\0', '\0'],
            pos: 0,
            len: 1,
        }
    } else {
        let (chars, len) = lookup_case(cp, tbl::LOWER_RUNS, tbl::LOWER_MULTI);
        ToLowercase { chars, pos: 0, len }
    }
}

#[inline]
pub fn to_uppercase(c: char) -> ToUppercase {
    let cp = c as u32;
    if cp < 0x80 {
        let uc = if cp >= b'a' as u32 && cp <= b'z' as u32 {
            unsafe { from_u32_unchecked(cp - 32) }
        } else {
            c
        };
        ToUppercase {
            chars: [uc, '\0', '\0'],
            pos: 0,
            len: 1,
        }
    } else {
        let (chars, len) = lookup_case(cp, tbl::UPPER_RUNS, tbl::UPPER_MULTI);
        ToUppercase { chars, pos: 0, len }
    }
}

// --- Escape Iterators ---

#[derive(Clone)]
pub struct EscapeUnicode {
    buf: [u8; 10],
    pos: u8,
    len: u8,
}

#[inline]
pub fn escape_unicode(c: char) -> EscapeUnicode {
    let mut buf = [0u8; 10];
    buf[0] = b'\\';
    buf[1] = b'u';
    buf[2] = b'{';
    let mut code = c as u32;
    let mut hex_rev = [0u8; 6];
    let mut hlen = 0usize;
    if code == 0 {
        hex_rev[0] = b'0';
        hlen = 1;
    } else {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        while code != 0 {
            hex_rev[hlen] = HEX[(code & 0xf) as usize];
            code >>= 4;
            hlen += 1;
        }
    }
    let mut p = 3usize;
    let mut k = hlen;
    while k > 0 {
        k -= 1;
        buf[p] = hex_rev[k];
        p += 1;
    }
    buf[p] = b'}';
    p += 1;
    EscapeUnicode {
        buf,
        pos: 0,
        len: p as u8,
    }
}

impl Iterator for EscapeUnicode {
    type Item = char;
    #[inline]
    fn next(&mut self) -> Option<char> {
        if self.pos < self.len {
            let c = self.buf[self.pos as usize] as char;
            self.pos += 1;
            Some(c)
        } else {
            None
        }
    }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let r = (self.len - self.pos) as usize;
        (r, Some(r))
    }
}
impl ExactSizeIterator for EscapeUnicode {}
impl FusedIterator for EscapeUnicode {}
impl fmt::Display for EscapeUnicode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = unsafe {
            crate::str::from_utf8_unchecked(&self.buf[self.pos as usize..self.len as usize])
        };
        f.write_str(s)
    }
}
impl fmt::Debug for EscapeUnicode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EscapeUnicode").finish_non_exhaustive()
    }
}

#[derive(Clone)]
pub struct EscapeDefault {
    buf: [u8; 10],
    pos: u8,
    len: u8,
}

#[inline]
pub fn escape_default(c: char) -> EscapeDefault {
    match c {
        '\t' => EscapeDefault {
            buf: *b"\\t\0\0\0\0\0\0\0\0",
            pos: 0,
            len: 2,
        },
        '\r' => EscapeDefault {
            buf: *b"\\r\0\0\0\0\0\0\0\0",
            pos: 0,
            len: 2,
        },
        '\n' => EscapeDefault {
            buf: *b"\\n\0\0\0\0\0\0\0\0",
            pos: 0,
            len: 2,
        },
        '\\' => EscapeDefault {
            buf: *b"\\\\\0\0\0\0\0\0\0\0",
            pos: 0,
            len: 2,
        },
        '\'' => EscapeDefault {
            buf: *b"\\'\0\0\0\0\0\0\0\0",
            pos: 0,
            len: 2,
        },
        '"' => EscapeDefault {
            buf: *b"\\\"\0\0\0\0\0\0\0\0",
            pos: 0,
            len: 2,
        },
        c if (c as u32) >= 0x20 && (c as u32) <= 0x7e => {
            let mut buf = [0u8; 10];
            buf[0] = c as u8;
            EscapeDefault {
                buf,
                pos: 0,
                len: 1,
            }
        }
        c => {
            let eu = escape_unicode(c);
            EscapeDefault {
                buf: eu.buf,
                pos: eu.pos,
                len: eu.len,
            }
        }
    }
}

impl Iterator for EscapeDefault {
    type Item = char;
    #[inline]
    fn next(&mut self) -> Option<char> {
        if self.pos < self.len {
            let c = self.buf[self.pos as usize] as char;
            self.pos += 1;
            Some(c)
        } else {
            None
        }
    }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let r = (self.len - self.pos) as usize;
        (r, Some(r))
    }
}
impl ExactSizeIterator for EscapeDefault {}
impl FusedIterator for EscapeDefault {}
impl fmt::Display for EscapeDefault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = unsafe {
            crate::str::from_utf8_unchecked(&self.buf[self.pos as usize..self.len as usize])
        };
        f.write_str(s)
    }
}
impl fmt::Debug for EscapeDefault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EscapeDefault").finish_non_exhaustive()
    }
}

#[derive(Clone)]
pub struct EscapeDebug {
    buf: [u8; 10],
    pos: u8,
    len: u8,
}

/// Whether `{:?}` writes the non-ASCII character `c` as `\u{..}`.
#[inline]
pub(crate) fn debug_escapes_nonascii(c: char) -> bool {
    range_table_contains(tbl::DEBUG_ESCAPE_NONASCII, c as u32)
}

#[inline]
pub fn escape_debug(c: char) -> EscapeDebug {
    let cp = c as u32;
    if cp >= 0x80 && !debug_escapes_nonascii(c) {
        let mut buf = [0u8; 10];
        let s = encode_utf8_raw(c, &mut buf);
        let len = s.len() as u8;
        return EscapeDebug { buf, pos: 0, len };
    }
    if cp == 0 {
        return EscapeDebug { buf: *b"\\0\0\0\0\0\0\0\0\0", pos: 0, len: 2 };
    }
    let ed = escape_default(c);
    EscapeDebug {
        buf: ed.buf,
        pos: ed.pos,
        len: ed.len,
    }
}

impl Iterator for EscapeDebug {
    type Item = char;
    #[inline]
    fn next(&mut self) -> Option<char> {
        let s = unsafe {
            crate::str::from_utf8_unchecked(&self.buf[self.pos as usize..self.len as usize])
        };
        let mut chs = crate::str::Chars::new(s);
        let c = match chs.next() {
            Some(v) => v,
            None => return None,
        };
        self.pos += len_utf8(c) as u8;
        Some(c)
    }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let rest = &self.buf[self.pos as usize..self.len as usize];
        // Every byte but the continuation bytes starts a char.
        let len = rest.iter().filter(|b| **b & 0xC0 != 0x80).count();
        (len, Some(len))
    }
}
impl FusedIterator for EscapeDebug {}
impl fmt::Display for EscapeDebug {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = unsafe {
            crate::str::from_utf8_unchecked(&self.buf[self.pos as usize..self.len as usize])
        };
        f.write_str(s)
    }
}
impl fmt::Debug for EscapeDebug {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EscapeDebug").finish_non_exhaustive()
    }
}

// --- UTF-16 Decoder ---

pub struct DecodeUtf16Error {
    code: u16,
}

impl DecodeUtf16Error {
    #[inline]
    pub fn unpaired_surrogate(&self) -> u16 {
        self.code
    }
}
impl Clone for DecodeUtf16Error {
    #[inline]
    fn clone(&self) -> Self {
        DecodeUtf16Error { code: self.code }
    }
}
#[automatically_derived]
impl PartialEq for DecodeUtf16Error {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.code == other.code
    }
}
impl Eq for DecodeUtf16Error {}
impl fmt::Debug for DecodeUtf16Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DecodeUtf16Error")
            .field("code", &self.code)
            .finish()
    }
}
impl fmt::Display for DecodeUtf16Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        try_res!(f.write_str("unpaired surrogate found: "));
        fmt::LowerHex::fmt(&self.code, f)
    }
}
impl crate::error::Error for DecodeUtf16Error {}

#[derive(Debug, Clone)]
pub struct DecodeUtf16<I> {
    iter: I,
    buf: Option<u16>,
}

#[inline]
pub fn decode_utf16<I: crate::iter::IntoIterator<Item = u16>>(
    iter: I,
) -> DecodeUtf16<I::IntoIter> {
    DecodeUtf16 {
        iter: iter.into_iter(),
        buf: None,
    }
}

impl<I: Iterator<Item = u16>> Iterator for DecodeUtf16<I> {
    type Item = Result<char, DecodeUtf16Error>;

    fn next(&mut self) -> Option<Self::Item> {
        let u = match self.buf.take() {
            Some(u) => u,
            None => match self.iter.next() {
                Some(u) => u,
                None => return None,
            },
        };
        if u < 0xD800 || u > 0xDFFF {
            Some(Ok(unsafe { from_u32_unchecked(u as u32) }))
        } else if u >= 0xDC00 {
            Some(Err(DecodeUtf16Error { code: u }))
        } else {
            let u2 = match self.iter.next() {
                Some(v) => v,
                None => return Some(Err(DecodeUtf16Error { code: u })),
            };
            if u2 < 0xDC00 || u2 > 0xDFFF {
                self.buf = Some(u2);
                Some(Err(DecodeUtf16Error { code: u }))
            } else {
                let c = (((u - 0xD800) as u32) << 10 | ((u2 - 0xDC00) as u32)) + 0x1_0000;
                Some(Ok(unsafe { from_u32_unchecked(c) }))
            }
        }
    }
}

impl<I: FusedIterator<Item = u16>> FusedIterator for DecodeUtf16<I> {}
impl crate::iter::ExactSizeIterator for EscapeDebug {}
