//! The range types that are `Copy` and give their iterators by `IntoIterator`. The range syntax still
//! makes the types of `core::ops`, which `legacy` names.

use crate::clone::Clone;
use crate::cmp::PartialOrd;
use crate::convert::From;
use crate::fmt;
use crate::iter::{DoubleEndedIterator, ExactSizeIterator, FusedIterator, IntoIterator, Iterator, Step};
use crate::ops::{Bound, RangeBounds};
use crate::option::Option::{self, None, Some};
use crate::slice::SliceIndex;

/// The range types of `core::ops`.
pub mod legacy {
    pub use crate::ops::{Range, RangeFrom, RangeInclusive, RangeToInclusive};
}

pub use crate::ops::{RangeFull, RangeTo};

/// The values from `start` up to but without `end`.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Range<Idx> {
    /// The first value.
    pub start: Idx,
    /// The end, which is not in the range.
    pub end: Idx,
}

/// The values from `start` to `last`.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct RangeInclusive<Idx> {
    /// The first value.
    pub start: Idx,
    /// The last value.
    pub last: Idx,
}

/// The values from `start` on.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct RangeFrom<Idx> {
    /// The first value.
    pub start: Idx,
}

/// The values up to `last`.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct RangeToInclusive<Idx> {
    /// The last value.
    pub last: Idx,
}

impl<Idx: fmt::Debug> fmt::Debug for Range<Idx> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        try_res!(self.start.fmt(f));
        try_res!(f.write_str(".."));
        self.end.fmt(f)
    }
}

impl<Idx: fmt::Debug> fmt::Debug for RangeInclusive<Idx> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        try_res!(self.start.fmt(f));
        try_res!(f.write_str("..="));
        self.last.fmt(f)
    }
}

impl<Idx: fmt::Debug> fmt::Debug for RangeFrom<Idx> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        try_res!(self.start.fmt(f));
        f.write_str("..")
    }
}

impl<Idx: fmt::Debug> fmt::Debug for RangeToInclusive<Idx> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        try_res!(f.write_str("..="));
        self.last.fmt(f)
    }
}

impl<Idx: Step> Range<Idx> {
    /// An iterator over the values.
    #[inline]
    pub fn iter(&self) -> RangeIter<Idx> {
        self.clone().into_iter()
    }
}

impl<Idx: Step> RangeInclusive<Idx> {
    /// An iterator over the values.
    #[inline]
    pub fn iter(&self) -> RangeInclusiveIter<Idx> {
        self.clone().into_iter()
    }
}

impl<Idx: Step> RangeFrom<Idx> {
    /// An iterator over the values.
    #[inline]
    pub fn iter(&self) -> RangeFromIter<Idx> {
        self.clone().into_iter()
    }
}

impl<Idx: PartialOrd<Idx>> Range<Idx> {
    /// Whether `item` is in the range.
    #[inline]
    pub fn contains<U>(&self, item: &U) -> bool
    where
        Idx: PartialOrd<U>,
        U: ?Sized + PartialOrd<Idx>,
    {
        <Self as RangeBounds<Idx>>::contains(self, item)
    }

    /// Whether no value is in the range.
    #[inline]
    pub fn is_empty(&self) -> bool {
        !(self.start < self.end)
    }
}

impl<Idx: PartialOrd<Idx>> RangeInclusive<Idx> {
    /// Whether `item` is in the range.
    #[inline]
    pub fn contains<U>(&self, item: &U) -> bool
    where
        Idx: PartialOrd<U>,
        U: ?Sized + PartialOrd<Idx>,
    {
        <Self as RangeBounds<Idx>>::contains(self, item)
    }

    /// Whether no value is in the range.
    #[inline]
    pub fn is_empty(&self) -> bool {
        !(self.start <= self.last)
    }
}

impl<Idx: PartialOrd<Idx>> RangeFrom<Idx> {
    /// Whether `item` is in the range.
    #[inline]
    pub fn contains<U>(&self, item: &U) -> bool
    where
        Idx: PartialOrd<U>,
        U: ?Sized + PartialOrd<Idx>,
    {
        <Self as RangeBounds<Idx>>::contains(self, item)
    }
}

impl<Idx: PartialOrd<Idx>> RangeToInclusive<Idx> {
    /// Whether `item` is in the range.
    #[inline]
    pub fn contains<U>(&self, item: &U) -> bool
    where
        Idx: PartialOrd<U>,
        U: ?Sized + PartialOrd<Idx>,
    {
        <Self as RangeBounds<Idx>>::contains(self, item)
    }
}

impl<T> RangeBounds<T> for Range<T> {
    #[inline]
    fn start_bound(&self) -> Bound<&T> {
        Bound::Included(&self.start)
    }
    #[inline]
    fn end_bound(&self) -> Bound<&T> {
        Bound::Excluded(&self.end)
    }
}

impl<T> RangeBounds<T> for Range<&T> {
    #[inline]
    fn start_bound(&self) -> Bound<&T> {
        Bound::Included(self.start)
    }
    #[inline]
    fn end_bound(&self) -> Bound<&T> {
        Bound::Excluded(self.end)
    }
}

impl<T> RangeBounds<T> for RangeInclusive<T> {
    #[inline]
    fn start_bound(&self) -> Bound<&T> {
        Bound::Included(&self.start)
    }
    #[inline]
    fn end_bound(&self) -> Bound<&T> {
        Bound::Included(&self.last)
    }
}

impl<T> RangeBounds<T> for RangeInclusive<&T> {
    #[inline]
    fn start_bound(&self) -> Bound<&T> {
        Bound::Included(self.start)
    }
    #[inline]
    fn end_bound(&self) -> Bound<&T> {
        Bound::Included(self.last)
    }
}

impl<T> RangeBounds<T> for RangeFrom<T> {
    #[inline]
    fn start_bound(&self) -> Bound<&T> {
        Bound::Included(&self.start)
    }
    #[inline]
    fn end_bound(&self) -> Bound<&T> {
        Bound::Unbounded
    }
}

impl<T> RangeBounds<T> for RangeFrom<&T> {
    #[inline]
    fn start_bound(&self) -> Bound<&T> {
        Bound::Included(self.start)
    }
    #[inline]
    fn end_bound(&self) -> Bound<&T> {
        Bound::Unbounded
    }
}

impl<T> RangeBounds<T> for RangeToInclusive<T> {
    #[inline]
    fn start_bound(&self) -> Bound<&T> {
        Bound::Unbounded
    }
    #[inline]
    fn end_bound(&self) -> Bound<&T> {
        Bound::Included(&self.last)
    }
}

impl<T> RangeBounds<T> for RangeToInclusive<&T> {
    #[inline]
    fn start_bound(&self) -> Bound<&T> {
        Bound::Unbounded
    }
    #[inline]
    fn end_bound(&self) -> Bound<&T> {
        Bound::Included(self.last)
    }
}

impl<T> From<Range<T>> for legacy::Range<T> {
    #[inline]
    fn from(r: Range<T>) -> Self {
        legacy::Range { start: r.start, end: r.end }
    }
}

impl<T> From<legacy::Range<T>> for Range<T> {
    #[inline]
    fn from(r: legacy::Range<T>) -> Self {
        Range { start: r.start, end: r.end }
    }
}

impl<T> From<RangeFrom<T>> for legacy::RangeFrom<T> {
    #[inline]
    fn from(r: RangeFrom<T>) -> Self {
        legacy::RangeFrom { start: r.start }
    }
}

impl<T> From<legacy::RangeFrom<T>> for RangeFrom<T> {
    #[inline]
    fn from(r: legacy::RangeFrom<T>) -> Self {
        RangeFrom { start: r.start }
    }
}

impl<T> From<RangeToInclusive<T>> for legacy::RangeToInclusive<T> {
    #[inline]
    fn from(r: RangeToInclusive<T>) -> Self {
        legacy::RangeToInclusive { end: r.last }
    }
}

impl<T> From<legacy::RangeToInclusive<T>> for RangeToInclusive<T> {
    #[inline]
    fn from(r: legacy::RangeToInclusive<T>) -> Self {
        RangeToInclusive { last: r.end }
    }
}

impl<T> From<RangeInclusive<T>> for legacy::RangeInclusive<T> {
    #[inline]
    fn from(r: RangeInclusive<T>) -> Self {
        legacy::RangeInclusive::new(r.start, r.last)
    }
}

impl<T> From<legacy::RangeInclusive<T>> for RangeInclusive<T> {
    #[inline]
    fn from(r: legacy::RangeInclusive<T>) -> Self {
        assert!(!r.exhausted, "attempted to convert from an exhausted `legacy::RangeInclusive` (unspecified behavior)");
        let (start, last) = r.into_inner();
        RangeInclusive { start, last }
    }
}

macro_rules! index_by_legacy {
    ($($range:ident)*) => {$(
        impl<T> SliceIndex<[T]> for $range<usize> {
            type Output = [T];
            index_by_legacy! { @methods [T], $range }
        }

        impl SliceIndex<str> for $range<usize> {
            type Output = str;
            index_by_legacy! { @methods str, $range }
        }
    )*};
    (@methods $seq:ty, $range:ident) => {
        #[inline]
        fn get(self, slice: &$seq) -> Option<&$seq> {
            legacy::$range::from(self).get(slice)
        }
        #[inline]
        fn get_mut(self, slice: &mut $seq) -> Option<&mut $seq> {
            legacy::$range::from(self).get_mut(slice)
        }
        #[inline]
        unsafe fn get_unchecked(self, slice: *const $seq) -> *const $seq {
            legacy::$range::from(self).get_unchecked(slice)
        }
        #[inline]
        unsafe fn get_unchecked_mut(self, slice: *mut $seq) -> *mut $seq {
            legacy::$range::from(self).get_unchecked_mut(slice)
        }
        #[inline]
        #[cfg_attr(silk_rustc, track_caller)]
        fn index(self, slice: &$seq) -> &$seq {
            legacy::$range::from(self).index(slice)
        }
        #[inline]
        #[cfg_attr(silk_rustc, track_caller)]
        fn index_mut(self, slice: &mut $seq) -> &mut $seq {
            legacy::$range::from(self).index_mut(slice)
        }
    };
}

index_by_legacy! { Range RangeInclusive RangeFrom RangeToInclusive }

/// The iterator of [`Range`].
#[derive(Debug, Clone)]
pub struct RangeIter<A>(legacy::Range<A>);

/// The iterator of [`RangeInclusive`].
#[derive(Debug, Clone)]
pub struct RangeInclusiveIter<A>(legacy::RangeInclusive<A>);

/// The iterator of [`RangeFrom`].
#[derive(Debug, Clone)]
pub struct RangeFromIter<A> {
    start: A,
    /// `start` was given out, and it is the last value of its type.
    exhausted: bool,
}

impl<A: Step> IntoIterator for Range<A> {
    type Item = A;
    type IntoIter = RangeIter<A>;

    #[inline]
    fn into_iter(self) -> RangeIter<A> {
        RangeIter(self.into())
    }
}

impl<A: Step> IntoIterator for RangeInclusive<A> {
    type Item = A;
    type IntoIter = RangeInclusiveIter<A>;

    #[inline]
    fn into_iter(self) -> RangeInclusiveIter<A> {
        RangeInclusiveIter(self.into())
    }
}

impl<A: Step> IntoIterator for RangeFrom<A> {
    type Item = A;
    type IntoIter = RangeFromIter<A>;

    #[inline]
    fn into_iter(self) -> RangeFromIter<A> {
        RangeFromIter { start: self.start, exhausted: false }
    }
}

macro_rules! iterate_by_legacy {
    ($($iter:ident)*) => {$(
        impl<A: Step> Iterator for $iter<A> {
            type Item = A;

            #[inline]
            fn next(&mut self) -> Option<A> {
                self.0.next()
            }

            #[inline]
            fn size_hint(&self) -> (usize, Option<usize>) {
                self.0.size_hint()
            }

            #[inline]
            fn nth(&mut self, n: usize) -> Option<A> {
                self.0.nth(n)
            }
        }

        impl<A: Step> DoubleEndedIterator for $iter<A> {
            #[inline]
            fn next_back(&mut self) -> Option<A> {
                self.0.next_back()
            }

            #[inline]
            fn nth_back(&mut self, n: usize) -> Option<A> {
                self.0.nth_back(n)
            }
        }

        impl<A: Step> FusedIterator for $iter<A> {}
    )*};
}

iterate_by_legacy! { RangeIter RangeInclusiveIter }

macro_rules! exact_size {
    ($($iter:ident: $($t:ty)*;)*) => {$($(
        impl ExactSizeIterator for $iter<$t> {}
    )*)*};
}

exact_size! {
    RangeIter: u8 i8 u16 i16 usize isize;
    RangeInclusiveIter: u8 i8;
}

impl<A: Step> Iterator for RangeFromIter<A> {
    type Item = A;

    #[inline]
    #[cfg_attr(silk_rustc, rustc_inherit_overflow_checks)]
    fn next(&mut self) -> Option<A> {
        if self.exhausted {
            self.start = A::forward(self.start.clone(), 1);
            self.exhausted = false;
        }
        let value = self.start.clone();
        if !crate::intrinsics::overflow_checks() {
            self.start = A::forward(value.clone(), 1);
            return Some(value);
        }
        match A::forward_checked(value.clone(), 1) {
            Some(next) => self.start = next,
            None => self.exhausted = true,
        }
        Some(value)
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        (usize::MAX, None)
    }

    #[inline]
    #[cfg_attr(silk_rustc, rustc_inherit_overflow_checks)]
    fn nth(&mut self, n: usize) -> Option<A> {
        if n > 0 {
            let skipped = if self.exhausted { n + 1 } else { n };
            self.start = A::forward(self.start.clone(), skipped);
            self.exhausted = false;
        }
        self.next()
    }
}

impl<A: Step> FusedIterator for RangeFromIter<A> {}
