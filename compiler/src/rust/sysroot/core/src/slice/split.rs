//! More ways to divide a slice: by a predicate, at an index, and by prefix and suffix.

use crate::clone::Clone;
use crate::cmp::PartialEq;
use crate::fmt;
use crate::iter::{DoubleEndedIterator, FusedIterator, Iterator};
use crate::mem;
use crate::ops::{Bound, FnMut, OneSidedRange, Range};
use crate::option::Option::{self, None, Some};

use super::{from_raw_parts, from_raw_parts_mut, RSplit, Split, SplitMut};

/// What `strip_prefix` and its like accept.
#[doc(hidden)]
pub trait SlicePattern {
    type Item;
    fn as_slice(&self) -> &[Self::Item];
}

impl<T> SlicePattern for [T] {
    type Item = T;
    #[inline]
    fn as_slice(&self) -> &[T] {
        self
    }
}

impl<T, const N: usize> SlicePattern for [T; N] {
    type Item = T;
    #[inline]
    fn as_slice(&self) -> &[T] {
        self
    }
}

impl<T> [T] {
    /// Divides the slice at `mid` without a check.
    #[inline]
    pub const unsafe fn split_at_unchecked(&self, mid: usize) -> (&[T], &[T]) {
        let p = self.as_ptr();
        (from_raw_parts(p, mid), from_raw_parts(p.add(mid), self.len() - mid))
    }

    /// Divides the mutable slice at `mid` without a check.
    #[inline]
    pub const unsafe fn split_at_mut_unchecked(&mut self, mid: usize) -> (&mut [T], &mut [T]) {
        let len = self.len();
        let p = self.as_mut_ptr();
        (from_raw_parts_mut(p, mid), from_raw_parts_mut(p.add(mid), len - mid))
    }

    /// Divides the slice at `mid`, unless that is outside.
    #[inline]
    pub const fn split_at_checked(&self, mid: usize) -> Option<(&[T], &[T])> {
        if mid <= self.len() {
            Some(unsafe { self.split_at_unchecked(mid) })
        } else {
            None
        }
    }

    /// Divides the mutable slice at `mid`, unless that is outside.
    #[inline]
    pub const fn split_at_mut_checked(&mut self, mid: usize) -> Option<(&mut [T], &mut [T])> {
        if mid <= self.len() {
            Some(unsafe { self.split_at_mut_unchecked(mid) })
        } else {
            None
        }
    }

    /// The parts that end with an element for which `pred` holds.
    #[inline]
    pub fn split_inclusive<F: FnMut(&T) -> bool>(&self, pred: F) -> SplitInclusive<'_, T, F> {
        SplitInclusive { v: self, pred, finished: self.is_empty() }
    }

    /// The parts that end with an element for which `pred` holds, for writing.
    #[inline]
    pub fn split_inclusive_mut<F: FnMut(&T) -> bool>(&mut self, pred: F) -> SplitInclusiveMut<'_, T, F> {
        let finished = self.is_empty();
        SplitInclusiveMut { v: self, pred, finished }
    }

    /// The parts between elements for which `pred` holds, from the end, for writing.
    #[inline]
    pub fn rsplit_mut<F: FnMut(&T) -> bool>(&mut self, pred: F) -> RSplitMut<'_, T, F> {
        RSplitMut { inner: self.split_mut(pred) }
    }

    /// At most `n` parts between elements for which `pred` holds, for writing.
    #[inline]
    pub fn splitn_mut<F: FnMut(&T) -> bool>(&mut self, n: usize, pred: F) -> SplitNMut<'_, T, F> {
        SplitNMut { inner: self.split_mut(pred), count: n }
    }

    /// At most `n` parts between elements for which `pred` holds, from the end, for writing.
    #[inline]
    pub fn rsplitn_mut<F: FnMut(&T) -> bool>(&mut self, n: usize, pred: F) -> RSplitNMut<'_, T, F> {
        RSplitNMut { inner: self.rsplit_mut(pred), count: n }
    }

    /// The rest after `prefix`, if the slice starts with it.
    pub fn strip_prefix<P: SlicePattern<Item = T> + ?Sized>(&self, prefix: &P) -> Option<&[T]>
    where
        T: PartialEq,
    {
        let prefix = prefix.as_slice();
        if self.starts_with(prefix) { Some(&self[prefix.len()..]) } else { None }
    }

    /// The rest before `suffix`, if the slice ends with it.
    pub fn strip_suffix<P: SlicePattern<Item = T> + ?Sized>(&self, suffix: &P) -> Option<&[T]>
    where
        T: PartialEq,
    {
        let suffix = suffix.as_slice();
        if self.ends_with(suffix) { Some(&self[..self.len() - suffix.len()]) } else { None }
    }

    /// What is between `prefix` and `suffix`, if the slice has both.
    pub fn strip_circumfix<S, P>(&self, prefix: &P, suffix: &S) -> Option<&[T]>
    where
        T: PartialEq,
        S: SlicePattern<Item = T> + ?Sized,
        P: SlicePattern<Item = T> + ?Sized,
    {
        match self.strip_prefix(prefix) {
            Some(rest) => rest.strip_suffix(suffix),
            None => None,
        }
    }

    /// The slice without `prefix`, if it starts with it.
    pub fn trim_prefix<P: SlicePattern<Item = T> + ?Sized>(&self, prefix: &P) -> &[T]
    where
        T: PartialEq,
    {
        match self.strip_prefix(prefix) {
            Some(rest) => rest,
            None => self,
        }
    }

    /// The slice without `suffix`, if it ends with it.
    pub fn trim_suffix<P: SlicePattern<Item = T> + ?Sized>(&self, suffix: &P) -> &[T]
    where
        T: PartialEq,
    {
        match self.strip_suffix(suffix) {
            Some(rest) => rest,
            None => self,
        }
    }

    /// Takes the part that `range` names out of the slice reference.
    #[inline]
    pub fn split_off<'a, R: OneSidedRange<usize>>(self: &mut &'a Self, range: R) -> Option<&'a Self> {
        let (front, at) = match one_sided(&range) {
            Some(d) => d,
            None => return None,
        };
        let (head, tail) = match self.split_at_checked(at) {
            Some(parts) => parts,
            None => return None,
        };
        if front {
            *self = tail;
            Some(head)
        } else {
            *self = head;
            Some(tail)
        }
    }

    /// Takes the part that `range` names out of the mutable slice reference.
    #[inline]
    pub fn split_off_mut<'a, R: OneSidedRange<usize>>(self: &mut &'a mut Self, range: R) -> Option<&'a mut Self> {
        let (front, at) = match one_sided(&range) {
            Some(d) => d,
            None => return None,
        };
        if at > self.len() {
            return None;
        }
        let (head, tail) = mem::replace(self, &mut []).split_at_mut(at);
        if front {
            *self = tail;
            Some(head)
        } else {
            *self = head;
            Some(tail)
        }
    }

    /// Takes the first element out of the slice reference.
    #[inline]
    pub fn split_off_first<'a>(self: &mut &'a Self) -> Option<&'a T> {
        let (first, rest) = match self.split_first() {
            Some(parts) => parts,
            None => return None,
        };
        *self = rest;
        Some(first)
    }

    /// Takes the first element out of the mutable slice reference.
    #[inline]
    pub fn split_off_first_mut<'a>(self: &mut &'a mut Self) -> Option<&'a mut T> {
        let (first, rest) = match mem::replace(self, &mut []).split_first_mut() {
            Some(parts) => parts,
            None => return None,
        };
        *self = rest;
        Some(first)
    }

    /// Takes the last element out of the slice reference.
    #[inline]
    pub fn split_off_last<'a>(self: &mut &'a Self) -> Option<&'a T> {
        let (last, rest) = match self.split_last() {
            Some(parts) => parts,
            None => return None,
        };
        *self = rest;
        Some(last)
    }

    /// Takes the last element out of the mutable slice reference.
    #[inline]
    pub fn split_off_last_mut<'a>(self: &mut &'a mut Self) -> Option<&'a mut T> {
        let (last, rest) = match mem::replace(self, &mut []).split_last_mut() {
            Some(parts) => parts,
            None => return None,
        };
        *self = rest;
        Some(last)
    }

    /// The index of the element that `element` refers to, if it is one of this slice.
    #[cfg_attr(silk_rustc, track_caller)]
    pub fn element_offset(&self, element: &T) -> Option<usize> {
        let size = mem::size_of::<T>();
        if size == 0 {
            crate::panicking::panic("elements are zero-sized");
        }
        let bytes = (element as *const T as usize).wrapping_sub(self.as_ptr() as usize);
        if bytes % size != 0 || bytes / size >= self.len() {
            None
        } else {
            Some(bytes / size)
        }
    }

    /// The range of indices that `subslice` covers, if it is a part of this slice.
    #[cfg_attr(silk_rustc, track_caller)]
    pub fn subslice_range(&self, subslice: &[T]) -> Option<crate::range::Range<usize>> {
        let size = mem::size_of::<T>();
        if size == 0 {
            crate::panicking::panic("elements are zero-sized");
        }
        let bytes = (subslice.as_ptr() as usize).wrapping_sub(self.as_ptr() as usize);
        if bytes % size != 0 {
            return None;
        }
        let start = bytes / size;
        let end = start.wrapping_add(subslice.len());
        if start <= self.len() && end <= self.len() { Some(crate::range::Range { start, end }) } else { None }
    }
}

/// Whether a range without one bound names the front, and where it divides the slice.
fn one_sided<R: OneSidedRange<usize>>(range: &R) -> Option<(bool, usize)> {
    match (range.start_bound(), range.end_bound()) {
        (Bound::Unbounded, Bound::Excluded(i)) => Some((true, *i)),
        (Bound::Unbounded, Bound::Included(i)) => match i.checked_add(1) {
            Some(i) => Some((true, i)),
            None => None,
        },
        (Bound::Excluded(i), Bound::Unbounded) => match i.checked_add(1) {
            Some(i) => Some((false, i)),
            None => None,
        },
        (Bound::Included(i), Bound::Unbounded) => Some((false, *i)),
        _ => None,
    }
}

impl<'a, T, P: FnMut(&T) -> bool> SplitMut<'a, T, P> {
    /// The remaining elements as one part.
    #[inline]
    fn finish(&mut self) -> Option<&'a mut [T]> {
        if self.finished {
            None
        } else {
            self.finished = true;
            Some(mem::replace(&mut self.v, &mut []))
        }
    }
}

impl<'a, T, P: FnMut(&T) -> bool> DoubleEndedIterator for SplitMut<'a, T, P> {
    #[inline]
    fn next_back(&mut self) -> Option<&'a mut [T]> {
        if self.finished {
            return None;
        }
        let mut i = self.v.len();
        while i > 0 {
            i -= 1;
            if (self.pred)(&self.v[i]) {
                let (head, tail) = mem::replace(&mut self.v, &mut []).split_at_mut(i);
                self.v = head;
                return Some(&mut tail[1..]);
            }
        }
        self.finish()
    }
}

impl<'a, T, P: FnMut(&T) -> bool> FusedIterator for SplitMut<'a, T, P> {}

/// Iterator over parts that include the element that ends them, see `<[T]>::split_inclusive`.
pub struct SplitInclusive<'a, T: 'a, P> {
    v: &'a [T],
    pred: P,
    finished: bool,
}

impl<T, P: Clone> Clone for SplitInclusive<'_, T, P> {
    fn clone(&self) -> Self {
        SplitInclusive { v: self.v, pred: self.pred.clone(), finished: self.finished }
    }
}

impl<'a, T, P: FnMut(&T) -> bool> Iterator for SplitInclusive<'a, T, P> {
    type Item = &'a [T];

    #[inline]
    fn next(&mut self) -> Option<&'a [T]> {
        if self.finished {
            return None;
        }
        let mut n = 0;
        while n < self.v.len() {
            n += 1;
            if (self.pred)(&self.v[n - 1]) {
                break;
            }
        }
        let (head, tail) = self.v.split_at(n);
        self.v = tail;
        self.finished = tail.is_empty();
        Some(head)
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        if self.finished { (0, Some(0)) } else { (1, Some(self.v.len().max(1))) }
    }
}

/// Where the last part of `v` starts, when parts include the element that ends them.
fn inclusive_start<T, P: FnMut(&T) -> bool>(v: &[T], pred: &mut P) -> usize {
    // The last element ends the last part whether or not the predicate holds for it.
    let mut i = v.len().saturating_sub(1);
    while i > 0 && !pred(&v[i - 1]) {
        i -= 1;
    }
    i
}

impl<'a, T, P: FnMut(&T) -> bool> DoubleEndedIterator for SplitInclusive<'a, T, P> {
    #[inline]
    fn next_back(&mut self) -> Option<&'a [T]> {
        if self.finished {
            return None;
        }
        let (head, tail) = self.v.split_at(inclusive_start(self.v, &mut self.pred));
        self.v = head;
        self.finished = head.is_empty();
        Some(tail)
    }
}

impl<'a, T, P: FnMut(&T) -> bool> FusedIterator for SplitInclusive<'a, T, P> {}

/// Iterator over parts for writing, see `<[T]>::split_inclusive_mut`.
pub struct SplitInclusiveMut<'a, T: 'a, P> {
    v: &'a mut [T],
    pred: P,
    finished: bool,
}

impl<'a, T, P: FnMut(&T) -> bool> Iterator for SplitInclusiveMut<'a, T, P> {
    type Item = &'a mut [T];

    #[inline]
    fn next(&mut self) -> Option<&'a mut [T]> {
        if self.finished {
            return None;
        }
        let mut n = 0;
        while n < self.v.len() {
            n += 1;
            if (self.pred)(&self.v[n - 1]) {
                break;
            }
        }
        let (head, tail) = mem::replace(&mut self.v, &mut []).split_at_mut(n);
        self.finished = tail.is_empty();
        self.v = tail;
        Some(head)
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        if self.finished { (0, Some(0)) } else { (1, Some(self.v.len().max(1))) }
    }
}

impl<'a, T, P: FnMut(&T) -> bool> DoubleEndedIterator for SplitInclusiveMut<'a, T, P> {
    #[inline]
    fn next_back(&mut self) -> Option<&'a mut [T]> {
        if self.finished {
            return None;
        }
        let at = inclusive_start(self.v, &mut self.pred);
        let (head, tail) = mem::replace(&mut self.v, &mut []).split_at_mut(at);
        self.finished = head.is_empty();
        self.v = head;
        Some(tail)
    }
}

impl<'a, T, P: FnMut(&T) -> bool> FusedIterator for SplitInclusiveMut<'a, T, P> {}

/// Iterator over parts from the end, see `<[T]>::rsplit_mut`.
pub struct RSplitMut<'a, T: 'a, P> {
    inner: SplitMut<'a, T, P>,
}

impl<'a, T, P: FnMut(&T) -> bool> Iterator for RSplitMut<'a, T, P> {
    type Item = &'a mut [T];
    #[inline]
    fn next(&mut self) -> Option<&'a mut [T]> {
        self.inner.next_back()
    }
}

impl<'a, T, P: FnMut(&T) -> bool> DoubleEndedIterator for RSplitMut<'a, T, P> {
    #[inline]
    fn next_back(&mut self) -> Option<&'a mut [T]> {
        self.inner.next()
    }
}

impl<'a, T, P: FnMut(&T) -> bool> FusedIterator for RSplitMut<'a, T, P> {}

/// Iterator over a limited number of parts, see `<[T]>::splitn_mut`.
pub struct SplitNMut<'a, T: 'a, P> {
    inner: SplitMut<'a, T, P>,
    count: usize,
}

impl<'a, T, P: FnMut(&T) -> bool> Iterator for SplitNMut<'a, T, P> {
    type Item = &'a mut [T];
    #[inline]
    fn next(&mut self) -> Option<&'a mut [T]> {
        match self.count {
            0 => None,
            1 => {
                self.count = 0;
                self.inner.finish()
            }
            _ => {
                self.count -= 1;
                self.inner.next()
            }
        }
    }
}

/// Iterator over a limited number of parts from the end, see `<[T]>::rsplitn_mut`.
pub struct RSplitNMut<'a, T: 'a, P> {
    inner: RSplitMut<'a, T, P>,
    count: usize,
}

impl<'a, T, P: FnMut(&T) -> bool> Iterator for RSplitNMut<'a, T, P> {
    type Item = &'a mut [T];
    #[inline]
    fn next(&mut self) -> Option<&'a mut [T]> {
        match self.count {
            0 => None,
            1 => {
                self.count = 0;
                self.inner.inner.finish()
            }
            _ => {
                self.count -= 1;
                self.inner.next()
            }
        }
    }
}

impl<T, P: Clone> Clone for Split<'_, T, P> {
    fn clone(&self) -> Self {
        Split { v: self.v, pred: self.pred.clone(), finished: self.finished }
    }
}

impl<T, P: Clone> Clone for RSplit<'_, T, P> {
    fn clone(&self) -> Self {
        RSplit { inner: self.inner.clone() }
    }
}

macro_rules! debug_fields {
    ($($name:ident { $($field:ident).+ $(, $rest:ident)* } $label:literal;)*) => {$(
        impl<T: fmt::Debug, P> fmt::Debug for super::$name<'_, T, P> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_struct(stringify!($name)).field($label, &self.$($field).+)$(.field(stringify!($rest), &self.$rest))*.finish()
            }
        }
    )*};
}

debug_fields! {
    Split { v, finished } "v";
    SplitMut { v, finished } "v";
    SplitInclusive { v, finished } "v";
    SplitInclusiveMut { v, finished } "v";
}

macro_rules! debug_chunks {
    ($($name:ident { $($field:ident),* };)*) => {$(
        impl<T: fmt::Debug> fmt::Debug for super::$name<'_, T> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_struct(stringify!($name))$(.field(stringify!($field), &self.$field))*.finish()
            }
        }
    )*};
}

debug_chunks! {
    Windows { v, size };
    Chunks { v, chunk_size };
    ChunksMut { v, chunk_size };
    ChunksExact { v, rem, chunk_size };
    ChunksExactMut { v, rem, chunk_size };
    RChunks { v, chunk_size };
    RChunksMut { v, chunk_size };
    RChunksExact { v, rem, chunk_size };
    RChunksExactMut { v, rem, chunk_size };
}

impl<T: fmt::Debug> fmt::Debug for super::IterMut<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("IterMut").field(&self.as_slice()).finish()
    }
}

impl<T: fmt::Debug, P> fmt::Debug for RSplit<'_, T, P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RSplit").field("v", &self.inner.v).field("finished", &self.inner.finished).finish()
    }
}

/// The part of a limited iterator that counts, as it is printed.
struct Counted<'a, I>(&'a I, usize);

impl<I: fmt::Debug> fmt::Debug for Counted<'_, I> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GenericSplitN").field("iter", self.0).field("count", &self.1).finish()
    }
}

macro_rules! debug_splitn {
    ($($name:ident)*) => {$(
        impl<T: fmt::Debug, P: FnMut(&T) -> bool> fmt::Debug for super::$name<'_, T, P> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_struct(stringify!($name)).field("inner", &Counted(&self.inner, self.count)).finish()
            }
        }
    )*};
}

debug_splitn! { SplitN RSplitN SplitNMut RSplitNMut }

impl<T: fmt::Debug, P: FnMut(&T) -> bool> fmt::Debug for RSplitMut<'_, T, P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RSplitMut").field("v", &self.inner.v).field("finished", &self.inner.finished).finish()
    }
}

impl<T> AsRef<[T]> for super::Iter<'_, T> {
    #[inline]
    fn as_ref(&self) -> &[T] {
        self.as_slice()
    }
}

impl<T> AsRef<[T]> for super::IterMut<'_, T> {
    #[inline]
    fn as_ref(&self) -> &[T] {
        self.as_slice()
    }
}

impl<T> Default for super::Iter<'_, T> {
    fn default() -> Self {
        (&[]).into_iter()
    }
}

impl<T> Default for super::IterMut<'_, T> {
    fn default() -> Self {
        (&mut []).into_iter()
    }
}
