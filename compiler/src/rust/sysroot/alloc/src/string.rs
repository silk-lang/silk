use core::borrow::{Borrow, BorrowMut};
use core::cmp::Ordering;
use core::fmt;
use core::hash::{Hash, Hasher};
use core::iter::FromIterator;
use core::ops::{Add, AddAssign, Deref, DerefMut, Index, IndexMut, RangeBounds};
use core::slice::SliceIndex;
use core::str::{self, FromStr, Utf8Error};

use crate::borrow::Cow;
use crate::boxed::Box;
use crate::collections::TryReserveError;
use crate::str::{replacen_str, replace_str, StrPattern};
use crate::vec::{resolve_range, Drain, Vec};

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FromUtf8Error {
    bytes: Vec<u8>,
    error: Utf8Error,
}

impl FromUtf8Error {
    #[inline]
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    #[inline]
    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }

    #[inline]
    pub fn utf8_error(&self) -> Utf8Error {
        self.error
    }
}

impl fmt::Display for FromUtf8Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.error, f)
    }
}

impl core::error::Error for FromUtf8Error {}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct String {
    vec: Vec<u8>,
}

pub trait ToString {
    fn to_string(&self) -> String;
}

impl<T: fmt::Display + ?Sized> ToString for T {
    #[inline]
    fn to_string(&self) -> String {
        let mut buf = String::new();
        let _ = fmt::write(&mut buf, format_args!("{}", self));
        buf
    }
}

impl String {
    #[inline]
    pub const fn new() -> Self {
        Self { vec: Vec::new() }
    }

    #[inline]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            vec: Vec::with_capacity(capacity),
        }
    }

    #[inline]
    pub fn from_utf8(vec: Vec<u8>) -> Result<Self, FromUtf8Error> {
        match str::from_utf8(&vec) {
            Ok(_) => Ok(Self { vec }),
            Err(error) => Err(FromUtf8Error { bytes: vec, error }),
        }
    }

    pub fn from_utf8_lossy(v: &[u8]) -> Cow<'_, str> {
        let mut iter = v.chunks(v.len().max(1));
        let _ = iter.next();
        match str::from_utf8(v) {
            Ok(valid) => Cow::Borrowed(valid),
            Err(mut err) => {
                let mut res = String::with_capacity(v.len());
                let mut rest = v;
                loop {
                    let valid_up_to = err.valid_up_to();
                    if valid_up_to > 0 {
                        let valid = unsafe { str::from_utf8_unchecked(&rest[..valid_up_to]) };
                        res.push_str(valid);
                    }
                    res.push('\u{FFFD}');
                    let skip = match err.error_len() {
                        Some(n) => valid_up_to + n,
                        None => rest.len(),
                    };
                    if skip >= rest.len() {
                        break;
                    }
                    rest = &rest[skip..];
                    match str::from_utf8(rest) {
                        Ok(valid) => {
                            res.push_str(valid);
                            break;
                        }
                        Err(e) => err = e,
                    }
                }
                Cow::Owned(res)
            }
        }
    }

    #[inline]
    pub unsafe fn from_utf8_unchecked(bytes: Vec<u8>) -> Self {
        Self { vec: bytes }
    }

    pub fn from_utf16(v: &[u16]) -> Result<Self, ()> {
        let mut out = String::with_capacity(v.len());
        let mut i = 0;
        while i < v.len() {
            let u = v[i];
            if u < 0xD800 || u > 0xDFFF {
                let ch = unsafe { char::from_u32_unchecked(u as u32) };
                out.push(ch);
                i += 1;
            } else if u <= 0xDBFF && i + 1 < v.len() {
                let low = v[i + 1];
                if (0xDC00..=0xDFFF).contains(&low) {
                    let cp = 0x10000 + (((u as u32 - 0xD800) << 10) | (low as u32 - 0xDC00));
                    let ch = unsafe { char::from_u32_unchecked(cp) };
                    out.push(ch);
                    i += 2;
                } else {
                    return Err(());
                }
            } else {
                return Err(());
            }
        }
        Ok(out)
    }

    pub fn from_utf16_lossy(v: &[u16]) -> Self {
        let mut out = String::with_capacity(v.len());
        let mut i = 0;
        while i < v.len() {
            let u = v[i];
            if u < 0xD800 || u > 0xDFFF {
                let ch = unsafe { char::from_u32_unchecked(u as u32) };
                out.push(ch);
                i += 1;
            } else if u <= 0xDBFF && i + 1 < v.len() {
                let low = v[i + 1];
                if (0xDC00..=0xDFFF).contains(&low) {
                    let cp = 0x10000 + (((u as u32 - 0xD800) << 10) | (low as u32 - 0xDC00));
                    let ch = unsafe { char::from_u32_unchecked(cp) };
                    out.push(ch);
                    i += 2;
                } else {
                    out.push('\u{FFFD}');
                    i += 1;
                }
            } else {
                out.push('\u{FFFD}');
                i += 1;
            }
        }
        out
    }

    #[inline]
    pub unsafe fn from_raw_parts(buf: *mut u8, length: usize, capacity: usize) -> Self {
        Self {
            vec: unsafe { Vec::from_raw_parts(buf, length, capacity) },
        }
    }

    #[inline]
    pub fn into_raw_parts(self) -> (*mut u8, usize, usize) {
        self.vec.into_raw_parts()
    }

    #[inline]
    pub fn into_bytes(self) -> Vec<u8> {
        self.vec
    }

    #[inline]
    pub fn as_str(&self) -> &str {
        self
    }

    #[inline]
    pub fn as_mut_str(&mut self) -> &mut str {
        self
    }

    #[inline]
    pub fn as_bytes(&self) -> &[u8] {
        self.vec.as_slice()
    }

    #[inline]
    pub unsafe fn as_mut_vec(&mut self) -> &mut Vec<u8> {
        &mut self.vec
    }

    #[inline]
    pub fn push_str(&mut self, string: &str) {
        self.vec.extend_from_slice(string.as_bytes());
    }

    #[inline]
    pub fn push(&mut self, ch: char) {
        match ch.len_utf8() {
            1 => self.vec.push(ch as u8),
            _ => self.push_str(ch.encode_utf8(&mut [0; 4])),
        }
    }

    #[inline]
    pub fn pop(&mut self) -> Option<char> {
        let ch = self.chars().next_back()?;
        let newlen = self.len() - ch.len_utf8();
        unsafe {
            self.vec.set_len(newlen);
        }
        Some(ch)
    }

    #[inline]
    pub fn capacity(&self) -> usize {
        self.vec.capacity()
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.vec.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.vec.is_empty()
    }

    #[inline]
    pub fn reserve(&mut self, additional: usize) {
        self.vec.reserve(additional);
    }

    #[inline]
    pub fn reserve_exact(&mut self, additional: usize) {
        self.vec.reserve_exact(additional);
    }

    #[inline]
    pub fn try_reserve(&mut self, additional: usize) -> Result<(), TryReserveError> {
        self.vec.try_reserve(additional)
    }

    #[inline]
    pub fn try_reserve_exact(&mut self, additional: usize) -> Result<(), TryReserveError> {
        self.vec.try_reserve_exact(additional)
    }

    #[inline]
    pub fn shrink_to_fit(&mut self) {
        self.vec.shrink_to_fit();
    }

    #[inline]
    pub fn shrink_to(&mut self, min_capacity: usize) {
        self.vec.shrink_to(min_capacity);
    }

    #[inline]
    pub fn clear(&mut self) {
        self.vec.clear();
    }

    #[inline]
    #[cfg_attr(vel_rustc, track_caller)]
    pub fn truncate(&mut self, new_len: usize) {
        if new_len < self.len() {
            assert!(self.is_char_boundary(new_len));
            self.vec.truncate(new_len);
        }
    }

    #[cfg_attr(vel_rustc, track_caller)]
    pub fn insert(&mut self, idx: usize, ch: char) {
        assert!(self.is_char_boundary(idx));
        let mut bits = [0u8; 4];
        let s = ch.encode_utf8(&mut bits);
        self.insert_str(idx, s);
    }

    #[cfg_attr(vel_rustc, track_caller)]
    pub fn insert_str(&mut self, idx: usize, string: &str) {
        assert!(self.is_char_boundary(idx));
        let len = self.len();
        let amt = string.len();
        self.vec.reserve(amt);
        unsafe {
            let ptr = self.vec.as_mut_ptr();
            core::ptr::copy(ptr.add(idx), ptr.add(idx + amt), len - idx);
            core::ptr::copy_nonoverlapping(string.as_ptr(), ptr.add(idx), amt);
            self.vec.set_len(len + amt);
        }
    }

    #[cfg_attr(vel_rustc, track_caller)]
    pub fn remove(&mut self, idx: usize) -> char {
        let ch = match self[idx..].chars().next() {
            Some(ch) => ch,
            None => panic!("cannot remove a char from the end of a string"),
        };
        let next = idx + ch.len_utf8();
        let len = self.len();
        unsafe {
            let ptr = self.vec.as_mut_ptr();
            core::ptr::copy(ptr.add(next), ptr.add(idx), len - next);
            self.vec.set_len(len - (next - idx));
        }
        ch
    }

    pub fn retain<F>(&mut self, mut f: F)
    where
        F: FnMut(char) -> bool,
    {
        let len = self.len();
        let mut del_bytes = 0usize;
        let mut idx = 0usize;

        while idx < len {
            let ch = unsafe { self.get_unchecked(idx..len).chars().next().unwrap_unchecked() };
            let ch_len = ch.len_utf8();
            if !f(ch) {
                del_bytes += ch_len;
            } else if del_bytes > 0 {
                unsafe {
                    let ptr = self.vec.as_mut_ptr();
                    core::ptr::copy(ptr.add(idx), ptr.add(idx - del_bytes), ch_len);
                }
            }
            idx += ch_len;
        }
        if del_bytes > 0 {
            unsafe {
                self.vec.set_len(len - del_bytes);
            }
        }
    }

    #[cfg_attr(vel_rustc, track_caller)]
    pub fn split_off(&mut self, at: usize) -> String {
        assert!(self.is_char_boundary(at));
        let other = self.vec.split_off(at);
        unsafe { String::from_utf8_unchecked(other) }
    }

    #[cfg_attr(vel_rustc, track_caller)]
    pub fn drain<R>(&mut self, range: R) -> StringDrain<'_>
    where
        R: RangeBounds<usize>,
    {
        let len = self.len();
        let (start, end) = resolve_range(&range, len);
        assert!(self.is_char_boundary(start));
        assert!(self.is_char_boundary(end));
        StringDrain {
            vec_drain: self.vec.drain(start..end),
        }
    }

    #[cfg_attr(vel_rustc, track_caller)]
    pub fn replace_range<R>(&mut self, range: R, replace_with: &str)
    where
        R: RangeBounds<usize>,
    {
        let (start, end) = resolve_range(&range, self.len());
        assert!(self.is_char_boundary(start), "start of range should be a character boundary");
        assert!(self.is_char_boundary(end), "end of range should be a character boundary");
        let _: crate::vec::Splice<'_, _> = self.vec.splice(start..end, replace_with.bytes());
    }

    #[inline]
    pub fn into_boxed_str(self) -> Box<str> {
        let slice = self.vec.into_boxed_slice();
        unsafe { Box::from_raw(Box::into_raw(slice) as *mut str) }
    }

    #[inline]
    pub fn leak<'a>(self) -> &'a mut str {
        let bytes = self.vec.leak();
        unsafe { str::from_utf8_unchecked_mut(bytes) }
    }

    #[inline]
    pub fn replace<P: StrPattern>(&self, from: P, to: &str) -> String {
        replace_str(self.as_str(), from, to)
    }

    #[inline]
    pub fn replacen<P: StrPattern>(&self, from: P, to: &str, count: usize) -> String {
        replacen_str(self.as_str(), from, to, count)
    }
}

pub struct StringDrain<'a> {
    vec_drain: Drain<'a, u8>,
}

impl<'a> StringDrain<'a> {
    #[inline]
    pub fn as_str(&self) -> &str {
        unsafe { str::from_utf8_unchecked(self.vec_drain.as_slice()) }
    }
}

impl Iterator for StringDrain<'_> {
    type Item = char;

    #[inline]
    fn next(&mut self) -> Option<char> {
        let s = self.as_str();
        let ch = s.chars().next()?;
        for _ in 0..ch.len_utf8() {
            let _ = self.vec_drain.next();
        }
        Some(ch)
    }
}

impl DoubleEndedIterator for StringDrain<'_> {
    #[inline]
    fn next_back(&mut self) -> Option<char> {
        let s = self.as_str();
        let ch = s.chars().next_back()?;
        for _ in 0..ch.len_utf8() {
            let _ = self.vec_drain.next_back();
        }
        Some(ch)
    }
}

impl Deref for String {
    type Target = str;

    #[inline]
    fn deref(&self) -> &str {
        unsafe { str::from_utf8_unchecked(&self.vec) }
    }
}

impl DerefMut for String {
    #[inline]
    fn deref_mut(&mut self) -> &mut str {
        unsafe { str::from_utf8_unchecked_mut(&mut self.vec) }
    }
}

impl<I: SliceIndex<str>> Index<I> for String {
    type Output = I::Output;

    #[inline]
    fn index(&self, index: I) -> &Self::Output {
        Index::index(&**self, index)
    }
}

impl<I: SliceIndex<str>> IndexMut<I> for String {
    #[inline]
    fn index_mut(&mut self, index: I) -> &mut Self::Output {
        IndexMut::index_mut(&mut **self, index)
    }
}

impl Add<&str> for String {
    type Output = String;

    #[inline]
    fn add(mut self, other: &str) -> String {
        self.push_str(other);
        self
    }
}

impl AddAssign<&str> for String {
    #[inline]
    fn add_assign(&mut self, other: &str) {
        self.push_str(other);
    }
}

impl fmt::Write for String {
    #[inline]
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.push_str(s);
        Ok(())
    }

    #[inline]
    fn write_char(&mut self, c: char) -> fmt::Result {
        self.push(c);
        Ok(())
    }
}

impl fmt::Display for String {
    #[inline]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&**self, f)
    }
}

impl fmt::Debug for String {
    #[inline]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, f)
    }
}

impl Hash for String {
    #[inline]
    fn hash<H: Hasher>(&self, hasher: &mut H) {
        (**self).hash(hasher);
    }
}

impl FromStr for String {
    type Err = core::convert::Infallible;

    #[inline]
    fn from_str(s: &str) -> Result<String, Self::Err> {
        Ok(String::from(s))
    }
}

impl PartialEq<str> for String {
    #[inline]
    fn eq(&self, other: &str) -> bool {
        &**self == other
    }
}

impl PartialEq<&str> for String {
    #[inline]
    fn eq(&self, other: &&str) -> bool {
        &**self == *other
    }
}

impl PartialEq<&mut str> for String {
    #[inline]
    fn eq(&self, other: &&mut str) -> bool {
        &**self == &**other
    }
}

impl PartialEq<String> for str {
    #[inline]
    fn eq(&self, other: &String) -> bool {
        self == &**other
    }
}

impl PartialEq<String> for &str {
    #[inline]
    fn eq(&self, other: &String) -> bool {
        *self == &**other
    }
}

impl PartialEq<Cow<'_, str>> for String {
    #[inline]
    fn eq(&self, other: &Cow<'_, str>) -> bool {
        &**self == &**other
    }
}

impl PartialEq<String> for Cow<'_, str> {
    #[inline]
    fn eq(&self, other: &String) -> bool {
        &**self == &**other
    }
}

impl PartialOrd<str> for String {
    #[inline]
    fn partial_cmp(&self, other: &str) -> Option<Ordering> {
        PartialOrd::partial_cmp(&**self, other)
    }
}

impl AsRef<str> for String {
    #[inline]
    fn as_ref(&self) -> &str {
        self
    }
}

impl AsMut<str> for String {
    #[inline]
    fn as_mut(&mut self) -> &mut str {
        self
    }
}

impl AsRef<[u8]> for String {
    #[inline]
    fn as_ref(&self) -> &[u8] {
        self.as_bytes()
    }
}

impl Borrow<str> for String {
    #[inline]
    fn borrow(&self) -> &str {
        self
    }
}

impl BorrowMut<str> for String {
    #[inline]
    fn borrow_mut(&mut self) -> &mut str {
        self
    }
}

impl From<&str> for String {
    #[inline]
    fn from(s: &str) -> Self {
        Self {
            vec: Vec::from(s.as_bytes()),
        }
    }
}

impl From<&mut str> for String {
    #[inline]
    fn from(s: &mut str) -> Self {
        Self::from(&*s)
    }
}

impl From<&String> for String {
    #[inline]
    fn from(s: &String) -> Self {
        s.clone()
    }
}

impl From<Box<str>> for String {
    #[inline]
    fn from(s: Box<str>) -> Self {
        let slice = Box::<[u8]>::from(s);
        unsafe { Self::from_utf8_unchecked(slice.into_vec()) }
    }
}

impl From<Cow<'_, str>> for String {
    #[inline]
    fn from(s: Cow<'_, str>) -> Self {
        s.into_owned()
    }
}

impl From<char> for String {
    #[inline]
    fn from(c: char) -> Self {
        let mut s = Self::with_capacity(c.len_utf8());
        s.push(c);
        s
    }
}

impl FromIterator<char> for String {
    fn from_iter<I: IntoIterator<Item = char>>(iter: I) -> Self {
        let mut s = Self::new();
        s.extend(iter);
        s
    }
}

impl<'a> FromIterator<&'a char> for String {
    fn from_iter<I: IntoIterator<Item = &'a char>>(iter: I) -> Self {
        let mut s = Self::new();
        s.extend(iter);
        s
    }
}

impl<'a> FromIterator<&'a str> for String {
    fn from_iter<I: IntoIterator<Item = &'a str>>(iter: I) -> Self {
        let mut s = Self::new();
        s.extend(iter);
        s
    }
}

impl FromIterator<String> for String {
    fn from_iter<I: IntoIterator<Item = String>>(iter: I) -> Self {
        let mut s = Self::new();
        s.extend(iter);
        s
    }
}

impl FromIterator<Box<str>> for String {
    fn from_iter<I: IntoIterator<Item = Box<str>>>(iter: I) -> Self {
        let mut s = Self::new();
        s.extend(iter);
        s
    }
}

impl<'a> FromIterator<Cow<'a, str>> for String {
    fn from_iter<I: IntoIterator<Item = Cow<'a, str>>>(iter: I) -> Self {
        let mut s = Self::new();
        s.extend(iter);
        s
    }
}

impl Extend<char> for String {
    fn extend<I: IntoIterator<Item = char>>(&mut self, iter: I) {
        let iter = iter.into_iter();
        let (lower, _) = iter.size_hint();
        self.reserve(lower);
        for ch in iter {
            self.push(ch);
        }
    }
}

impl<'a> Extend<&'a char> for String {
    fn extend<I: IntoIterator<Item = &'a char>>(&mut self, iter: I) {
        for &ch in iter {
            self.push(ch);
        }
    }
}

impl<'a> Extend<&'a str> for String {
    fn extend<I: IntoIterator<Item = &'a str>>(&mut self, iter: I) {
        for s in iter {
            self.push_str(s);
        }
    }
}

impl Extend<String> for String {
    fn extend<I: IntoIterator<Item = String>>(&mut self, iter: I) {
        for s in iter {
            self.push_str(&s);
        }
    }
}

impl Extend<Box<str>> for String {
    fn extend<I: IntoIterator<Item = Box<str>>>(&mut self, iter: I) {
        for s in iter {
            self.push_str(&s);
        }
    }
}

impl<'a> Extend<Cow<'a, str>> for String {
    fn extend<I: IntoIterator<Item = Cow<'a, str>>>(&mut self, iter: I) {
        for s in iter {
            self.push_str(&s);
        }
    }
}
