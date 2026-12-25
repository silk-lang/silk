//! Bytes that are mostly UTF-8, as valid parts and what is between them.

use crate::fmt::{self, Write};
use crate::iter::{FusedIterator, Iterator};
use crate::option::Option::{self, None, Some};
use crate::result::Result::{Err, Ok};

use super::from_utf8_unchecked;

#[cfg(silk_rustc)]
impl [u8] {
    /// The valid parts of the bytes, each with the invalid sequence that follows it.
    #[inline]
    pub fn utf8_chunks(&self) -> Utf8Chunks<'_> {
        Utf8Chunks { source: self }
    }
}

/// A valid part and the invalid sequence after it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Utf8Chunk<'a> {
    valid: &'a str,
    invalid: &'a [u8],
}

impl<'a> Utf8Chunk<'a> {
    /// The valid part, which can be empty.
    #[inline]
    pub fn valid(&self) -> &'a str {
        self.valid
    }

    /// The invalid sequence, which is only empty at the end.
    #[inline]
    pub fn invalid(&self) -> &'a [u8] {
        self.invalid
    }
}

/// Iterator over `Utf8Chunk`, see `<[u8]>::utf8_chunks`.
#[derive(Clone)]
pub struct Utf8Chunks<'a> {
    source: &'a [u8],
}

impl<'a> Iterator for Utf8Chunks<'a> {
    type Item = Utf8Chunk<'a>;

    fn next(&mut self) -> Option<Utf8Chunk<'a>> {
        if self.source.is_empty() {
            return None;
        }
        let (valid, invalid) = match super::run_utf8_validation(self.source) {
            Ok(()) => (self.source.len(), 0),
            Err(e) => {
                let at = e.valid_up_to();
                (at, e.error_len().unwrap_or(self.source.len() - at))
            }
        };
        let (head, tail) = self.source.split_at(valid + invalid);
        self.source = tail;
        let (valid, invalid) = head.split_at(valid);
        Some(Utf8Chunk { valid: unsafe { from_utf8_unchecked(valid) }, invalid })
    }
}

impl FusedIterator for Utf8Chunks<'_> {}

impl fmt::Debug for Utf8Chunks<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        try_res!(f.write_char('"'));
        for chunk in self.clone() {
            // A quote needs a backslash here, an apostrophe does not.
            for c in chunk.valid().chars() {
                if c == '\'' {
                    try_res!(f.write_char(c));
                } else {
                    for e in c.escape_debug() {
                        try_res!(f.write_char(e));
                    }
                }
            }
            for b in chunk.invalid() {
                try_res!(f.write_fmt(format_args!("\\x{:02X}", b)));
            }
        }
        f.write_char('"')
    }
}
