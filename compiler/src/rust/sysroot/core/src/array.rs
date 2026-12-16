//! Implementations for fixed-size arrays `[T; N]`.

use crate::clone::Clone;
use crate::cmp::{Eq, PartialEq};
use crate::convert::{AsMut, AsRef, TryFrom};
use crate::default::Default;
use crate::fmt;
use crate::iter::{DoubleEndedIterator, ExactSizeIterator, FusedIterator, IntoIterator, Iterator};
use crate::marker::{Copy, Sized};
use crate::mem::{self, MaybeUninit};
use crate::ops::{FnMut, Index, IndexMut};
use crate::option::Option::{self, None, Some};
use crate::ptr;
use crate::result::Result::{self, Err, Ok};

/// The error type returned when a conversion from a slice to an array fails.
pub struct TryFromSliceError(pub(crate) ());

impl Clone for TryFromSliceError {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}
impl Copy for TryFromSliceError {}
impl PartialEq for TryFromSliceError {
    #[inline]
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}
impl Eq for TryFromSliceError {}
impl fmt::Debug for TryFromSliceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("TryFromSliceError").field(&()).finish()
    }
}
impl fmt::Display for TryFromSliceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("could not convert slice to array")
    }
}
impl crate::error::Error for TryFromSliceError {}

impl<'a, T, const N: usize> TryFrom<&'a [T]> for &'a [T; N] {
    type Error = TryFromSliceError;
    #[inline]
    fn try_from(slice: &'a [T]) -> Result<&'a [T; N], TryFromSliceError> {
        if slice.len() == N {
            Ok(unsafe { &*(slice.as_ptr() as *const [T; N]) })
        } else {
            Err(TryFromSliceError(()))
        }
    }
}

impl<'a, T, const N: usize> TryFrom<&'a mut [T]> for &'a mut [T; N] {
    type Error = TryFromSliceError;
    #[inline]
    fn try_from(slice: &'a mut [T]) -> Result<&'a mut [T; N], TryFromSliceError> {
        if slice.len() == N {
            Ok(unsafe { &mut *(slice.as_mut_ptr() as *mut [T; N]) })
        } else {
            Err(TryFromSliceError(()))
        }
    }
}

impl<T: Copy, const N: usize> TryFrom<&[T]> for [T; N] {
    type Error = TryFromSliceError;
    #[inline]
    fn try_from(slice: &[T]) -> Result<[T; N], TryFromSliceError> {
        match <&[T; N] as TryFrom<&[T]>>::try_from(slice) {
            Ok(r) => Ok(*r),
            Err(e) => Err(e),
        }
    }
}

/// Converts a reference to `T` into a slice of length 1 (without copying).
#[inline(always)]
pub const fn from_ref<T>(s: &T) -> &[T; 1] {
    unsafe { &*(s as *const T as *const [T; 1]) }
}

/// Converts a mutable reference to `T` into a mutable slice of length 1 (without copying).
#[inline(always)]
pub fn from_mut<T>(s: &mut T) -> &mut [T; 1] {
    unsafe { &mut *(s as *mut T as *mut [T; 1]) }
}

/// Creates an array `[T; N]`, where each array element `T` is returned by the closure `cb` given its index.
#[inline]
pub fn from_fn<T, const N: usize, F>(mut cb: F) -> [T; N]
where
    F: FnMut(usize) -> T,
{
    let mut arr = MaybeUninit::<T>::uninit_array::<N>();
    let mut guard = DropGuard {
        arr: &mut arr,
        initialized: 0,
    };
    while guard.initialized < N {
        let v = cb(guard.initialized);
        guard.arr[guard.initialized].write(v);
        guard.initialized += 1;
    }
    mem::forget(guard);
    unsafe { MaybeUninit::array_assume_init(arr) }
}

struct DropGuard<'a, T, const N: usize> {
    arr: &'a mut [MaybeUninit<T>; N],
    initialized: usize,
}

impl<'a, T, const N: usize> crate::ops::Drop for DropGuard<'a, T, N> {
    fn drop(&mut self) {
        let mut i = 0usize;
        while i < self.initialized {
            unsafe {
                self.arr[i].assume_init_drop();
            }
            i += 1;
        }
    }
}

/// Creates an array `[T; N]` where each fallback element may return an error, short-circuiting.
#[inline]
pub fn try_from_fn<T, E, const N: usize, F>(mut cb: F) -> Result<[T; N], E>
where
    F: FnMut(usize) -> Result<T, E>,
{
    let mut arr = MaybeUninit::<T>::uninit_array::<N>();
    let mut guard = DropGuard {
        arr: &mut arr,
        initialized: 0,
    };
    while guard.initialized < N {
        match cb(guard.initialized) {
            Ok(v) => {
                guard.arr[guard.initialized].write(v);
                guard.initialized += 1;
            }
            Err(e) => return Err(e),
        }
    }
    mem::forget(guard);
    Ok(unsafe { MaybeUninit::array_assume_init(arr) })
}

/// A by-value array iterator.
pub struct IntoIter<T, const N: usize> {
    data: [MaybeUninit<T>; N],
    alive_start: usize,
    alive_end: usize,
}

impl<T, const N: usize> IntoIter<T, N> {
    #[inline]
    pub fn new(array: [T; N]) -> Self {
        let ptr = (&array as *const [T; N]) as *const [MaybeUninit<T>; N];
        let data = unsafe { ptr::read(ptr) };
        mem::forget(array);
        IntoIter {
            data,
            alive_start: 0,
            alive_end: N,
        }
    }

    #[inline]
    pub fn as_slice(&self) -> &[T] {
        unsafe { MaybeUninit::slice_assume_init_ref(&self.data[self.alive_start..self.alive_end]) }
    }

    #[inline]
    pub fn as_mut_slice(&mut self) -> &mut [T] {
        unsafe {
            MaybeUninit::slice_assume_init_mut(&mut self.data[self.alive_start..self.alive_end])
        }
    }
}

impl<T, const N: usize> Iterator for IntoIter<T, N> {
    type Item = T;

    #[inline]
    fn next(&mut self) -> Option<T> {
        if self.alive_start < self.alive_end {
            let idx = self.alive_start;
            self.alive_start += 1;
            Some(unsafe { self.data[idx].assume_init_read() })
        } else {
            None
        }
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let len = self.alive_end - self.alive_start;
        (len, Some(len))
    }
}

impl<T, const N: usize> DoubleEndedIterator for IntoIter<T, N> {
    #[inline]
    fn next_back(&mut self) -> Option<T> {
        if self.alive_start < self.alive_end {
            self.alive_end -= 1;
            let idx = self.alive_end;
            Some(unsafe { self.data[idx].assume_init_read() })
        } else {
            None
        }
    }
}

impl<T, const N: usize> ExactSizeIterator for IntoIter<T, N> {}
impl<T, const N: usize> FusedIterator for IntoIter<T, N> {}

impl<T, const N: usize> crate::ops::Drop for IntoIter<T, N> {
    fn drop(&mut self) {
        while self.alive_start < self.alive_end {
            unsafe {
                self.data[self.alive_start].assume_init_drop();
            }
            self.alive_start += 1;
        }
    }
}

impl<T: Clone, const N: usize> Clone for IntoIter<T, N> {
    fn clone(&self) -> Self {
        let mut data = MaybeUninit::<T>::uninit_array::<N>();
        let mut i = self.alive_start;
        while i < self.alive_end {
            unsafe {
                data[i].write(self.data[i].assume_init_ref().clone());
            }
            i += 1;
        }
        IntoIter {
            data,
            alive_start: self.alive_start,
            alive_end: self.alive_end,
        }
    }
}

impl<T: fmt::Debug, const N: usize> fmt::Debug for IntoIter<T, N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("IntoIter").field(&self.as_slice()).finish()
    }
}

impl<T, const N: usize> IntoIterator for [T; N] {
    type Item = T;
    type IntoIter = IntoIter<T, N>;

    #[inline]
    fn into_iter(self) -> IntoIter<T, N> {
        IntoIter::new(self)
    }
}

impl<'a, T, const N: usize> IntoIterator for &'a [T; N] {
    type Item = &'a T;
    type IntoIter = crate::slice::Iter<'a, T>;

    #[inline]
    fn into_iter(self) -> crate::slice::Iter<'a, T> {
        crate::slice::Iter::new(self)
    }
}

impl<'a, T, const N: usize> IntoIterator for &'a mut [T; N] {
    type Item = &'a mut T;
    type IntoIter = crate::slice::IterMut<'a, T>;

    #[inline]
    fn into_iter(self) -> crate::slice::IterMut<'a, T> {
        crate::slice::IterMut::new(self)
    }
}

#[cfg(vel_rustc)]
impl<T: Default, const N: usize> Default for [T; N] {
    #[inline]
    fn default() -> [T; N] {
        from_fn(|_| T::default())
    }
}

#[cfg(vel_rustc)]
impl<T: Clone, const N: usize> Clone for [T; N] {
    #[inline]
    fn clone(&self) -> [T; N] {
        from_fn(|i| self[i].clone())
    }
}

#[cfg(vel_rustc)]
impl<T: Copy, const N: usize> Copy for [T; N] {}
