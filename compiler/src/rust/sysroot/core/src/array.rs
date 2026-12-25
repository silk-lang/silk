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
pub const fn from_mut<T>(s: &mut T) -> &mut [T; 1] {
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

impl<T, const N: usize> crate::default::Default for IntoIter<T, N> {
    fn default() -> Self {
        IntoIter { data: [const { MaybeUninit::uninit() }; N], alive_start: 0, alive_end: 0 }
    }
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

macro_rules! array_default {
    ($($n:literal)*) => {
        $(
            impl<T: Default> Default for [T; $n] {
                #[inline]
                fn default() -> [T; $n] {
                    from_fn(|_| T::default())
                }
            }
        )*
    };
}
array_default! {
    1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32
}

impl<T> Default for [T; 0] {
    #[inline]
    fn default() -> [T; 0] {
        []
    }
}

#[cfg(silk_rustc)]
impl<T: Clone, const N: usize> Clone for [T; N] {
    #[inline]
    fn clone(&self) -> [T; N] {
        from_fn(|i| self[i].clone())
    }
}

#[cfg(silk_rustc)]
impl<T: Copy, const N: usize> Copy for [T; N] {}

impl<T, const N: usize> crate::borrow::Borrow<[T]> for [T; N] {
    fn borrow(&self) -> &[T] {
        self
    }
}

impl<T, const N: usize> crate::borrow::BorrowMut<[T]> for [T; N] {
    fn borrow_mut(&mut self) -> &mut [T] {
        self
    }
}

#[cfg(silk_rustc)]
impl<T, I, const N: usize> Index<I> for [T; N]
where
    [T]: Index<I>,
{
    type Output = <[T] as Index<I>>::Output;

    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    fn index(&self, index: I) -> &Self::Output {
        let slice: &[T] = self;
        Index::index(slice, index)
    }
}

#[cfg(silk_rustc)]
impl<T, I, const N: usize> IndexMut<I> for [T; N]
where
    [T]: IndexMut<I>,
{
    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    fn index_mut(&mut self, index: I) -> &mut Self::Output {
        let slice: &mut [T] = self;
        IndexMut::index_mut(slice, index)
    }
}

#[cfg(silk_rustc)]
impl<T, const N: usize> [T; N] {
    /// Returns a slice containing the entire array.
    #[inline]
    pub const fn as_slice(&self) -> &[T] {
        self
    }

    /// Returns a mutable slice containing the entire array.
    #[inline]
    pub const fn as_mut_slice(&mut self) -> &mut [T] {
        self
    }

    /// Borrows each element and returns an array of references.
    #[inline]
    pub const fn each_ref(&self) -> [&T; N] {
        let mut out = MaybeUninit::<&T>::uninit_array::<N>();
        let mut i = 0usize;
        while i < N {
            out[i] = MaybeUninit::new(&self[i]);
            i += 1;
        }
        unsafe { ptr::read(&out as *const [MaybeUninit<&T>; N] as *const [&T; N]) }
    }

    /// Borrows each element mutably and returns an array of mutable references.
    #[inline]
    pub const fn each_mut(&mut self) -> [&mut T; N] {
        let mut out = MaybeUninit::<&mut T>::uninit_array::<N>();
        let base = self as *mut [T; N] as *mut T;
        let mut i = 0usize;
        while i < N {
            out[i] = MaybeUninit::new(unsafe { &mut *base.add(i) });
            i += 1;
        }
        unsafe { ptr::read(&out as *const [MaybeUninit<&mut T>; N] as *const [&mut T; N]) }
    }

    #[inline]
    pub fn map<F, U>(self, mut f: F) -> [U; N]
    where
        F: FnMut(T) -> U,
    {
        struct MapGuard<'a, T, U, const N: usize> {
            src: &'a mut [MaybeUninit<T>; N],
            dst: &'a mut [MaybeUninit<U>; N],
            src_consumed: usize,
            dst_initialized: usize,
        }
        impl<'a, T, U, const N: usize> crate::ops::Drop for MapGuard<'a, T, U, N> {
            fn drop(&mut self) {
                let mut i = 0usize;
                while i < self.dst_initialized {
                    unsafe {
                        self.dst[i].assume_init_drop();
                    }
                    i += 1;
                }
                let mut j = self.src_consumed;
                while j < N {
                    unsafe {
                        self.src[j].assume_init_drop();
                    }
                    j += 1;
                }
            }
        }
        let mut src_raw: [MaybeUninit<T>; N] = unsafe {
            let p = (&self as *const [T; N]) as *const [MaybeUninit<T>; N];
            let v = ptr::read(p);
            mem::forget(self);
            v
        };
        let mut dst = MaybeUninit::<U>::uninit_array::<N>();
        let mut guard = MapGuard {
            src: &mut src_raw,
            dst: &mut dst,
            src_consumed: 0,
            dst_initialized: 0,
        };
        let mut i = 0usize;
        while i < N {
            let elem = unsafe { guard.src[i].assume_init_read() };
            guard.src_consumed = i + 1;
            let mapped = f(elem);
            guard.dst[i].write(mapped);
            guard.dst_initialized = i + 1;
            i += 1;
        }
        mem::forget(guard);
        unsafe { MaybeUninit::array_assume_init(dst) }
    }
}

#[cfg(silk_rustc)]
impl<T, U, const N: usize> PartialEq<[U; N]> for [T; N]
where
    T: PartialEq<U>,
{
    #[inline]
    fn eq(&self, other: &[U; N]) -> bool {
        let a: &[T] = self;
        let b: &[U] = other;
        <[T] as PartialEq<[U]>>::eq(a, b)
    }
}

#[cfg(silk_rustc)]
impl<T, U, const N: usize> PartialEq<[U]> for [T; N]
where
    T: PartialEq<U>,
{
    #[inline]
    fn eq(&self, other: &[U]) -> bool {
        let a: &[T] = self;
        <[T] as PartialEq<[U]>>::eq(a, other)
    }
}

#[cfg(silk_rustc)]
impl<T, U, const N: usize> PartialEq<[U; N]> for [T]
where
    T: PartialEq<U>,
{
    #[inline]
    fn eq(&self, other: &[U; N]) -> bool {
        let b: &[U] = other;
        <[T] as PartialEq<[U]>>::eq(self, b)
    }
}

#[cfg(silk_rustc)]
impl<T, U, const N: usize> PartialEq<[U; N]> for &[T]
where
    T: PartialEq<U>,
{
    #[inline]
    fn eq(&self, other: &[U; N]) -> bool {
        let a: &[T] = *self;
        let b: &[U] = other;
        <[T] as PartialEq<[U]>>::eq(a, b)
    }
}

#[cfg(silk_rustc)]
impl<T, U, const N: usize> PartialEq<[U; N]> for &mut [T]
where
    T: PartialEq<U>,
{
    #[inline]
    fn eq(&self, other: &[U; N]) -> bool {
        let a: &[T] = *self;
        let b: &[U] = other;
        <[T] as PartialEq<[U]>>::eq(a, b)
    }
}

#[cfg(silk_rustc)]
impl<T, U, const N: usize> PartialEq<&[U]> for [T; N]
where
    T: PartialEq<U>,
{
    #[inline]
    fn eq(&self, other: &&[U]) -> bool {
        let a: &[T] = self;
        let b: &[U] = *other;
        <[T] as PartialEq<[U]>>::eq(a, b)
    }
}

#[cfg(silk_rustc)]
impl<T, U, const N: usize> PartialEq<&mut [U]> for [T; N]
where
    T: PartialEq<U>,
{
    #[inline]
    fn eq(&self, other: &&mut [U]) -> bool {
        let a: &[T] = self;
        let b: &[U] = *other;
        <[T] as PartialEq<[U]>>::eq(a, b)
    }
}

#[cfg(silk_rustc)]
impl<T: Eq, const N: usize> Eq for [T; N] {}

#[cfg(silk_rustc)]
impl<T: crate::cmp::PartialOrd, const N: usize> crate::cmp::PartialOrd for [T; N] {
    #[inline]
    fn partial_cmp(&self, other: &[T; N]) -> Option<crate::cmp::Ordering> {
        let a: &[T] = self;
        let b: &[T] = other;
        a.partial_cmp(b)
    }
}

#[cfg(silk_rustc)]
impl<T: crate::cmp::Ord, const N: usize> crate::cmp::Ord for [T; N] {
    #[inline]
    fn cmp(&self, other: &[T; N]) -> crate::cmp::Ordering {
        let a: &[T] = self;
        let b: &[T] = other;
        a.cmp(b)
    }
}

impl<T: Copy, const N: usize> TryFrom<&mut [T]> for [T; N] {
    type Error = TryFromSliceError;
    #[inline]
    fn try_from(slice: &mut [T]) -> Result<[T; N], TryFromSliceError> {
        <[T; N]>::try_from(&*slice)
    }
}

impl crate::convert::From<crate::convert::Infallible> for TryFromSliceError {
    fn from(never: crate::convert::Infallible) -> Self {
        match never {}
    }
}

/// Replaces an identifier in a repetition.
macro_rules! item_type {
    ($name:ident) => {
        T
    };
}

macro_rules! from_tuples {
    ($($len:literal: $($name:ident)*;)*) => {$(
        impl<T> crate::convert::From<[T; $len]> for ($(item_type!($name),)*) {
            #[inline]
            fn from([$($name),*]: [T; $len]) -> Self {
                ($($name,)*)
            }
        }

        impl<T> crate::convert::From<($(item_type!($name),)*)> for [T; $len] {
            #[inline]
            fn from(($($name,)*): ($(item_type!($name),)*)) -> Self {
                [$($name),*]
            }
        }
    )*};
}

from_tuples! {
    1: a;
    2: a b;
    3: a b c;
    4: a b c d;
    5: a b c d e;
    6: a b c d e f;
    7: a b c d e f g;
    8: a b c d e f g h;
    9: a b c d e f g h i;
    10: a b c d e f g h i j;
    11: a b c d e f g h i j k;
    12: a b c d e f g h i j k l;
}

/// An array of `N` clones of `value`.
#[inline]
pub fn repeat<T: Clone, const N: usize>(value: T) -> [T; N] {
    let mut rest = crate::iter::repeat_n(value, N);
    from_fn(|_| match rest.next() {
        Some(item) => item,
        None => unreachable!(),
    })
}
