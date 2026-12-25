//! `Vec` methods and conversions that build on the basic ones, and `ExtractIf`.

use core::fmt;
use core::mem;
use core::ops::RangeBounds;
use core::ptr::{self, NonNull};

use super::{Drain, IntoIter, Vec};
use crate::alloc::{Allocator, Global};
use crate::borrow::{Cow, ToOwned};

impl<T> Vec<T> {
    /// The vector that owns the `length` values at `ptr`, in memory for `capacity`.
    #[inline]
    pub unsafe fn from_parts(ptr: NonNull<T>, length: usize, capacity: usize) -> Self {
        Self::from_raw_parts(ptr.as_ptr(), length, capacity)
    }

    /// The memory of the vector, the length and the capacity.
    #[inline]
    pub fn into_parts(self) -> (NonNull<T>, usize, usize) {
        let (ptr, len, capacity) = self.into_raw_parts();
        (unsafe { NonNull::new_unchecked(ptr) }, len, capacity)
    }

    /// The values of `f` for the indices up to `length`.
    pub fn from_fn<F: FnMut(usize) -> T>(length: usize, mut f: F) -> Self {
        let mut v = Vec::with_capacity(length);
        for i in 0..length {
            v.push(f(i));
        }
        v
    }

}

impl<T, A: Allocator> Vec<T, A> {
    /// The vector that owns the `length` values at `ptr`, in memory of `alloc` for `capacity`.
    #[inline]
    pub const unsafe fn from_parts_in(ptr: NonNull<T>, length: usize, capacity: usize, alloc: A) -> Self {
        unsafe { Self::from_raw_parts_in(ptr.as_ptr(), length, capacity, alloc) }
    }

    /// The memory of the vector, the length, the capacity and the allocator.
    #[inline]
    pub const fn into_parts_with_allocator(self) -> (NonNull<T>, usize, usize, A) {
        let (ptr, len, capacity, alloc) = self.into_raw_parts_with_allocator();
        (unsafe { NonNull::new_unchecked(ptr) }, len, capacity, alloc)
    }

    /// Adds `value` at the end and returns where it is.
    #[inline]
    pub fn push_mut(&mut self, value: T) -> &mut T {
        let at = self.len;
        self.push(value);
        unsafe { &mut *self.as_mut_ptr().add(at) }
    }

    /// Adds `element` before `index` and returns where it is.
    #[inline]
    #[track_caller]
    pub fn insert_mut(&mut self, index: usize, element: T) -> &mut T {
        self.insert(index, element);
        unsafe { &mut *self.as_mut_ptr().add(index) }
    }

    /// Takes the last value if `predicate` holds for it.
    pub fn pop_if(&mut self, predicate: impl FnOnce(&mut T) -> bool) -> Option<T> {
        if predicate(self.last_mut()?) { self.pop() } else { None }
    }

    /// Takes the values of `range` for which `filter` holds, as the iterator goes over them.
    #[track_caller]
    pub fn extract_if<F, R>(&mut self, range: R, filter: F) -> ExtractIf<'_, T, F, A>
    where
        F: FnMut(&mut T) -> bool,
        R: RangeBounds<usize>,
    {
        let (at, end) = super::resolve_range(&range, self.len);
        let old_len = self.len;
        // A forgotten iterator leaks the values instead of leaving moved ones in the vector.
        self.len = 0;
        ExtractIf { vec: self, at, end, taken: 0, old_len, pred: filter }
    }
}

impl<T, A: Allocator, const N: usize> Vec<[T; N], A> {
    /// The elements of all arrays, in the same memory.
    pub fn into_flattened(self) -> Vec<T, A> {
        let (ptr, len, capacity, alloc) = self.into_raw_parts_with_allocator();
        let (len, capacity) = if mem::size_of::<T>() == 0 {
            (len.checked_mul(N).expect("vec len overflow"), usize::MAX)
        } else {
            (len * N, capacity * N)
        };
        unsafe { Vec::from_raw_parts_in(ptr.cast(), len, capacity, alloc) }
    }
}

/// Iterator that takes the matching values, see `Vec::extract_if`.
pub struct ExtractIf<'a, T, F, A: Allocator = Global> {
    vec: &'a mut Vec<T, A>,
    at: usize,
    end: usize,
    taken: usize,
    old_len: usize,
    pred: F,
}

impl<T, F, A: Allocator> Iterator for ExtractIf<'_, T, F, A>
where
    F: FnMut(&mut T) -> bool,
{
    type Item = T;

    fn next(&mut self) -> Option<T> {
        while self.at < self.end {
            unsafe {
                let place = self.vec.as_mut_ptr().add(self.at);
                let taken = (self.pred)(&mut *place);
                // Only now, so that a panic of the predicate keeps the value.
                self.at += 1;
                if taken {
                    self.taken += 1;
                    return Some(ptr::read(place));
                }
                if self.taken > 0 {
                    ptr::copy_nonoverlapping(place, place.sub(self.taken), 1);
                }
            }
        }
        None
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (0, Some(self.end - self.at))
    }
}

impl<T, F, A: Allocator> Drop for ExtractIf<'_, T, F, A> {
    fn drop(&mut self) {
        unsafe {
            if self.taken > 0 {
                let rest = self.vec.as_mut_ptr().add(self.at);
                ptr::copy(rest, rest.sub(self.taken), self.old_len - self.at);
            }
            self.vec.set_len(self.old_len - self.taken);
        }
    }
}

impl<T: fmt::Debug, F, A: Allocator> fmt::Debug for ExtractIf<'_, T, F, A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let next = if self.at < self.end { unsafe { Some(&*self.vec.as_ptr().add(self.at)) } } else { None };
        f.debug_struct("ExtractIf").field("peek", &next).finish_non_exhaustive()
    }
}

impl<T, A: Allocator> AsRef<[T]> for Drain<'_, T, A> {
    fn as_ref(&self) -> &[T] {
        self.as_slice()
    }
}

impl<T, A: Allocator> AsRef<[T]> for IntoIter<T, A> {
    fn as_ref(&self) -> &[T] {
        self.as_slice()
    }
}

impl<T, A: Allocator + Default> Default for IntoIter<T, A> {
    fn default() -> Self {
        Vec::new_in(A::default()).into_iter()
    }
}

impl<'a, T> From<Cow<'a, [T]>> for Vec<T>
where
    [T]: ToOwned<Owned = Vec<T>>,
{
    fn from(s: Cow<'a, [T]>) -> Vec<T> {
        s.into_owned()
    }
}

impl<T, A: Allocator, const N: usize> TryFrom<Vec<T, A>> for [T; N] {
    type Error = Vec<T, A>;

    /// The elements as an array, if there are exactly `N`.
    fn try_from(mut vec: Vec<T, A>) -> Result<[T; N], Vec<T, A>> {
        if vec.len != N {
            return Err(vec);
        }
        vec.len = 0;
        Ok(unsafe { ptr::read(vec.as_ptr() as *const [T; N]) })
    }
}

impl<T: Clone, const N: usize> From<&[T; N]> for Vec<T> {
    fn from(array: &[T; N]) -> Self {
        Self::from(array.as_slice())
    }
}

impl<T: Clone, const N: usize> From<&mut [T; N]> for Vec<T> {
    fn from(array: &mut [T; N]) -> Self {
        Self::from(array.as_slice())
    }
}

impl<T: core::panic::UnwindSafe, A: Allocator + core::panic::UnwindSafe> core::panic::UnwindSafe for IntoIter<T, A> {}
