//! `str` methods that build on the basic ones in the parent module.

use crate::clone::Clone;
use crate::fmt;
use crate::iter::{DoubleEndedIterator, FusedIterator, Iterator};
use crate::ops::{Bound, Range};
use crate::option::Option::{self, None, Some};
use crate::result::Result;

use super::{
    from_utf8_unchecked, from_utf8_unchecked_mut, CharSliceSearcher, Chars, Lines, MatchIndices, Matches, Pattern,
    DoubleEndedSearcher, ReverseSearcher, SearchStep, Searcher, SliceIndex, Split, SplitAsciiWhitespace, SplitInclusive, SplitTerminator, Utf8Error,
};

impl str {
    /// See `core::str::from_utf8`.
    #[inline]
    pub const fn from_utf8(v: &[u8]) -> Result<&str, Utf8Error> {
        super::from_utf8(v)
    }

    /// See `core::str::from_utf8_mut`.
    #[inline]
    pub const fn from_utf8_mut(v: &mut [u8]) -> Result<&mut str, Utf8Error> {
        super::from_utf8_mut(v)
    }

    /// See `core::str::from_utf8_unchecked`.
    #[inline]
    pub const unsafe fn from_utf8_unchecked(v: &[u8]) -> &str {
        super::from_utf8_unchecked(v)
    }

    /// See `core::str::from_utf8_unchecked_mut`.
    #[inline]
    pub const unsafe fn from_utf8_unchecked_mut(v: &mut [u8]) -> &mut str {
        super::from_utf8_unchecked_mut(v)
    }

    /// The last position up to `index` where a character starts or the string ends.
    #[inline]
    pub const fn floor_char_boundary(&self, index: usize) -> usize {
        if index >= self.len() {
            return self.len();
        }
        let mut at = index;
        while !self.is_char_boundary(at) {
            at -= 1;
        }
        at
    }

    /// The first position from `index` where a character starts or the string ends.
    #[inline]
    pub const fn ceil_char_boundary(&self, index: usize) -> usize {
        if index >= self.len() {
            return self.len();
        }
        let mut at = index;
        while !self.is_char_boundary(at) {
            at += 1;
        }
        at
    }

    /// The part `begin..end`, without checks.
    #[deprecated(since = "1.29.0", note = "use `get_unchecked(begin..end)` instead")]
    #[inline]
    pub unsafe fn slice_unchecked(&self, begin: usize, end: usize) -> &str {
        self.get_unchecked(begin..end)
    }

    /// The part `begin..end` for writing, without checks.
    #[deprecated(since = "1.29.0", note = "use `get_unchecked_mut(begin..end)` instead")]
    #[inline]
    pub unsafe fn slice_mut_unchecked(&mut self, begin: usize, end: usize) -> &mut str {
        self.get_unchecked_mut(begin..end)
    }

    /// Divides the string at `mid`, unless that is outside or inside a character.
    #[inline]
    pub const fn split_at_checked(&self, mid: usize) -> Option<(&str, &str)> {
        if !self.is_char_boundary(mid) {
            return None;
        }
        let (a, b) = self.as_bytes().split_at(mid);
        Some(unsafe { (from_utf8_unchecked(a), from_utf8_unchecked(b)) })
    }

    /// Divides the mutable string at `mid`, unless that is outside or inside a character.
    #[inline]
    pub const fn split_at_mut_checked(&mut self, mid: usize) -> Option<(&mut str, &mut str)> {
        if !self.is_char_boundary(mid) {
            return None;
        }
        unsafe {
            let (a, b) = self.as_bytes_mut().split_at_mut(mid);
            Some((from_utf8_unchecked_mut(a), from_utf8_unchecked_mut(b)))
        }
    }

    /// The lines of the string.
    #[deprecated(since = "1.4.0", note = "use lines() instead now")]
    #[inline]
    #[allow(deprecated)]
    pub fn lines_any(&self) -> LinesAny<'_> {
        LinesAny(self.lines())
    }

    /// The string encoded as UTF-16.
    #[inline]
    pub fn encode_utf16(&self) -> EncodeUtf16<'_> {
        EncodeUtf16 { chars: self.chars(), extra: 0 }
    }

    /// The parts between matches from the end, without an empty part at the end.
    #[inline]
    pub fn rsplit_terminator<'a, P: Pattern<'a>>(&'a self, pat: P) -> RSplitTerminator<'a, P>
    where
        P::Searcher: ReverseSearcher<'a>,
    {
        RSplitTerminator { inner: self.split_terminator(pat) }
    }

    /// The matches from the end.
    #[inline]
    pub fn rmatches<'a, P: Pattern<'a>>(&'a self, pat: P) -> RMatches<'a, P>
    where
        P::Searcher: ReverseSearcher<'a>,
    {
        RMatches { inner: self.matches(pat) }
    }

    /// The matches from the end with their positions.
    #[inline]
    pub fn rmatch_indices<'a, P: Pattern<'a>>(&'a self, pat: P) -> RMatchIndices<'a, P>
    where
        P::Searcher: ReverseSearcher<'a>,
    {
        RMatchIndices { inner: self.match_indices(pat) }
    }

    /// The string without whitespace at the start.
    #[deprecated(since = "1.33.0", note = "superseded by `trim_start`", suggestion = "trim_start")]
    #[inline]
    pub fn trim_left(&self) -> &str {
        self.trim_start()
    }

    /// The string without whitespace at the end.
    #[deprecated(since = "1.33.0", note = "superseded by `trim_end`", suggestion = "trim_end")]
    #[inline]
    pub fn trim_right(&self) -> &str {
        self.trim_end()
    }

    /// The string without the matches at the start.
    #[deprecated(since = "1.33.0", note = "superseded by `trim_start_matches`", suggestion = "trim_start_matches")]
    pub fn trim_left_matches<'a, P: Pattern<'a>>(&'a self, pat: P) -> &'a str {
        self.trim_start_matches(pat)
    }

    /// The string without the matches at the end.
    #[deprecated(since = "1.33.0", note = "superseded by `trim_end_matches`", suggestion = "trim_end_matches")]
    pub fn trim_right_matches<'a, P: Pattern<'a>>(&'a self, pat: P) -> &'a str
    where
        P::Searcher: ReverseSearcher<'a>,
    {
        self.trim_end_matches(pat)
    }

    /// What is between `prefix` and `suffix`, if the string has both.
    pub fn strip_circumfix<'a, P: Pattern<'a>, S: Pattern<'a>>(&'a self, prefix: P, suffix: S) -> Option<&'a str>
    where
        S::Searcher: ReverseSearcher<'a>,
    {
        match self.strip_prefix(prefix) {
            Some(rest) => rest.strip_suffix(suffix),
            None => None,
        }
    }

    /// The string without `prefix`, if it starts with it.
    pub fn trim_prefix<'a, P: Pattern<'a>>(&'a self, prefix: P) -> &'a str {
        match self.strip_prefix(prefix) {
            Some(rest) => rest,
            None => self,
        }
    }

    /// The string without `suffix`, if it ends with it.
    pub fn trim_suffix<'a, P: Pattern<'a>>(&'a self, suffix: P) -> &'a str
    where
        P::Searcher: ReverseSearcher<'a>,
    {
        match self.strip_suffix(suffix) {
            Some(rest) => rest,
            None => self,
        }
    }

    /// Converts the ASCII letters to upper case in place.
    #[inline]
    pub const fn make_ascii_uppercase(&mut self) {
        unsafe { self.as_bytes_mut() }.make_ascii_uppercase()
    }

    /// Converts the ASCII letters to lower case in place.
    #[inline]
    pub const fn make_ascii_lowercase(&mut self) {
        unsafe { self.as_bytes_mut() }.make_ascii_lowercase()
    }

    /// The string without ASCII whitespace at the start.
    #[inline]
    pub const fn trim_ascii_start(&self) -> &str {
        unsafe { from_utf8_unchecked(self.as_bytes().trim_ascii_start()) }
    }

    /// The string without ASCII whitespace at the end.
    #[inline]
    pub const fn trim_ascii_end(&self) -> &str {
        unsafe { from_utf8_unchecked(self.as_bytes().trim_ascii_end()) }
    }

    /// The string without ASCII whitespace at both ends.
    #[inline]
    pub const fn trim_ascii(&self) -> &str {
        unsafe { from_utf8_unchecked(self.as_bytes().trim_ascii()) }
    }

    /// The range of bytes that `substr` covers, if it is a part of this string.
    pub fn substr_range(&self, substr: &str) -> Option<crate::range::Range<usize>> {
        self.as_bytes().subslice_range(substr.as_bytes())
    }
}

/// Iterator over lines, see `str::lines_any`.
#[deprecated(since = "1.4.0", note = "use lines()/Lines instead now")]
#[derive(Debug, Clone)]
#[allow(deprecated)]
pub struct LinesAny<'a>(Lines<'a>);

#[allow(deprecated)]
impl<'a> Iterator for LinesAny<'a> {
    type Item = &'a str;
    #[inline]
    fn next(&mut self) -> Option<&'a str> {
        self.0.next()
    }
}

#[allow(deprecated)]
impl<'a> DoubleEndedIterator for LinesAny<'a> {
    #[inline]
    fn next_back(&mut self) -> Option<&'a str> {
        self.0.next_back()
    }
}

impl<'a> DoubleEndedIterator for Lines<'a> {
    fn next_back(&mut self) -> Option<&'a str> {
        let (last, mut rest) = match self.bytes.split_last() {
            Some(parts) => parts,
            None => return None,
        };
        if *last == b'\n' {
            // The carriage return belongs to the end of the line only before a line feed.
            if let [line @ .., b'\r'] = rest {
                rest = line;
            }
        } else {
            rest = self.bytes;
        }
        let mut start = rest.len();
        while start > 0 && rest[start - 1] != b'\n' {
            start -= 1;
        }
        self.bytes = &self.bytes[..start];
        Some(unsafe { from_utf8_unchecked(&rest[start..]) })
    }
}

impl<'a> DoubleEndedIterator for SplitAsciiWhitespace<'a> {
    fn next_back(&mut self) -> Option<&'a str> {
        let bytes = self.s.as_bytes().trim_ascii_end();
        if bytes.is_empty() {
            self.s = "";
            return None;
        }
        let mut start = bytes.len();
        while start > 0 && !bytes[start - 1].is_ascii_whitespace() {
            start -= 1;
        }
        self.s = unsafe { from_utf8_unchecked(&bytes[..start]) };
        Some(unsafe { from_utf8_unchecked(&bytes[start..]) })
    }
}

impl<'a> FusedIterator for SplitAsciiWhitespace<'a> {}

/// Iterator over the UTF-16 encoding, see `str::encode_utf16`.
#[derive(Clone)]
pub struct EncodeUtf16<'a> {
    chars: Chars<'a>,
    // The second half of the last character, or zero.
    extra: u16,
}

impl<'a> Iterator for EncodeUtf16<'a> {
    type Item = u16;

    #[inline]
    fn next(&mut self) -> Option<u16> {
        if self.extra != 0 {
            let unit = self.extra;
            self.extra = 0;
            return Some(unit);
        }
        match self.chars.next() {
            Some(c) => {
                let mut buf = [0u16; 2];
                if c.encode_utf16(&mut buf).len() == 2 {
                    self.extra = buf[1];
                }
                Some(buf[0])
            }
            None => None,
        }
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        // Characters of three bytes give one unit, those of four give two.
        let bytes = self.chars.bytes.len();
        let extra = (self.extra != 0) as usize;
        ((bytes + 2) / 3 + extra, Some(bytes + extra))
    }
}

impl FusedIterator for EncodeUtf16<'_> {}

impl fmt::Debug for EncodeUtf16<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EncodeUtf16").finish_non_exhaustive()
    }
}

macro_rules! reversed {
    ($($(#[$doc:meta])* $name:ident($inner:ident) -> $item:ty;)*) => {$(
        $(#[$doc])*
        pub struct $name<'a, P: Pattern<'a>> {
            inner: $inner<'a, P>,
        }

        impl<'a, P: Pattern<'a>> Iterator for $name<'a, P>
        where
            P::Searcher: ReverseSearcher<'a>,
        {
            type Item = $item;
            #[inline]
            fn next(&mut self) -> Option<$item> {
                self.inner.from_back()
            }
        }

        impl<'a, P: Pattern<'a>> DoubleEndedIterator for $name<'a, P>
        where
            P::Searcher: DoubleEndedSearcher<'a>,
        {
            #[inline]
            fn next_back(&mut self) -> Option<$item> {
                self.inner.next()
            }
        }

        impl<'a, P: Pattern<'a>> FusedIterator for $name<'a, P> where P::Searcher: ReverseSearcher<'a> {}

        impl<'a, P: Pattern<'a>> Clone for $name<'a, P>
        where
            P::Searcher: Clone,
        {
            fn clone(&self) -> Self {
                $name { inner: self.inner.clone() }
            }
        }
    )*};
}

reversed! {
    /// Iterator over parts from the end, see `str::rsplit_terminator`.
    RSplitTerminator(SplitTerminator) -> &'a str;
    /// Iterator over matches from the end, see `str::rmatches`.
    RMatches(Matches) -> &'a str;
    /// Iterator over matches from the end with positions, see `str::rmatch_indices`.
    RMatchIndices(MatchIndices) -> (usize, &'a str);
}

impl<'a, P: Pattern<'a>> Clone for Split<'a, P>
where
    P::Searcher: Clone,
{
    fn clone(&self) -> Self {
        Split {
            start: self.start,
            end: self.end,
            matcher: self.matcher.clone(),
            finished: self.finished,
            allow_trailing_empty: self.allow_trailing_empty,
        }
    }
}

macro_rules! clone_by_field {
    ($($name:ident { $($field:ident),* })*) => {$(
        impl<'a, P: Pattern<'a>> Clone for super::$name<'a, P>
        where
            P::Searcher: Clone,
        {
            fn clone(&self) -> Self {
                super::$name { $($field: self.$field.clone()),* }
            }
        }
    )*};
}

clone_by_field! {
    RSplit { inner }
    SplitN { inner, count }
    RSplitN { inner, count }
    SplitTerminator { inner }
    SplitInclusive { inner }
    Matches { matcher }
    MatchIndices { matcher }
}

/// Searches for any of the characters of an array that it owns.
#[derive(Debug, Clone)]
pub struct CharArraySearcher<'a, const N: usize> {
    haystack: &'a str,
    finger: usize,
    finger_back: usize,
    chars: [char; N],
}

impl<'a, const N: usize> CharArraySearcher<'a, N> {
    /// Does `step` with a searcher that borrows the characters.
    #[inline]
    fn step(&mut self, step: fn(&mut CharSliceSearcher<'a, '_>) -> SearchStep) -> SearchStep {
        let mut by_slice = CharSliceSearcher {
            haystack: self.haystack,
            finger: self.finger,
            finger_back: self.finger_back,
            chars: &self.chars,
        };
        let found = step(&mut by_slice);
        let (finger, finger_back) = (by_slice.finger, by_slice.finger_back);
        self.finger = finger;
        self.finger_back = finger_back;
        found
    }
}

unsafe impl<'a, const N: usize> Searcher<'a> for CharArraySearcher<'a, N> {
    #[inline]
    fn haystack(&self) -> &'a str {
        self.haystack
    }
    #[inline]
    fn next(&mut self) -> SearchStep {
        self.step(|s| s.next())
    }
}

impl<'a, const N: usize> DoubleEndedSearcher<'a> for CharArraySearcher<'a, N> {}
unsafe impl<'a, const N: usize> ReverseSearcher<'a> for CharArraySearcher<'a, N> {
    #[inline]
    fn next_back(&mut self) -> SearchStep {
        self.step(|s| s.next_back())
    }
}

impl<'a, const N: usize> Pattern<'a> for [char; N] {
    type Searcher = CharArraySearcher<'a, N>;
    #[inline]
    fn into_searcher(self, haystack: &'a str) -> CharArraySearcher<'a, N> {
        CharArraySearcher { haystack, finger: 0, finger_back: haystack.len(), chars: self }
    }
}

/// The bounds as a range. Panics when a bound is past `usize::MAX`.
fn checked_bounds(bounds: (Bound<usize>, Bound<usize>), len: usize) -> Range<usize> {
    match crate::slice::bounds_range(bounds, len) {
        Some(range) => range,
        None => panic!("range out of bounds"),
    }
}

impl SliceIndex<str> for (Bound<usize>, Bound<usize>) {
    type Output = str;
    #[inline]
    fn get(self, s: &str) -> Option<&str> {
        match crate::slice::bounds_range(self, s.len()) {
            Some(range) => range.get(s),
            None => None,
        }
    }
    #[inline]
    fn get_mut(self, s: &mut str) -> Option<&mut str> {
        match crate::slice::bounds_range(self, s.len()) {
            Some(range) => range.get_mut(s),
            None => None,
        }
    }
    #[inline]
    unsafe fn get_unchecked(self, s: *const str) -> *const str {
        checked_bounds(self, (s as *const [u8]).len()).get_unchecked(s)
    }
    #[inline]
    unsafe fn get_unchecked_mut(self, s: *mut str) -> *mut str {
        checked_bounds(self, (s as *mut [u8]).len()).get_unchecked_mut(s)
    }
    #[inline]
    fn index(self, s: &str) -> &str {
        checked_bounds(self, s.len()).index(s)
    }
    #[inline]
    fn index_mut(self, s: &mut str) -> &mut str {
        checked_bounds(self, s.len()).index_mut(s)
    }
}

/// Prints a splitter under the names that rustc's library has for its parts.
struct ShowSplit<'s, 'a, P: Pattern<'a>>(&'s Split<'a, P>);

impl<'a, P: Pattern<'a>> fmt::Debug for ShowSplit<'_, 'a, P>
where
    P::Searcher: fmt::Debug,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SplitInternal")
            .field("start", &self.0.start)
            .field("end", &self.0.end)
            .field("matcher", &self.0.matcher)
            .field("allow_trailing_empty", &self.0.allow_trailing_empty)
            .field("finished", &self.0.finished)
            .finish()
    }
}

struct ShowSplitN<'s, 'a, P: Pattern<'a>>(&'s Split<'a, P>, usize);

impl<'a, P: Pattern<'a>> fmt::Debug for ShowSplitN<'_, 'a, P>
where
    P::Searcher: fmt::Debug,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SplitNInternal").field("iter", &ShowSplit(self.0)).field("count", &self.1).finish()
    }
}

struct ShowMatcher<'s, S>(&'static str, &'s S);

impl<S: fmt::Debug> fmt::Debug for ShowMatcher<'_, S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple(self.0).field(self.1).finish()
    }
}

macro_rules! debug_by_part {
    ($($name:ident |$it:ident| $part:expr;)*) => {$(
        impl<'a, P: Pattern<'a>> fmt::Debug for super::$name<'a, P>
        where
            P::Searcher: fmt::Debug,
        {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                let $it = self;
                f.debug_tuple(stringify!($name)).field(&$part).finish()
            }
        }
    )*};
}

debug_by_part! {
    Split |it| ShowSplit(it);
    RSplit |it| ShowSplit(&it.inner);
    SplitTerminator |it| ShowSplit(&it.inner);
    RSplitTerminator |it| ShowSplit(&it.inner.inner);
    SplitN |it| ShowSplitN(&it.inner, it.count);
    RSplitN |it| ShowSplitN(&it.inner, it.count);
    Matches |it| ShowMatcher("MatchesInternal", &it.matcher);
    RMatches |it| ShowMatcher("MatchesInternal", &it.inner.matcher);
    MatchIndices |it| ShowMatcher("MatchIndicesInternal", &it.matcher);
    RMatchIndices |it| ShowMatcher("MatchIndicesInternal", &it.inner.matcher);
}

impl<'a, P: Pattern<'a>> fmt::Debug for super::SplitInclusive<'a, P>
where
    P::Searcher: fmt::Debug,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SplitInclusive").field("0", &ShowSplit(&self.inner)).finish()
    }
}
