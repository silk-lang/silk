//! Slice manipulation utilities, iterators, indexing, and `[T]` methods.

pub mod sort;

use crate::clone::Clone;
use crate::cmp::{Eq, Ord, Ordering, PartialEq, PartialOrd};
use crate::fmt;
use crate::intrinsics;
use crate::iter::{DoubleEndedIterator, ExactSizeIterator, FusedIterator, IntoIterator, Iterator};
use crate::marker::{Copy, PhantomData};
use crate::mem;
use crate::ops::{
    Bound, FnMut, Index, IndexMut, Range, RangeBounds, RangeFrom, RangeFull, RangeInclusive,
    RangeTo, RangeToInclusive,
};
use crate::option::Option::{self, None, Some};
use crate::ptr::{self, NonNull};
use crate::result::Result::{self, Err, Ok};

/// Forms a slice from a pointer and a length.
#[inline(always)]
pub const unsafe fn from_raw_parts<'a, T>(data: *const T, len: usize) -> &'a [T] {
    &*ptr::slice_from_raw_parts(data, len)
}

/// Forms a mutable slice from a mutable pointer and a length.
#[inline(always)]
pub unsafe fn from_raw_parts_mut<'a, T>(data: *mut T, len: usize) -> &'a mut [T] {
    &mut *ptr::slice_from_raw_parts_mut(data, len)
}

#[cold]
#[inline(never)]
#[cfg_attr(silk_rustc, track_caller)]
fn panic_two(a: &'static str, x: usize, b: &'static str, y: usize, c: &'static str) -> ! {
    let args = [
        fmt::ArgumentV1::new(&x, fmt::Display::fmt),
        fmt::ArgumentV1::new(&y, fmt::Display::fmt),
    ];
    let pieces = [a, b, c];
    crate::panicking::panic_fmt(fmt::Arguments::new_v1(&pieces, &args))
}

/// Panics for a slice range that does not fit `len`, with rustc's library text.
#[cold]
#[inline(never)]
#[cfg_attr(silk_rustc, track_caller)]
pub(crate) fn slice_index_fail(start: usize, end: usize, len: usize) -> ! {
    if start > len {
        panic_two("range start index ", start, " out of range for slice of length ", len, "")
    }
    if end > len {
        panic_two("range end index ", end, " out of range for slice of length ", len, "")
    }
    if start > end {
        panic_two("slice index starts at ", start, " but ends at ", end, "")
    }
    // Only an inclusive range whose end equals `len` gets here.
    panic_two("range end index ", end, " out of range for slice of length ", len, "")
}

/// Converts `range` to a `Range` within `..bounds.end`, panicking like rustc's `slice::range`.
#[cfg_attr(silk_rustc, track_caller)]
pub(crate) fn slice_range<R: RangeBounds<usize>>(range: R, bounds: RangeTo<usize>) -> Range<usize> {
    let len = bounds.end;
    let end = match range.end_bound() {
        Bound::Included(&e) => {
            if e >= len {
                slice_index_fail(0, e, len)
            }
            e + 1
        }
        Bound::Excluded(&e) => e,
        Bound::Unbounded => len,
    };
    let start = match range.start_bound() {
        Bound::Included(&s) => s,
        Bound::Excluded(&s) => {
            if s >= end {
                slice_index_fail(s, end, len)
            }
            s + 1
        }
        Bound::Unbounded => 0,
    };
    if start > end || end > len {
        slice_index_fail(start, end, len)
    }
    start..end
}

/// Converts a reference to `T` into a slice of length 1 (without copying).
#[inline(always)]
pub const fn from_ref<T>(s: &T) -> &[T] {
    unsafe { from_raw_parts(s as *const T, 1) }
}

/// Converts a mutable reference to `T` into a mutable slice of length 1 (without copying).
#[inline(always)]
pub fn from_mut<T>(s: &mut T) -> &mut [T] {
    unsafe { from_raw_parts_mut(s as *mut T, 1) }
}

#[inline]
pub(crate) fn bytes_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

#[inline]
pub(crate) fn bytes_cmp(a: &[u8], b: &[u8]) -> Ordering {
    let min_len = if a.len() < b.len() { a.len() } else { b.len() };
    let mut i = 0;
    while i < min_len {
        if a[i] < b[i] {
            return Ordering::Less;
        }
        if a[i] > b[i] {
            return Ordering::Greater;
        }
        i += 1;
    }
    if a.len() < b.len() {
        Ordering::Less
    } else if a.len() > b.len() {
        Ordering::Greater
    } else {
        Ordering::Equal
    }
}

/// A helper trait used for indexing operations (`SliceIndex`).
pub trait SliceIndex<T: ?Sized> {
    type Output: ?Sized;

    fn get(self, slice: &T) -> Option<&Self::Output>;
    fn get_mut(self, slice: &mut T) -> Option<&mut Self::Output>;
    unsafe fn get_unchecked(self, slice: *const T) -> *const Self::Output;
    unsafe fn get_unchecked_mut(self, slice: *mut T) -> *mut Self::Output;
    #[cfg_attr(silk_rustc, track_caller)]
    fn index(self, slice: &T) -> &Self::Output;
    #[cfg_attr(silk_rustc, track_caller)]
    fn index_mut(self, slice: &mut T) -> &mut Self::Output;
}

impl<T> SliceIndex<[T]> for usize {
    type Output = T;

    #[inline]
    fn get(self, slice: &[T]) -> Option<&T> {
        if self < slice.len() {
            Some(unsafe { &*self.get_unchecked(slice) })
        } else {
            None
        }
    }

    #[inline]
    fn get_mut(self, slice: &mut [T]) -> Option<&mut T> {
        if self < slice.len() {
            Some(unsafe { &mut *self.get_unchecked_mut(slice) })
        } else {
            None
        }
    }

    #[inline(always)]
    unsafe fn get_unchecked(self, slice: *const [T]) -> *const T {
        (slice as *const T).add(self)
    }

    #[inline(always)]
    unsafe fn get_unchecked_mut(self, slice: *mut [T]) -> *mut T {
        (slice as *mut T).add(self)
    }

    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    fn index(self, slice: &[T]) -> &T {
        if self >= slice.len() {
            crate::panicking::panic_bounds_check(self, slice.len());
        }
        unsafe { &*self.get_unchecked(slice) }
    }

    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    fn index_mut(self, slice: &mut [T]) -> &mut T {
        if self >= slice.len() {
            crate::panicking::panic_bounds_check(self, slice.len());
        }
        unsafe { &mut *self.get_unchecked_mut(slice) }
    }
}

impl<T> SliceIndex<[T]> for Range<usize> {
    type Output = [T];

    #[inline]
    fn get(self, slice: &[T]) -> Option<&[T]> {
        if self.start > self.end || self.end > slice.len() {
            None
        } else {
            Some(unsafe { &*self.get_unchecked(slice) })
        }
    }

    #[inline]
    fn get_mut(self, slice: &mut [T]) -> Option<&mut [T]> {
        if self.start > self.end || self.end > slice.len() {
            None
        } else {
            Some(unsafe { &mut *self.get_unchecked_mut(slice) })
        }
    }

    #[inline]
    unsafe fn get_unchecked(self, slice: *const [T]) -> *const [T] {
        ptr::slice_from_raw_parts((slice as *const T).add(self.start), self.end - self.start)
    }

    #[inline]
    unsafe fn get_unchecked_mut(self, slice: *mut [T]) -> *mut [T] {
        ptr::slice_from_raw_parts_mut((slice as *mut T).add(self.start), self.end - self.start)
    }

    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    fn index(self, slice: &[T]) -> &[T] {
        if self.start > self.end || self.end > slice.len() {
            slice_index_fail(self.start, self.end, slice.len())
        }
        unsafe { &*self.get_unchecked(slice) }
    }

    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    fn index_mut(self, slice: &mut [T]) -> &mut [T] {
        if self.start > self.end || self.end > slice.len() {
            slice_index_fail(self.start, self.end, slice.len())
        }
        unsafe { &mut *self.get_unchecked_mut(slice) }
    }
}

impl<T> SliceIndex<[T]> for RangeTo<usize> {
    type Output = [T];
    #[inline]
    fn get(self, slice: &[T]) -> Option<&[T]> {
        (0..self.end).get(slice)
    }
    #[inline]
    fn get_mut(self, slice: &mut [T]) -> Option<&mut [T]> {
        (0..self.end).get_mut(slice)
    }
    #[inline]
    unsafe fn get_unchecked(self, slice: *const [T]) -> *const [T] {
        (0..self.end).get_unchecked(slice)
    }
    #[inline]
    unsafe fn get_unchecked_mut(self, slice: *mut [T]) -> *mut [T] {
        (0..self.end).get_unchecked_mut(slice)
    }
    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    fn index(self, slice: &[T]) -> &[T] {
        (0..self.end).index(slice)
    }
    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    fn index_mut(self, slice: &mut [T]) -> &mut [T] {
        (0..self.end).index_mut(slice)
    }
}

impl<T> SliceIndex<[T]> for RangeFrom<usize> {
    type Output = [T];
    #[inline]
    fn get(self, slice: &[T]) -> Option<&[T]> {
        (self.start..slice.len()).get(slice)
    }
    #[inline]
    fn get_mut(self, slice: &mut [T]) -> Option<&mut [T]> {
        (self.start..slice.len()).get_mut(slice)
    }
    #[inline]
    unsafe fn get_unchecked(self, slice: *const [T]) -> *const [T] {
        let len = (&*slice).len();
        (self.start..len).get_unchecked(slice)
    }
    #[inline]
    unsafe fn get_unchecked_mut(self, slice: *mut [T]) -> *mut [T] {
        let len = (&*slice).len();
        (self.start..len).get_unchecked_mut(slice)
    }
    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    fn index(self, slice: &[T]) -> &[T] {
        (self.start..slice.len()).index(slice)
    }
    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    fn index_mut(self, slice: &mut [T]) -> &mut [T] {
        (self.start..slice.len()).index_mut(slice)
    }
}

impl<T> SliceIndex<[T]> for RangeFull {
    type Output = [T];
    #[inline]
    fn get(self, slice: &[T]) -> Option<&[T]> {
        Some(slice)
    }
    #[inline]
    fn get_mut(self, slice: &mut [T]) -> Option<&mut [T]> {
        Some(slice)
    }
    #[inline]
    unsafe fn get_unchecked(self, slice: *const [T]) -> *const [T] {
        slice
    }
    #[inline]
    unsafe fn get_unchecked_mut(self, slice: *mut [T]) -> *mut [T] {
        slice
    }
    #[inline]
    fn index(self, slice: &[T]) -> &[T] {
        slice
    }
    #[inline]
    fn index_mut(self, slice: &mut [T]) -> &mut [T] {
        slice
    }
}

impl<T> SliceIndex<[T]> for RangeInclusive<usize> {
    type Output = [T];
    #[inline]
    fn get(self, slice: &[T]) -> Option<&[T]> {
        if *self.end() == usize::MAX {
            return None;
        }
        let end = *self.end() + 1;
        if *self.start() > end || end > slice.len() {
            None
        } else {
            Some(unsafe { from_raw_parts(slice.as_ptr().add(*self.start()), end - *self.start()) })
        }
    }
    #[inline]
    fn get_mut(self, slice: &mut [T]) -> Option<&mut [T]> {
        if *self.end() == usize::MAX {
            return None;
        }
        let end = *self.end() + 1;
        if *self.start() > end || end > slice.len() {
            None
        } else {
            Some(unsafe {
                from_raw_parts_mut(slice.as_mut_ptr().add(*self.start()), end - *self.start())
            })
        }
    }
    #[inline]
    unsafe fn get_unchecked(self, slice: *const [T]) -> *const [T] {
        (*self.start()..(*self.end() + 1)).get_unchecked(slice)
    }
    #[inline]
    unsafe fn get_unchecked_mut(self, slice: *mut [T]) -> *mut [T] {
        (*self.start()..(*self.end() + 1)).get_unchecked_mut(slice)
    }
    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    fn index(self, slice: &[T]) -> &[T] {
        let (start, end, len) = (*self.start(), *self.end(), slice.len());
        if end >= len {
            slice_index_fail(start, end, len)
        }
        // An exhausted range is empty at `end + 1`.
        let start = if start <= end && self.is_empty() { end + 1 } else { start };
        (start..end + 1).index(slice)
    }
    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    fn index_mut(self, slice: &mut [T]) -> &mut [T] {
        let (start, end, len) = (*self.start(), *self.end(), slice.len());
        if end >= len {
            slice_index_fail(start, end, len)
        }
        // An exhausted range is empty at `end + 1`.
        let start = if start <= end && self.is_empty() { end + 1 } else { start };
        (start..end + 1).index_mut(slice)
    }
}

impl<T> SliceIndex<[T]> for RangeToInclusive<usize> {
    type Output = [T];
    #[inline]
    fn get(self, slice: &[T]) -> Option<&[T]> {
        (0..=self.end).get(slice)
    }
    #[inline]
    fn get_mut(self, slice: &mut [T]) -> Option<&mut [T]> {
        (0..=self.end).get_mut(slice)
    }
    #[inline]
    unsafe fn get_unchecked(self, slice: *const [T]) -> *const [T] {
        (0..=self.end).get_unchecked(slice)
    }
    #[inline]
    unsafe fn get_unchecked_mut(self, slice: *mut [T]) -> *mut [T] {
        (0..=self.end).get_unchecked_mut(slice)
    }
    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    fn index(self, slice: &[T]) -> &[T] {
        (0..=self.end).index(slice)
    }
    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    fn index_mut(self, slice: &mut [T]) -> &mut [T] {
        (0..=self.end).index_mut(slice)
    }
}

/// The range of `len` items that a pair of bounds is.
fn bounds_range((start, end): (Bound<usize>, Bound<usize>), len: usize) -> Option<Range<usize>> {
    let start = match start {
        Bound::Included(i) => i,
        Bound::Excluded(i) => i.checked_add(1)?,
        Bound::Unbounded => 0,
    };
    let end = match end {
        Bound::Included(i) => i.checked_add(1)?,
        Bound::Excluded(i) => i,
        Bound::Unbounded => len,
    };
    Some(start..end)
}

impl<T> SliceIndex<[T]> for (Bound<usize>, Bound<usize>) {
    type Output = [T];
    #[inline]
    fn get(self, slice: &[T]) -> Option<&[T]> {
        bounds_range(self, slice.len())?.get(slice)
    }
    #[inline]
    fn get_mut(self, slice: &mut [T]) -> Option<&mut [T]> {
        bounds_range(self, slice.len())?.get_mut(slice)
    }
    #[inline]
    unsafe fn get_unchecked(self, slice: *const [T]) -> *const [T] {
        bounds_range(self, slice.len()).unwrap_unchecked().get_unchecked(slice)
    }
    #[inline]
    unsafe fn get_unchecked_mut(self, slice: *mut [T]) -> *mut [T] {
        bounds_range(self, slice.len()).unwrap_unchecked().get_unchecked_mut(slice)
    }
    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    fn index(self, slice: &[T]) -> &[T] {
        match bounds_range(self, slice.len()) {
            Some(r) => r.index(slice),
            None => slice_index_fail(usize::MAX, usize::MAX, slice.len()),
        }
    }
    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    fn index_mut(self, slice: &mut [T]) -> &mut [T] {
        match bounds_range(self, slice.len()) {
            Some(r) => r.index_mut(slice),
            None => slice_index_fail(usize::MAX, usize::MAX, slice.len()),
        }
    }
}

#[cfg(silk_rustc)]
impl<T, I: SliceIndex<[T]>> Index<I> for [T] {
    type Output = I::Output;
    #[inline]
    fn index(&self, index: I) -> &I::Output {
        index.index(self)
    }
}

#[cfg(silk_rustc)]
impl<T, I: SliceIndex<[T]>> IndexMut<I> for [T] {
    #[inline]
    fn index_mut(&mut self, index: I) -> &mut I::Output {
        index.index_mut(self)
    }
}

// --- Slice Iterators ---

pub struct Iter<'a, T: 'a> {
    ptr: NonNull<T>,
    end: *const T, // if T is ZST, `end` stores `ptr as usize + len`
    _marker: PhantomData<&'a T>,
}

unsafe impl<T: Sync> Sync for Iter<'_, T> {}
unsafe impl<T: Sync> Send for Iter<'_, T> {}

impl<'a, T> Iter<'a, T> {
    #[inline]
    pub(crate) fn new(slice: &'a [T]) -> Self {
        let ptr = unsafe { NonNull::new_unchecked(slice.as_ptr() as *mut T) };
        let end = if mem::size_of::<T>() == 0 {
            ((slice.as_ptr() as usize).wrapping_add(slice.len())) as *const T
        } else {
            unsafe { slice.as_ptr().add(slice.len()) }
        };
        Iter {
            ptr,
            end,
            _marker: PhantomData,
        }
    }

    #[inline]
    pub fn as_slice(&self) -> &'a [T] {
        let len = self.len();
        unsafe { from_raw_parts(self.ptr.as_ptr(), len) }
    }
}

impl<T> Clone for Iter<'_, T> {
    #[inline]
    fn clone(&self) -> Self {
        Iter {
            ptr: self.ptr,
            end: self.end,
            _marker: PhantomData,
        }
    }
}

impl<'a, T> Iterator for Iter<'a, T> {
    type Item = &'a T;

    #[inline]
    fn next(&mut self) -> Option<&'a T> {
        if self.ptr.as_ptr() as *const T == self.end {
            None
        } else if mem::size_of::<T>() == 0 {
            self.end = ((self.end as usize).wrapping_sub(1)) as *const T;
            Some(unsafe { &*self.ptr.as_ptr() })
        } else {
            let old = self.ptr;
            self.ptr = unsafe { old.add(1) };
            Some(unsafe { &*old.as_ptr() })
        }
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let len = if mem::size_of::<T>() == 0 {
            (self.end as usize).wrapping_sub(self.ptr.as_ptr() as usize)
        } else {
            ((self.end as usize) - (self.ptr.as_ptr() as usize)) / mem::size_of::<T>()
        };
        (len, Some(len))
    }
}

impl<'a, T> DoubleEndedIterator for Iter<'a, T> {
    #[inline]
    fn next_back(&mut self) -> Option<&'a T> {
        if self.ptr.as_ptr() as *const T == self.end {
            None
        } else if mem::size_of::<T>() == 0 {
            self.end = ((self.end as usize).wrapping_sub(1)) as *const T;
            Some(unsafe { &*self.ptr.as_ptr() })
        } else {
            self.end = unsafe { self.end.sub(1) };
            Some(unsafe { &*self.end })
        }
    }
}

impl<T> ExactSizeIterator for Iter<'_, T> {}
impl<T> FusedIterator for Iter<'_, T> {}

impl<T: fmt::Debug> fmt::Debug for Iter<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Iter").field(&self.as_slice()).finish()
    }
}

pub struct IterMut<'a, T: 'a> {
    ptr: NonNull<T>,
    end: *mut T,
    _marker: PhantomData<&'a mut T>,
}

unsafe impl<T: Sync> Sync for IterMut<'_, T> {}
unsafe impl<T: Send> Send for IterMut<'_, T> {}

impl<'a, T> IterMut<'a, T> {
    #[inline]
    pub(crate) fn new(slice: &'a mut [T]) -> Self {
        let ptr = unsafe { NonNull::new_unchecked(slice.as_mut_ptr()) };
        let end = if mem::size_of::<T>() == 0 {
            ((slice.as_mut_ptr() as usize).wrapping_add(slice.len())) as *mut T
        } else {
            unsafe { slice.as_mut_ptr().add(slice.len()) }
        };
        IterMut {
            ptr,
            end,
            _marker: PhantomData,
        }
    }

    #[inline]
    pub fn into_slice(self) -> &'a mut [T] {
        let len = self.len();
        unsafe { from_raw_parts_mut(self.ptr.as_ptr(), len) }
    }

    #[inline]
    pub fn as_slice(&self) -> &[T] {
        unsafe { from_raw_parts(self.ptr.as_ptr(), self.len()) }
    }
}

impl<'a, T> Iterator for IterMut<'a, T> {
    type Item = &'a mut T;

    #[inline]
    fn next(&mut self) -> Option<&'a mut T> {
        if self.ptr.as_ptr() == self.end {
            None
        } else if mem::size_of::<T>() == 0 {
            self.end = ((self.end as usize).wrapping_sub(1)) as *mut T;
            Some(unsafe { &mut *self.ptr.as_ptr() })
        } else {
            let old = self.ptr;
            self.ptr = unsafe { old.add(1) };
            Some(unsafe { &mut *old.as_ptr() })
        }
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let len = if mem::size_of::<T>() == 0 {
            (self.end as usize).wrapping_sub(self.ptr.as_ptr() as usize)
        } else {
            ((self.end as usize) - (self.ptr.as_ptr() as usize)) / mem::size_of::<T>()
        };
        (len, Some(len))
    }
}

impl<'a, T> DoubleEndedIterator for IterMut<'a, T> {
    #[inline]
    fn next_back(&mut self) -> Option<&'a mut T> {
        if self.ptr.as_ptr() == self.end {
            None
        } else if mem::size_of::<T>() == 0 {
            self.end = ((self.end as usize).wrapping_sub(1)) as *mut T;
            Some(unsafe { &mut *self.ptr.as_ptr() })
        } else {
            self.end = unsafe { self.end.sub(1) };
            Some(unsafe { &mut *self.end })
        }
    }
}

impl<T> ExactSizeIterator for IterMut<'_, T> {}
impl<T> FusedIterator for IterMut<'_, T> {}

impl<'a, T> IntoIterator for &'a [T] {
    type Item = &'a T;
    type IntoIter = Iter<'a, T>;
    #[inline]
    fn into_iter(self) -> Iter<'a, T> {
        Iter::new(self)
    }
}

impl<'a, T> IntoIterator for &'a mut [T] {
    type Item = &'a mut T;
    type IntoIter = IterMut<'a, T>;
    #[inline]
    fn into_iter(self) -> IterMut<'a, T> {
        IterMut::new(self)
    }
}

// --- Windows, Chunks, ChunksExact, RChunks, Split ---

pub struct Windows<'a, T: 'a> {
    v: &'a [T],
    size: usize,
}

impl<T> Clone for Windows<'_, T> {
    #[inline]
    fn clone(&self) -> Self {
        Windows {
            v: self.v,
            size: self.size,
        }
    }
}

impl<'a, T> Iterator for Windows<'a, T> {
    type Item = &'a [T];
    #[inline]
    fn next(&mut self) -> Option<&'a [T]> {
        if self.size > self.v.len() {
            None
        } else {
            let ret = &self.v[..self.size];
            self.v = &self.v[1..];
            Some(ret)
        }
    }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        if self.size > self.v.len() {
            (0, Some(0))
        } else {
            let n = self.v.len() - self.size + 1;
            (n, Some(n))
        }
    }
}

impl<'a, T> DoubleEndedIterator for Windows<'a, T> {
    #[inline]
    fn next_back(&mut self) -> Option<&'a [T]> {
        if self.size > self.v.len() {
            None
        } else {
            let ret = &self.v[self.v.len() - self.size..];
            self.v = &self.v[..self.v.len() - 1];
            Some(ret)
        }
    }
}
impl<T> ExactSizeIterator for Windows<'_, T> {}
impl<T> FusedIterator for Windows<'_, T> {}

pub struct Chunks<'a, T: 'a> {
    v: &'a [T],
    chunk_size: usize,
}

impl<T> Clone for Chunks<'_, T> {
    #[inline]
    fn clone(&self) -> Self {
        Chunks {
            v: self.v,
            chunk_size: self.chunk_size,
        }
    }
}

impl<'a, T> Iterator for Chunks<'a, T> {
    type Item = &'a [T];
    #[inline]
    fn next(&mut self) -> Option<&'a [T]> {
        if self.v.is_empty() {
            None
        } else {
            let n = crate::cmp::min(self.v.len(), self.chunk_size);
            let (fst, snd) = self.v.split_at(n);
            self.v = snd;
            Some(fst)
        }
    }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        if self.v.is_empty() {
            (0, Some(0))
        } else {
            let n = (self.v.len() - 1) / self.chunk_size + 1;
            (n, Some(n))
        }
    }
}

impl<'a, T> DoubleEndedIterator for Chunks<'a, T> {
    #[inline]
    fn next_back(&mut self) -> Option<&'a [T]> {
        if self.v.is_empty() {
            None
        } else {
            let rem = self.v.len() % self.chunk_size;
            let len = if rem == 0 { self.chunk_size } else { rem };
            let (fst, snd) = self.v.split_at(self.v.len() - len);
            self.v = fst;
            Some(snd)
        }
    }
}
impl<T> ExactSizeIterator for Chunks<'_, T> {}
impl<T> FusedIterator for Chunks<'_, T> {}

pub struct ChunksMut<'a, T: 'a> {
    v: &'a mut [T],
    chunk_size: usize,
}

impl<'a, T> Iterator for ChunksMut<'a, T> {
    type Item = &'a mut [T];
    #[inline]
    fn next(&mut self) -> Option<&'a mut [T]> {
        if self.v.is_empty() {
            None
        } else {
            let sz = crate::cmp::min(self.v.len(), self.chunk_size);
            let tmp = mem::replace(&mut self.v, &mut []);
            let (head, tail) = tmp.split_at_mut(sz);
            self.v = tail;
            Some(head)
        }
    }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        if self.v.is_empty() {
            (0, Some(0))
        } else {
            let n = (self.v.len() - 1) / self.chunk_size + 1;
            (n, Some(n))
        }
    }
}

impl<'a, T> DoubleEndedIterator for ChunksMut<'a, T> {
    #[inline]
    fn next_back(&mut self) -> Option<&'a mut [T]> {
        if self.v.is_empty() {
            None
        } else {
            let rem = self.v.len() % self.chunk_size;
            let len = if rem == 0 { self.chunk_size } else { rem };
            let tmp = mem::replace(&mut self.v, &mut []);
            let at = tmp.len() - len;
            let (head, tail) = tmp.split_at_mut(at);
            self.v = head;
            Some(tail)
        }
    }
}
impl<T> ExactSizeIterator for ChunksMut<'_, T> {}
impl<T> FusedIterator for ChunksMut<'_, T> {}

pub struct ChunksExact<'a, T: 'a> {
    v: &'a [T],
    rem: &'a [T],
    chunk_size: usize,
}

impl<'a, T> ChunksExact<'a, T> {
    #[inline]
    pub fn remainder(&self) -> &'a [T] {
        self.rem
    }
}

impl<T> Clone for ChunksExact<'_, T> {
    #[inline]
    fn clone(&self) -> Self {
        ChunksExact {
            v: self.v,
            rem: self.rem,
            chunk_size: self.chunk_size,
        }
    }
}

impl<'a, T> Iterator for ChunksExact<'a, T> {
    type Item = &'a [T];
    #[inline]
    fn next(&mut self) -> Option<&'a [T]> {
        if self.v.len() < self.chunk_size {
            None
        } else {
            let (fst, snd) = self.v.split_at(self.chunk_size);
            self.v = snd;
            Some(fst)
        }
    }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let n = self.v.len() / self.chunk_size;
        (n, Some(n))
    }
}

impl<'a, T> DoubleEndedIterator for ChunksExact<'a, T> {
    #[inline]
    fn next_back(&mut self) -> Option<&'a [T]> {
        if self.v.len() < self.chunk_size {
            None
        } else {
            let (fst, snd) = self.v.split_at(self.v.len() - self.chunk_size);
            self.v = fst;
            Some(snd)
        }
    }
}
impl<T> ExactSizeIterator for ChunksExact<'_, T> {}
impl<T> FusedIterator for ChunksExact<'_, T> {}

pub struct ChunksExactMut<'a, T: 'a> {
    v: &'a mut [T],
    rem: &'a mut [T],
    chunk_size: usize,
}

impl<'a, T> ChunksExactMut<'a, T> {
    #[inline]
    pub fn into_remainder(self) -> &'a mut [T] {
        self.rem
    }
}

impl<'a, T> Iterator for ChunksExactMut<'a, T> {
    type Item = &'a mut [T];
    #[inline]
    fn next(&mut self) -> Option<&'a mut [T]> {
        if self.v.len() < self.chunk_size {
            None
        } else {
            let tmp = mem::replace(&mut self.v, &mut []);
            let (head, tail) = tmp.split_at_mut(self.chunk_size);
            self.v = tail;
            Some(head)
        }
    }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let n = self.v.len() / self.chunk_size;
        (n, Some(n))
    }
}

impl<'a, T> DoubleEndedIterator for ChunksExactMut<'a, T> {
    #[inline]
    fn next_back(&mut self) -> Option<&'a mut [T]> {
        if self.v.len() < self.chunk_size {
            None
        } else {
            let tmp = mem::replace(&mut self.v, &mut []);
            let at = tmp.len() - self.chunk_size;
            let (head, tail) = tmp.split_at_mut(at);
            self.v = head;
            Some(tail)
        }
    }
}
impl<T> ExactSizeIterator for ChunksExactMut<'_, T> {}
impl<T> FusedIterator for ChunksExactMut<'_, T> {}

pub struct RChunks<'a, T: 'a> {
    v: &'a [T],
    chunk_size: usize,
}

impl<T> Clone for RChunks<'_, T> {
    #[inline]
    fn clone(&self) -> Self {
        RChunks {
            v: self.v,
            chunk_size: self.chunk_size,
        }
    }
}

impl<'a, T> Iterator for RChunks<'a, T> {
    type Item = &'a [T];
    #[inline]
    fn next(&mut self) -> Option<&'a [T]> {
        if self.v.is_empty() {
            None
        } else {
            let n = crate::cmp::min(self.v.len(), self.chunk_size);
            let (fst, snd) = self.v.split_at(self.v.len() - n);
            self.v = fst;
            Some(snd)
        }
    }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        if self.v.is_empty() {
            (0, Some(0))
        } else {
            let n = (self.v.len() - 1) / self.chunk_size + 1;
            (n, Some(n))
        }
    }
}

impl<'a, T> DoubleEndedIterator for RChunks<'a, T> {
    #[inline]
    fn next_back(&mut self) -> Option<&'a [T]> {
        if self.v.is_empty() {
            None
        } else {
            let rem = self.v.len() % self.chunk_size;
            let len = if rem == 0 { self.chunk_size } else { rem };
            let (fst, snd) = self.v.split_at(len);
            self.v = snd;
            Some(fst)
        }
    }
}
impl<T> ExactSizeIterator for RChunks<'_, T> {}
impl<T> FusedIterator for RChunks<'_, T> {}

pub struct RChunksMut<'a, T: 'a> {
    v: &'a mut [T],
    chunk_size: usize,
}

impl<'a, T> Iterator for RChunksMut<'a, T> {
    type Item = &'a mut [T];
    #[inline]
    fn next(&mut self) -> Option<&'a mut [T]> {
        if self.v.is_empty() {
            None
        } else {
            let sz = crate::cmp::min(self.v.len(), self.chunk_size);
            let tmp = mem::replace(&mut self.v, &mut []);
            let at = tmp.len() - sz;
            let (head, tail) = tmp.split_at_mut(at);
            self.v = head;
            Some(tail)
        }
    }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        if self.v.is_empty() {
            (0, Some(0))
        } else {
            let n = (self.v.len() - 1) / self.chunk_size + 1;
            (n, Some(n))
        }
    }
}

impl<'a, T> DoubleEndedIterator for RChunksMut<'a, T> {
    #[inline]
    fn next_back(&mut self) -> Option<&'a mut [T]> {
        if self.v.is_empty() {
            None
        } else {
            let rem = self.v.len() % self.chunk_size;
            let len = if rem == 0 { self.chunk_size } else { rem };
            let tmp = mem::replace(&mut self.v, &mut []);
            let (head, tail) = tmp.split_at_mut(len);
            self.v = tail;
            Some(head)
        }
    }
}
impl<T> ExactSizeIterator for RChunksMut<'_, T> {}
impl<T> FusedIterator for RChunksMut<'_, T> {}

pub struct RChunksExact<'a, T: 'a> {
    v: &'a [T],
    rem: &'a [T],
    chunk_size: usize,
}

impl<'a, T> RChunksExact<'a, T> {
    #[inline]
    pub fn remainder(&self) -> &'a [T] {
        self.rem
    }
}

impl<T> Clone for RChunksExact<'_, T> {
    #[inline]
    fn clone(&self) -> Self {
        RChunksExact {
            v: self.v,
            rem: self.rem,
            chunk_size: self.chunk_size,
        }
    }
}

impl<'a, T> Iterator for RChunksExact<'a, T> {
    type Item = &'a [T];
    #[inline]
    fn next(&mut self) -> Option<&'a [T]> {
        if self.v.len() < self.chunk_size {
            None
        } else {
            let (fst, snd) = self.v.split_at(self.v.len() - self.chunk_size);
            self.v = fst;
            Some(snd)
        }
    }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let n = self.v.len() / self.chunk_size;
        (n, Some(n))
    }
}

impl<'a, T> DoubleEndedIterator for RChunksExact<'a, T> {
    #[inline]
    fn next_back(&mut self) -> Option<&'a [T]> {
        if self.v.len() < self.chunk_size {
            None
        } else {
            let (fst, snd) = self.v.split_at(self.chunk_size);
            self.v = snd;
            Some(fst)
        }
    }
}
impl<T> ExactSizeIterator for RChunksExact<'_, T> {}
impl<T> FusedIterator for RChunksExact<'_, T> {}

pub struct RChunksExactMut<'a, T: 'a> {
    v: &'a mut [T],
    rem: &'a mut [T],
    chunk_size: usize,
}

impl<'a, T> RChunksExactMut<'a, T> {
    #[inline]
    pub fn into_remainder(self) -> &'a mut [T] {
        self.rem
    }
}

impl<'a, T> Iterator for RChunksExactMut<'a, T> {
    type Item = &'a mut [T];
    #[inline]
    fn next(&mut self) -> Option<&'a mut [T]> {
        if self.v.len() < self.chunk_size {
            None
        } else {
            let tmp = mem::replace(&mut self.v, &mut []);
            let at = tmp.len() - self.chunk_size;
            let (head, tail) = tmp.split_at_mut(at);
            self.v = head;
            Some(tail)
        }
    }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let n = self.v.len() / self.chunk_size;
        (n, Some(n))
    }
}

impl<'a, T> DoubleEndedIterator for RChunksExactMut<'a, T> {
    #[inline]
    fn next_back(&mut self) -> Option<&'a mut [T]> {
        if self.v.len() < self.chunk_size {
            None
        } else {
            let tmp = mem::replace(&mut self.v, &mut []);
            let (head, tail) = tmp.split_at_mut(self.chunk_size);
            self.v = tail;
            Some(head)
        }
    }
}
impl<T> ExactSizeIterator for RChunksExactMut<'_, T> {}
impl<T> FusedIterator for RChunksExactMut<'_, T> {}

pub struct Split<'a, T: 'a, P> {
    v: &'a [T],
    pred: P,
    finished: bool,
}

impl<'a, T, P: FnMut(&T) -> bool> Iterator for Split<'a, T, P> {
    type Item = &'a [T];
    #[inline]
    fn next(&mut self) -> Option<&'a [T]> {
        if self.finished {
            return None;
        }
        let mut i = 0;
        while i < self.v.len() {
            if (self.pred)(&self.v[i]) {
                let ret = &self.v[..i];
                self.v = &self.v[i + 1..];
                return Some(ret);
            }
            i += 1;
        }
        self.finished = true;
        Some(self.v)
    }
}

impl<'a, T, P: FnMut(&T) -> bool> DoubleEndedIterator for Split<'a, T, P> {
    #[inline]
    fn next_back(&mut self) -> Option<&'a [T]> {
        if self.finished {
            return None;
        }
        let mut i = self.v.len();
        while i > 0 {
            i -= 1;
            if (self.pred)(&self.v[i]) {
                let ret = &self.v[i + 1..];
                self.v = &self.v[..i];
                return Some(ret);
            }
        }
        self.finished = true;
        Some(self.v)
    }
}
impl<'a, T, P: FnMut(&T) -> bool> FusedIterator for Split<'a, T, P> {}

pub struct SplitMut<'a, T: 'a, P> {
    v: &'a mut [T],
    pred: P,
    finished: bool,
}

impl<'a, T, P: FnMut(&T) -> bool> Iterator for SplitMut<'a, T, P> {
    type Item = &'a mut [T];
    #[inline]
    fn next(&mut self) -> Option<&'a mut [T]> {
        if self.finished {
            return None;
        }
        let mut i = 0;
        while i < self.v.len() {
            if (self.pred)(&self.v[i]) {
                let tmp = mem::replace(&mut self.v, &mut []);
                let (head, rest) = tmp.split_at_mut(i);
                self.v = &mut rest[1..];
                return Some(head);
            }
            i += 1;
        }
        self.finished = true;
        Some(mem::replace(&mut self.v, &mut []))
    }
}

pub struct SplitN<'a, T: 'a, P> {
    inner: Split<'a, T, P>,
    count: usize,
}

impl<'a, T, P: FnMut(&T) -> bool> Iterator for SplitN<'a, T, P> {
    type Item = &'a [T];
    #[inline]
    fn next(&mut self) -> Option<&'a [T]> {
        if self.count == 0 || self.inner.finished {
            return None;
        }
        self.count -= 1;
        if self.count == 0 {
            self.inner.finished = true;
            Some(self.inner.v)
        } else {
            self.inner.next()
        }
    }
}

pub struct RSplit<'a, T: 'a, P> {
    inner: Split<'a, T, P>,
}

impl<'a, T, P: FnMut(&T) -> bool> Iterator for RSplit<'a, T, P> {
    type Item = &'a [T];
    #[inline]
    fn next(&mut self) -> Option<&'a [T]> {
        self.inner.next_back()
    }
}

impl<'a, T, P: FnMut(&T) -> bool> DoubleEndedIterator for RSplit<'a, T, P> {
    #[inline]
    fn next_back(&mut self) -> Option<&'a [T]> {
        self.inner.next()
    }
}
impl<'a, T, P: FnMut(&T) -> bool> FusedIterator for RSplit<'a, T, P> {}

pub struct RSplitN<'a, T: 'a, P> {
    inner: Split<'a, T, P>,
    count: usize,
}

impl<'a, T, P: FnMut(&T) -> bool> Iterator for RSplitN<'a, T, P> {
    type Item = &'a [T];
    #[inline]
    fn next(&mut self) -> Option<&'a [T]> {
        if self.count == 0 || self.inner.finished {
            return None;
        }
        self.count -= 1;
        if self.count == 0 {
            self.inner.finished = true;
            Some(self.inner.v)
        } else {
            self.inner.next_back()
        }
    }
}

// --- Portable Slice Algorithm Functions (delegated to by `[T]` inherent methods under `silk_rustc` and tested directly under `rustc`) ---

#[inline]
pub fn slice_first<T>(s: &[T]) -> Option<&T> {
    if s.is_empty() {
        None
    } else {
        Some(&s[0])
    }
}

#[inline]
pub fn slice_first_mut<T>(s: &mut [T]) -> Option<&mut T> {
    if s.is_empty() {
        None
    } else {
        Some(&mut s[0])
    }
}

#[inline]
pub fn slice_last<T>(s: &[T]) -> Option<&T> {
    if s.is_empty() {
        None
    } else {
        Some(&s[s.len() - 1])
    }
}

#[inline]
pub fn slice_last_mut<T>(s: &mut [T]) -> Option<&mut T> {
    let n = s.len();
    if n == 0 {
        None
    } else {
        Some(&mut s[n - 1])
    }
}

#[inline]
pub fn slice_split_first<T>(s: &[T]) -> Option<(&T, &[T])> {
    if s.is_empty() {
        None
    } else {
        Some((&s[0], &s[1..]))
    }
}

#[inline]
pub fn slice_split_first_mut<T>(s: &mut [T]) -> Option<(&mut T, &mut [T])> {
    if s.is_empty() {
        None
    } else {
        let (h, t) = s.split_at_mut(1);
        Some((&mut h[0], t))
    }
}

#[inline]
pub fn slice_split_last<T>(s: &[T]) -> Option<(&T, &[T])> {
    let n = s.len();
    if n == 0 {
        None
    } else {
        Some((&s[n - 1], &s[..n - 1]))
    }
}

#[inline]
pub fn slice_split_last_mut<T>(s: &mut [T]) -> Option<(&mut T, &mut [T])> {
    let n = s.len();
    if n == 0 {
        None
    } else {
        let (init, last) = s.split_at_mut(n - 1);
        Some((&mut last[0], init))
    }
}

#[inline]
#[cfg_attr(silk_rustc, track_caller)]
pub fn slice_split_at<T>(s: &[T], mid: usize) -> (&[T], &[T]) {
    if mid > s.len() {
        crate::panicking::panic("mid > len");
    }
    unsafe {
        (
            from_raw_parts(s.as_ptr(), mid),
            from_raw_parts(s.as_ptr().add(mid), s.len() - mid),
        )
    }
}

#[inline]
#[cfg_attr(silk_rustc, track_caller)]
pub fn slice_split_at_mut<T>(s: &mut [T], mid: usize) -> (&mut [T], &mut [T]) {
    if mid > s.len() {
        crate::panicking::panic("mid > len");
    }
    let len = s.len();
    let ptr = s.as_mut_ptr();
    unsafe {
        (
            from_raw_parts_mut(ptr, mid),
            from_raw_parts_mut(ptr.add(mid), len - mid),
        )
    }
}

#[inline]
pub fn slice_get<T, I: SliceIndex<[T]>>(s: &[T], idx: I) -> Option<&I::Output> {
    idx.get(s)
}

#[inline]
pub fn slice_get_mut<T, I: SliceIndex<[T]>>(s: &mut [T], idx: I) -> Option<&mut I::Output> {
    idx.get_mut(s)
}

#[inline]
#[cfg_attr(silk_rustc, track_caller)]
pub fn slice_chunks<T>(s: &[T], chunk_size: usize) -> Chunks<'_, T> {
    if chunk_size == 0 {
        crate::panicking::panic("chunk size must be non-zero");
    }
    Chunks { v: s, chunk_size }
}

#[inline]
#[cfg_attr(silk_rustc, track_caller)]
pub fn slice_chunks_mut<T>(s: &mut [T], chunk_size: usize) -> ChunksMut<'_, T> {
    if chunk_size == 0 {
        crate::panicking::panic("chunk size must be non-zero");
    }
    ChunksMut { v: s, chunk_size }
}

#[inline]
#[cfg_attr(silk_rustc, track_caller)]
pub fn slice_chunks_exact<T>(s: &[T], chunk_size: usize) -> ChunksExact<'_, T> {
    if chunk_size == 0 {
        crate::panicking::panic("chunk size must be non-zero");
    }
    let rem_len = s.len() % chunk_size;
    let fst_len = s.len() - rem_len;
    let (v, rem) = s.split_at(fst_len);
    ChunksExact { v, rem, chunk_size }
}

#[inline]
#[cfg_attr(silk_rustc, track_caller)]
pub fn slice_chunks_exact_mut<T>(s: &mut [T], chunk_size: usize) -> ChunksExactMut<'_, T> {
    if chunk_size == 0 {
        crate::panicking::panic("chunk size must be non-zero");
    }
    let rem_len = s.len() % chunk_size;
    let fst_len = s.len() - rem_len;
    let (v, rem) = s.split_at_mut(fst_len);
    ChunksExactMut { v, rem, chunk_size }
}

#[inline]
#[cfg_attr(silk_rustc, track_caller)]
pub fn slice_rchunks<T>(s: &[T], chunk_size: usize) -> RChunks<'_, T> {
    if chunk_size == 0 {
        crate::panicking::panic("chunk size must be non-zero");
    }
    RChunks { v: s, chunk_size }
}

#[inline]
#[cfg_attr(silk_rustc, track_caller)]
pub fn slice_rchunks_mut<T>(s: &mut [T], chunk_size: usize) -> RChunksMut<'_, T> {
    if chunk_size == 0 {
        crate::panicking::panic("chunk size must be non-zero");
    }
    RChunksMut { v: s, chunk_size }
}

#[inline]
#[cfg_attr(silk_rustc, track_caller)]
pub fn slice_rchunks_exact<T>(s: &[T], chunk_size: usize) -> RChunksExact<'_, T> {
    if chunk_size == 0 {
        crate::panicking::panic("chunk size must be non-zero");
    }
    let rem_len = s.len() % chunk_size;
    let (rem, v) = s.split_at(rem_len);
    RChunksExact { v, rem, chunk_size }
}

#[inline]
#[cfg_attr(silk_rustc, track_caller)]
pub fn slice_rchunks_exact_mut<T>(s: &mut [T], chunk_size: usize) -> RChunksExactMut<'_, T> {
    if chunk_size == 0 {
        crate::panicking::panic("chunk size must be non-zero");
    }
    let rem_len = s.len() % chunk_size;
    let (rem, v) = s.split_at_mut(rem_len);
    RChunksExactMut { v, rem, chunk_size }
}

#[inline]
#[cfg_attr(silk_rustc, track_caller)]
pub fn slice_windows<T>(s: &[T], size: usize) -> Windows<'_, T> {
    if size == 0 {
        crate::panicking::panic("window size must be non-zero");
    }
    Windows { v: s, size }
}

#[inline]
pub fn slice_split<T, P: FnMut(&T) -> bool>(s: &[T], pred: P) -> Split<'_, T, P> {
    Split {
        v: s,
        pred,
        finished: false,
    }
}

#[inline]
pub fn slice_rsplit<T, P: FnMut(&T) -> bool>(s: &[T], pred: P) -> RSplit<'_, T, P> {
    RSplit {
        inner: slice_split(s, pred),
    }
}

#[inline]
pub fn slice_rsplitn<T, P: FnMut(&T) -> bool>(s: &[T], n: usize, pred: P) -> RSplitN<'_, T, P> {
    RSplitN {
        inner: slice_split(s, pred),
        count: n,
    }
}

#[inline]
#[cfg_attr(silk_rustc, track_caller)]
pub fn slice_swap_with_slice<T>(s: &mut [T], other: &mut [T]) {
    if s.len() != other.len() {
        panic!("destination and source slices have different lengths");
    }
    let mut i = 0;
    while i < s.len() {
        mem::swap(&mut s[i], &mut other[i]);
        i += 1;
    }
}

#[inline]
pub fn slice_split_mut<T, P: FnMut(&T) -> bool>(s: &mut [T], pred: P) -> SplitMut<'_, T, P> {
    SplitMut {
        v: s,
        pred,
        finished: false,
    }
}

#[inline]
pub fn slice_splitn<T, P: FnMut(&T) -> bool>(s: &[T], n: usize, pred: P) -> SplitN<'_, T, P> {
    SplitN {
        inner: slice_split(s, pred),
        count: n,
    }
}

#[inline]
pub fn slice_iter<T>(s: &[T]) -> Iter<'_, T> {
    Iter::new(s)
}

#[inline]
pub fn slice_iter_mut<T>(s: &mut [T]) -> IterMut<'_, T> {
    IterMut::new(s)
}

#[inline]
pub fn slice_contains<T: PartialEq>(s: &[T], x: &T) -> bool {
    let mut i = 0;
    while i < s.len() {
        if &s[i] == x {
            return true;
        }
        i += 1;
    }
    false
}

#[inline]
pub fn slice_is_sorted_by<'a, T, F: FnMut(&'a T, &'a T) -> bool>(s: &'a [T], mut compare: F) -> bool {
    let mut i = 1;
    while i < s.len() {
        if !compare(&s[i - 1], &s[i]) {
            return false;
        }
        i += 1;
    }
    true
}

#[inline]
pub fn slice_starts_with<T: PartialEq>(s: &[T], needle: &[T]) -> bool {
    let n = needle.len();
    if s.len() < n {
        return false;
    }
    let mut i = 0;
    while i < n {
        if s[i] != needle[i] {
            return false;
        }
        i += 1;
    }
    true
}

#[inline]
pub fn slice_ends_with<T: PartialEq>(s: &[T], needle: &[T]) -> bool {
    let n = needle.len();
    if s.len() < n {
        return false;
    }
    let off = s.len() - n;
    let mut i = 0;
    while i < n {
        if s[off + i] != needle[i] {
            return false;
        }
        i += 1;
    }
    true
}

#[inline]
pub fn slice_binary_search_by<'a, T, F>(s: &'a [T], mut f: F) -> Result<usize, usize>
where
    F: FnMut(&'a T) -> Ordering,
{
    let mut size = s.len();
    let mut left = 0usize;
    let mut right = size;
    while left < right {
        let mid = left + size / 2;
        let cmp = f(&s[mid]);
        match cmp {
            Ordering::Less => left = mid + 1,
            Ordering::Greater => right = mid,
            Ordering::Equal => return Ok(mid),
        }
        size = right - left;
    }
    Err(left)
}

#[inline]
pub fn slice_binary_search<T: Ord>(s: &[T], x: &T) -> Result<usize, usize> {
    slice_binary_search_by(s, |p| p.cmp(x))
}

#[inline]
pub fn slice_binary_search_by_key<'a, T, B: Ord, F>(
    s: &'a [T],
    b: &B,
    mut f: F,
) -> Result<usize, usize>
where
    F: FnMut(&'a T) -> B,
{
    slice_binary_search_by(s, |k| f(k).cmp(b))
}

#[inline]
pub fn slice_partition_point<T, P: FnMut(&T) -> bool>(s: &[T], mut pred: P) -> usize {
    let mut left = 0usize;
    let mut right = s.len();
    while left < right {
        let mid = left + (right - left) / 2;
        if pred(&s[mid]) {
            left = mid + 1;
        } else {
            right = mid;
        }
    }
    left
}

#[inline]
pub fn slice_sort_unstable<T: Ord>(s: &mut [T]) {
    sort::quicksort(s, |a, b| a.lt(b));
}

#[inline]
pub fn slice_sort_unstable_by<T, F: FnMut(&T, &T) -> Ordering>(s: &mut [T], mut compare: F) {
    sort::quicksort(s, |a, b| matches!(compare(a, b), Ordering::Less));
}

#[inline]
pub fn slice_sort_unstable_by_key<T, K: Ord, F: FnMut(&T) -> K>(s: &mut [T], mut f: F) {
    sort::quicksort(s, |a, b| f(a).lt(&f(b)));
}

#[inline]
pub fn slice_reverse<T>(s: &mut [T]) {
    let mut i = 0usize;
    let mut j = s.len();
    while i < j {
        j -= 1;
        if i < j {
            slice_swap(s, i, j);
            i += 1;
        }
    }
}

#[inline]
#[cfg_attr(silk_rustc, track_caller)]
pub fn slice_swap<T>(s: &mut [T], a: usize, b: usize) {
    if a >= s.len() {
        crate::panicking::panic_bounds_check(a, s.len());
    }
    if b >= s.len() {
        crate::panicking::panic_bounds_check(b, s.len());
    }
    if a == b {
        return;
    }
    unsafe {
        let ptr = s.as_mut_ptr();
        ptr::swap_nonoverlapping(ptr.add(a), ptr.add(b), 1);
    }
}

#[inline]
#[cfg_attr(silk_rustc, track_caller)]
pub fn slice_copy_from_slice<T: Copy>(dst: &mut [T], src: &[T]) {
    if dst.len() != src.len() {
        panic_two(
            "copy_from_slice: source slice length (",
            src.len(),
            ") does not match destination slice length (",
            dst.len(),
            ")",
        )
    }
    unsafe {
        ptr::copy_nonoverlapping(src.as_ptr(), dst.as_mut_ptr(), src.len());
    }
}

#[inline]
#[cfg_attr(silk_rustc, track_caller)]
pub fn slice_clone_from_slice<T: Clone>(dst: &mut [T], src: &[T]) {
    if dst.len() != src.len() {
        crate::panicking::panic("destination and source slices have different lengths");
    }
    let mut i = 0;
    while i < dst.len() {
        dst[i].clone_from(&src[i]);
        i += 1;
    }
}

#[inline]
#[cfg_attr(silk_rustc, track_caller)]
pub fn slice_copy_within<T: Copy, R: RangeBounds<usize>>(s: &mut [T], src: R, dest: usize) {
    let len = s.len();
    let Range { start, end } = slice_range(src, ..len);
    let count = end - start;
    if dest > len - count {
        crate::panicking::panic("dest is out of bounds");
    }
    unsafe {
        ptr::copy(s.as_ptr().add(start), s.as_mut_ptr().add(dest), count);
    }
}

#[inline]
pub fn slice_fill<T: Clone>(s: &mut [T], value: T) {
    let len = s.len();
    if len == 0 {
        return;
    }
    let mut i = 0;
    while i + 1 < len {
        s[i].clone_from(&value);
        i += 1;
    }
    s[len - 1] = value;
}

#[inline]
pub fn slice_fill_with<T, F: FnMut() -> T>(s: &mut [T], mut f: F) {
    let mut i = 0;
    while i < s.len() {
        s[i] = f();
        i += 1;
    }
}

#[inline]
pub fn slice_rotate_left<T>(s: &mut [T], mid: usize) {
    let len = s.len();
    if mid > len {
        crate::panicking::panic("assertion failed: mid <= self.len()");
    }
    if mid == 0 || mid == len {
        return;
    }
    slice_reverse(&mut s[..mid]);
    slice_reverse(&mut s[mid..]);
    slice_reverse(s);
}

#[inline]
pub fn slice_rotate_right<T>(s: &mut [T], k: usize) {
    let len = s.len();
    if k > len {
        crate::panicking::panic("assertion failed: k <= self.len()");
    }
    slice_rotate_left(s, len - k);
}

#[inline]
pub unsafe fn slice_align_to<T, U>(s: &[T]) -> (&[T], &[U], &[T]) {
    let u_size = mem::size_of::<U>();
    let u_align = mem::align_of::<U>();
    let t_size = mem::size_of::<T>();
    if u_size == 0 || t_size == 0 {
        return (s, &[], &[]);
    }
    let start_addr = s.as_ptr() as usize;
    let total_bytes = s.len() * t_size;
    let mis = start_addr % u_align;
    let prefix_bytes = if mis == 0 { 0 } else { u_align - mis };
    if prefix_bytes > total_bytes || (prefix_bytes % t_size) != 0 {
        return (s, &[], &[]);
    }
    let prefix_t = prefix_bytes / t_size;
    let rem_bytes = total_bytes - prefix_bytes;
    let mid_u = rem_bytes / u_size;
    let mid_bytes = mid_u * u_size;
    if (mid_bytes % t_size) != 0 {
        return (s, &[], &[]);
    }
    let mid_t = mid_bytes / t_size;
    let (prefix, rest) = s.split_at(prefix_t);
    let (mid_slice, suffix) = rest.split_at(mid_t);
    let middle = from_raw_parts(mid_slice.as_ptr() as *const U, mid_u);
    (prefix, middle, suffix)
}

#[inline]
pub unsafe fn slice_align_to_mut<T, U>(s: &mut [T]) -> (&mut [T], &mut [U], &mut [T]) {
    let u_size = mem::size_of::<U>();
    let u_align = mem::align_of::<U>();
    let t_size = mem::size_of::<T>();
    if u_size == 0 || t_size == 0 {
        return (s, &mut [], &mut []);
    }
    let start_addr = s.as_ptr() as usize;
    let total_bytes = s.len() * t_size;
    let mis = start_addr % u_align;
    let prefix_bytes = if mis == 0 { 0 } else { u_align - mis };
    if prefix_bytes > total_bytes || (prefix_bytes % t_size) != 0 {
        return (s, &mut [], &mut []);
    }
    let prefix_t = prefix_bytes / t_size;
    let rem_bytes = total_bytes - prefix_bytes;
    let mid_u = rem_bytes / u_size;
    let mid_bytes = mid_u * u_size;
    if (mid_bytes % t_size) != 0 {
        return (s, &mut [], &mut []);
    }
    let mid_t = mid_bytes / t_size;
    let (prefix, rest) = s.split_at_mut(prefix_t);
    let (mid_slice, suffix) = rest.split_at_mut(mid_t);
    let middle = from_raw_parts_mut(mid_slice.as_mut_ptr() as *mut U, mid_u);
    (prefix, middle, suffix)
}

#[cfg(silk_rustc)]
impl<T> [T] {
    #[inline]
    pub const fn len(&self) -> usize {
        #[repr(C)]
        struct FatPtr<T> {
            ptr: *const T,
            len: usize,
        }
        let fp: FatPtr<T> = unsafe { mem::transmute(self) };
        fp.len
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[inline]
    pub const fn as_ptr(&self) -> *const T {
        self as *const [T] as *const T
    }

    #[inline]
    pub fn as_mut_ptr(&mut self) -> *mut T {
        self as *mut [T] as *mut T
    }

    #[inline]
    pub const fn as_ptr_range(&self) -> Range<*const T> {
        let start = self.as_ptr();
        let end = unsafe { start.add(self.len()) };
        Range { start, end }
    }

    #[inline]
    pub fn as_mut_ptr_range(&mut self) -> Range<*mut T> {
        let start = self.as_mut_ptr();
        let end = unsafe { start.add(self.len()) };
        Range { start, end }
    }

    #[inline]
    pub fn first(&self) -> Option<&T> {
        slice_first(self)
    }

    #[inline]
    pub fn first_mut(&mut self) -> Option<&mut T> {
        slice_first_mut(self)
    }

    #[inline]
    pub fn last(&self) -> Option<&T> {
        slice_last(self)
    }

    #[inline]
    pub fn last_mut(&mut self) -> Option<&mut T> {
        slice_last_mut(self)
    }

    #[inline]
    pub fn split_first(&self) -> Option<(&T, &[T])> {
        slice_split_first(self)
    }

    #[inline]
    pub fn split_first_mut(&mut self) -> Option<(&mut T, &mut [T])> {
        slice_split_first_mut(self)
    }

    #[inline]
    pub fn split_last(&self) -> Option<(&T, &[T])> {
        slice_split_last(self)
    }

    #[inline]
    pub fn split_last_mut(&mut self) -> Option<(&mut T, &mut [T])> {
        slice_split_last_mut(self)
    }

    #[inline]
    pub fn get<I: SliceIndex<[T]>>(&self, index: I) -> Option<&I::Output> {
        slice_get(self, index)
    }

    #[inline]
    pub fn get_mut<I: SliceIndex<[T]>>(&mut self, index: I) -> Option<&mut I::Output> {
        slice_get_mut(self, index)
    }

    #[inline]
    pub unsafe fn get_unchecked<I: SliceIndex<[T]>>(&self, index: I) -> &I::Output {
        &*index.get_unchecked(self)
    }

    #[inline]
    pub unsafe fn get_unchecked_mut<I: SliceIndex<[T]>>(&mut self, index: I) -> &mut I::Output {
        &mut *index.get_unchecked_mut(self)
    }

    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    pub fn split_at(&self, mid: usize) -> (&[T], &[T]) {
        slice_split_at(self, mid)
    }

    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    pub fn split_at_mut(&mut self, mid: usize) -> (&mut [T], &mut [T]) {
        slice_split_at_mut(self, mid)
    }

    #[inline]
    pub unsafe fn split_at_unchecked(&self, mid: usize) -> (&[T], &[T]) {
        let p = self.as_ptr();
        (from_raw_parts(p, mid), from_raw_parts(p.add(mid), self.len() - mid))
    }

    #[inline]
    pub unsafe fn split_at_mut_unchecked(&mut self, mid: usize) -> (&mut [T], &mut [T]) {
        let n = self.len();
        let p = self.as_mut_ptr();
        (from_raw_parts_mut(p, mid), from_raw_parts_mut(p.add(mid), n - mid))
    }

    #[inline]
    pub fn split_at_checked(&self, mid: usize) -> Option<(&[T], &[T])> {
        if mid <= self.len() {
            Some(unsafe { self.split_at_unchecked(mid) })
        } else {
            None
        }
    }

    #[inline]
    pub fn split_at_mut_checked(&mut self, mid: usize) -> Option<(&mut [T], &mut [T])> {
        if mid <= self.len() {
            Some(unsafe { self.split_at_mut_unchecked(mid) })
        } else {
            None
        }
    }

    #[inline]
    pub fn first_chunk<const N: usize>(&self) -> Option<&[T; N]> {
        match self.split_first_chunk() {
            Some((first, _)) => Some(first),
            None => None,
        }
    }

    #[inline]
    pub fn first_chunk_mut<const N: usize>(&mut self) -> Option<&mut [T; N]> {
        match self.split_first_chunk_mut() {
            Some((first, _)) => Some(first),
            None => None,
        }
    }

    #[inline]
    pub fn last_chunk<const N: usize>(&self) -> Option<&[T; N]> {
        match self.split_last_chunk() {
            Some((_, last)) => Some(last),
            None => None,
        }
    }

    #[inline]
    pub fn last_chunk_mut<const N: usize>(&mut self) -> Option<&mut [T; N]> {
        match self.split_last_chunk_mut() {
            Some((_, last)) => Some(last),
            None => None,
        }
    }

    #[inline]
    pub fn split_first_chunk<const N: usize>(&self) -> Option<(&[T; N], &[T])> {
        match self.split_at_checked(N) {
            Some((first, rest)) => Some((unsafe { &*(first.as_ptr() as *const [T; N]) }, rest)),
            None => None,
        }
    }

    #[inline]
    pub fn split_first_chunk_mut<const N: usize>(&mut self) -> Option<(&mut [T; N], &mut [T])> {
        match self.split_at_mut_checked(N) {
            Some((first, rest)) => Some((unsafe { &mut *(first.as_mut_ptr() as *mut [T; N]) }, rest)),
            None => None,
        }
    }

    #[inline]
    pub fn split_last_chunk<const N: usize>(&self) -> Option<(&[T], &[T; N])> {
        if self.len() < N {
            return None;
        }
        let (rest, last) = unsafe { self.split_at_unchecked(self.len() - N) };
        Some((rest, unsafe { &*(last.as_ptr() as *const [T; N]) }))
    }

    #[inline]
    pub fn split_last_chunk_mut<const N: usize>(&mut self) -> Option<(&mut [T], &mut [T; N])> {
        let n = self.len();
        if n < N {
            return None;
        }
        let (rest, last) = unsafe { self.split_at_mut_unchecked(n - N) };
        Some((rest, unsafe { &mut *(last.as_mut_ptr() as *mut [T; N]) }))
    }

    /// The slice as an array, if it has exactly `N` elements.
    #[inline]
    pub fn as_array<const N: usize>(&self) -> Option<&[T; N]> {
        if self.len() == N {
            Some(unsafe { &*(self.as_ptr() as *const [T; N]) })
        } else {
            None
        }
    }

    #[inline]
    pub unsafe fn as_chunks_unchecked<const N: usize>(&self) -> &[[T; N]] {
        from_raw_parts(self.as_ptr() as *const [T; N], self.len() / N)
    }

    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    pub fn as_chunks<const N: usize>(&self) -> (&[[T; N]], &[T]) {
        if N == 0 {
            crate::panicking::panic("chunk size must be non-zero");
        }
        let (multiple, rest) = unsafe { self.split_at_unchecked(self.len() / N * N) };
        (unsafe { multiple.as_chunks_unchecked() }, rest)
    }

    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    pub fn as_rchunks<const N: usize>(&self) -> (&[T], &[[T; N]]) {
        if N == 0 {
            crate::panicking::panic("chunk size must be non-zero");
        }
        let (rest, multiple) = unsafe { self.split_at_unchecked(self.len() % N) };
        (rest, unsafe { multiple.as_chunks_unchecked() })
    }

    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    pub fn as_chunks_mut<const N: usize>(&mut self) -> (&mut [[T; N]], &mut [T]) {
        if N == 0 {
            crate::panicking::panic("chunk size must be non-zero");
        }
        let count = self.len() / N;
        let (multiple, rest) = unsafe { self.split_at_mut_unchecked(count * N) };
        (unsafe { from_raw_parts_mut(multiple.as_mut_ptr() as *mut [T; N], count) }, rest)
    }

    #[inline]
    pub fn strip_prefix(&self, prefix: &[T]) -> Option<&[T]>
    where
        T: PartialEq,
    {
        match self.split_at_checked(prefix.len()) {
            Some((head, tail)) if head == prefix => Some(tail),
            _ => None,
        }
    }

    #[inline]
    pub fn strip_suffix(&self, suffix: &[T]) -> Option<&[T]>
    where
        T: PartialEq,
    {
        if self.len() < suffix.len() {
            return None;
        }
        let (head, tail) = unsafe { self.split_at_unchecked(self.len() - suffix.len()) };
        if tail == suffix {
            Some(head)
        } else {
            None
        }
    }

    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    pub fn chunks(&self, chunk_size: usize) -> Chunks<'_, T> {
        slice_chunks(self, chunk_size)
    }

    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    pub fn chunks_mut(&mut self, chunk_size: usize) -> ChunksMut<'_, T> {
        slice_chunks_mut(self, chunk_size)
    }

    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    pub fn chunks_exact(&self, chunk_size: usize) -> ChunksExact<'_, T> {
        slice_chunks_exact(self, chunk_size)
    }

    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    pub fn chunks_exact_mut(&mut self, chunk_size: usize) -> ChunksExactMut<'_, T> {
        slice_chunks_exact_mut(self, chunk_size)
    }

    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    pub fn rchunks(&self, chunk_size: usize) -> RChunks<'_, T> {
        slice_rchunks(self, chunk_size)
    }

    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    pub fn rchunks_mut(&mut self, chunk_size: usize) -> RChunksMut<'_, T> {
        slice_rchunks_mut(self, chunk_size)
    }

    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    pub fn rchunks_exact(&self, chunk_size: usize) -> RChunksExact<'_, T> {
        slice_rchunks_exact(self, chunk_size)
    }

    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    pub fn rchunks_exact_mut(&mut self, chunk_size: usize) -> RChunksExactMut<'_, T> {
        slice_rchunks_exact_mut(self, chunk_size)
    }

    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    pub fn windows(&self, size: usize) -> Windows<'_, T> {
        slice_windows(self, size)
    }

    #[inline]
    pub fn split<P: FnMut(&T) -> bool>(&self, pred: P) -> Split<'_, T, P> {
        slice_split(self, pred)
    }

    #[inline]
    pub fn split_mut<P: FnMut(&T) -> bool>(&mut self, pred: P) -> SplitMut<'_, T, P> {
        slice_split_mut(self, pred)
    }

    #[inline]
    pub fn splitn<P: FnMut(&T) -> bool>(&self, n: usize, pred: P) -> SplitN<'_, T, P> {
        slice_splitn(self, n, pred)
    }

    #[inline]
    pub fn rsplit<P: FnMut(&T) -> bool>(&self, pred: P) -> RSplit<'_, T, P> {
        slice_rsplit(self, pred)
    }

    #[inline]
    pub fn rsplitn<P: FnMut(&T) -> bool>(&self, n: usize, pred: P) -> RSplitN<'_, T, P> {
        slice_rsplitn(self, n, pred)
    }

    #[inline]
    pub fn iter(&self) -> Iter<'_, T> {
        slice_iter(self)
    }

    #[inline]
    pub fn iter_mut(&mut self) -> IterMut<'_, T> {
        slice_iter_mut(self)
    }

    #[inline]
    pub fn contains(&self, x: &T) -> bool
    where
        T: PartialEq,
    {
        slice_contains(self, x)
    }

    #[inline]
    pub fn starts_with(&self, needle: &[T]) -> bool
    where
        T: PartialEq,
    {
        slice_starts_with(self, needle)
    }

    #[inline]
    pub fn ends_with(&self, needle: &[T]) -> bool
    where
        T: PartialEq,
    {
        slice_ends_with(self, needle)
    }

    #[inline]
    pub fn is_sorted(&self) -> bool
    where
        T: PartialOrd,
    {
        slice_is_sorted_by(self, |a, b| a <= b)
    }

    #[inline]
    pub fn is_sorted_by<'a, F>(&'a self, compare: F) -> bool
    where
        F: FnMut(&'a T, &'a T) -> bool,
    {
        slice_is_sorted_by(self, compare)
    }

    #[inline]
    pub fn is_sorted_by_key<'a, F, K>(&'a self, f: F) -> bool
    where
        F: FnMut(&'a T) -> K,
        K: PartialOrd,
    {
        self.iter().is_sorted_by_key(f)
    }

    #[inline]
    pub fn binary_search(&self, x: &T) -> Result<usize, usize>
    where
        T: Ord,
    {
        slice_binary_search(self, x)
    }

    #[inline]
    pub fn binary_search_by<'a, F>(&'a self, f: F) -> Result<usize, usize>
    where
        F: FnMut(&'a T) -> Ordering,
    {
        slice_binary_search_by(self, f)
    }

    #[inline]
    pub fn binary_search_by_key<'a, B: Ord, F>(&'a self, b: &B, f: F) -> Result<usize, usize>
    where
        F: FnMut(&'a T) -> B,
    {
        slice_binary_search_by_key(self, b, f)
    }

    #[inline]
    pub fn partition_point<P: FnMut(&T) -> bool>(&self, pred: P) -> usize {
        slice_partition_point(self, pred)
    }

    #[inline]
    pub fn sort_unstable(&mut self)
    where
        T: Ord,
    {
        slice_sort_unstable(self)
    }

    #[inline]
    pub fn sort_unstable_by<F: FnMut(&T, &T) -> Ordering>(&mut self, compare: F) {
        slice_sort_unstable_by(self, compare)
    }

    #[inline]
    pub fn sort_unstable_by_key<K: Ord, F: FnMut(&T) -> K>(&mut self, f: F) {
        slice_sort_unstable_by_key(self, f)
    }

    #[inline]
    pub fn select_nth_unstable(&mut self, index: usize) -> (&mut [T], &mut T, &mut [T])
    where
        T: Ord,
    {
        sort::select_nth_by(self, index, Ord::cmp)
    }

    #[inline]
    pub fn select_nth_unstable_by<F: FnMut(&T, &T) -> Ordering>(
        &mut self,
        index: usize,
        compare: F,
    ) -> (&mut [T], &mut T, &mut [T]) {
        sort::select_nth_by(self, index, compare)
    }

    #[inline]
    pub fn select_nth_unstable_by_key<K: Ord, F: FnMut(&T) -> K>(
        &mut self,
        index: usize,
        mut f: F,
    ) -> (&mut [T], &mut T, &mut [T]) {
        sort::select_nth_by(self, index, |a, b| f(a).cmp(&f(b)))
    }

    #[inline]
    pub fn reverse(&mut self) {
        slice_reverse(self)
    }

    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    pub fn swap(&mut self, a: usize, b: usize) {
        slice_swap(self, a, b)
    }

    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    pub fn swap_with_slice(&mut self, other: &mut [T]) {
        slice_swap_with_slice(self, other)
    }

    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    pub fn copy_from_slice(&mut self, src: &[T])
    where
        T: Copy,
    {
        slice_copy_from_slice(self, src)
    }

    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    pub fn clone_from_slice(&mut self, src: &[T])
    where
        T: Clone,
    {
        slice_clone_from_slice(self, src)
    }

    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    pub fn copy_within<R: RangeBounds<usize>>(&mut self, src: R, dest: usize)
    where
        T: Copy,
    {
        slice_copy_within(self, src, dest)
    }

    #[inline]
    pub fn fill(&mut self, value: T)
    where
        T: Clone,
    {
        slice_fill(self, value)
    }

    #[inline]
    pub fn fill_with<F: FnMut() -> T>(&mut self, f: F) {
        slice_fill_with(self, f)
    }

    #[inline]
    pub fn rotate_left(&mut self, mid: usize) {
        slice_rotate_left(self, mid)
    }

    #[inline]
    pub fn rotate_right(&mut self, k: usize) {
        slice_rotate_right(self, k)
    }

    #[inline]
    pub unsafe fn align_to<U>(&self) -> (&[T], &[U], &[T]) {
        slice_align_to(self)
    }

    #[inline]
    pub unsafe fn align_to_mut<U>(&mut self) -> (&mut [T], &mut [U], &mut [T]) {
        slice_align_to_mut(self)
    }
}

#[cfg(silk_rustc)]
impl<T, U> PartialEq<[U]> for [T]
where
    T: PartialEq<U>,
{
    #[inline]
    fn eq(&self, other: &[U]) -> bool {
        if self.len() != other.len() {
            return false;
        }
        let mut i = 0;
        while i < self.len() {
            if self[i] != other[i] {
                return false;
            }
            i += 1;
        }
        true
    }
}

#[cfg(silk_rustc)]
impl<T: Eq> Eq for [T] {}

#[cfg(silk_rustc)]
impl<T: PartialOrd> PartialOrd for [T] {
    #[inline]
    fn partial_cmp(&self, other: &[T]) -> Option<Ordering> {
        let min_len = crate::cmp::min(self.len(), other.len());
        let mut i = 0;
        while i < min_len {
            match self[i].partial_cmp(&other[i]) {
                Some(Ordering::Equal) => {}
                non_eq => return non_eq,
            }
            i += 1;
        }
        self.len().partial_cmp(&other.len())
    }
}

#[cfg(silk_rustc)]
impl<T: Ord> Ord for [T] {
    #[inline]
    fn cmp(&self, other: &[T]) -> Ordering {
        let min_len = crate::cmp::min(self.len(), other.len());
        let mut i = 0;
        while i < min_len {
            match self[i].cmp(&other[i]) {
                Ordering::Equal => {}
                non_eq => return non_eq,
            }
            i += 1;
        }
        self.len().cmp(&other.len())
    }
}

#[cfg(silk_rustc)]
impl<T> crate::default::Default for &[T] {
    #[inline]
    fn default() -> Self {
        &[]
    }
}

#[cfg(silk_rustc)]
impl<T> crate::default::Default for &mut [T] {
    #[inline]
    fn default() -> Self {
        &mut []
    }
}
