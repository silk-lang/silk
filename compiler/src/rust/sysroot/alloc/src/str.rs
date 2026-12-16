pub use core::str::*;

use crate::borrow::ToOwned;
use crate::boxed::Box;
use crate::string::String;
use crate::vec::Vec;

pub fn from_boxed_utf8_unchecked(v: Box<[u8]>) -> Box<str> {
    unsafe { Box::from_raw(Box::into_raw(v) as *mut str) }
}

pub trait StrPattern {
    fn find_next_match(&self, haystack: &str) -> Option<(usize, usize)>;
}

impl StrPattern for &str {
    #[inline]
    fn find_next_match(&self, haystack: &str) -> Option<(usize, usize)> {
        haystack.find(*self).map(|pos| (pos, pos + self.len()))
    }
}

impl StrPattern for char {
    #[inline]
    fn find_next_match(&self, haystack: &str) -> Option<(usize, usize)> {
        haystack.find(*self).map(|pos| (pos, pos + self.len_utf8()))
    }
}

impl StrPattern for &[char] {
    #[inline]
    fn find_next_match(&self, haystack: &str) -> Option<(usize, usize)> {
        for (idx, ch) in haystack.char_indices() {
            if self.contains(&ch) {
                return Some((idx, idx + ch.len_utf8()));
            }
        }
        None
    }
}

pub fn replace_str<P: StrPattern>(s: &str, from: P, to: &str) -> String {
    replacen_str(s, from, to, usize::MAX)
}

pub fn replacen_str<P: StrPattern>(s: &str, from: P, to: &str, count: usize) -> String {
    if count == 0 {
        return s.to_owned();
    }
    let mut result = String::new();
    let mut last_end = 0usize;
    let mut remaining = count;
    while remaining > 0 {
        let rest = &s[last_end..];
        match from.find_next_match(rest) {
            Some((rel_start, rel_end)) => {
                let start = last_end + rel_start;
                let end = last_end + rel_end;
                result.push_str(&s[last_end..start]);
                result.push_str(to);
                remaining -= 1;
                if rel_start == rel_end {
                    // Empty pattern match: advance by one char to prevent infinite loop.
                    if end >= s.len() {
                        last_end = end;
                        break;
                    }
                    let next_ch = s[end..].chars().next().unwrap();
                    let next_end = end + next_ch.len_utf8();
                    result.push_str(&s[end..next_end]);
                    last_end = next_end;
                } else {
                    last_end = end;
                }
            }
            None => break,
        }
    }
    if result.is_empty() && last_end == 0 {
        return s.to_owned();
    }
    result.push_str(&s[last_end..]);
    result
}

pub fn repeat_str(s: &str, n: usize) -> String {
    if n == 0 || s.is_empty() {
        return String::new();
    }
    let len = s.len().checked_mul(n).expect("capacity overflow");
    let mut buf = Vec::with_capacity(len);
    for _ in 0..n {
        buf.extend_from_slice(s.as_bytes());
    }
    unsafe { String::from_utf8_unchecked(buf) }
}

pub fn to_ascii_lowercase_str(s: &str) -> String {
    let mut bytes = Vec::from(s.as_bytes());
    bytes.make_ascii_lowercase();
    unsafe { String::from_utf8_unchecked(bytes) }
}

pub fn to_ascii_uppercase_str(s: &str) -> String {
    let mut bytes = Vec::from(s.as_bytes());
    bytes.make_ascii_uppercase();
    unsafe { String::from_utf8_unchecked(bytes) }
}

#[cfg(vel_rustc)]
impl str {
    #[inline]
    pub fn replace<P: StrPattern>(&self, from: P, to: &str) -> String {
        replace_str(self, from, to)
    }

    #[inline]
    pub fn replacen<P: StrPattern>(&self, from: P, to: &str, count: usize) -> String {
        replacen_str(self, from, to, count)
    }

    #[inline]
    pub fn repeat(&self, n: usize) -> String {
        repeat_str(self, n)
    }

    #[inline]
    pub fn to_ascii_lowercase(&self) -> String {
        to_ascii_lowercase_str(self)
    }

    #[inline]
    pub fn to_ascii_uppercase(&self) -> String {
        to_ascii_uppercase_str(self)
    }

    #[inline]
    pub fn into_string(self: Box<str>) -> String {
        String::from(self)
    }

    #[inline]
    pub fn into_boxed_bytes(self: Box<str>) -> Box<[u8]> {
        Box::from(self)
    }
}
