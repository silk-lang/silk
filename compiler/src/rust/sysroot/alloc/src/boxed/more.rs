//! `Box` functions and conversions that build on the basic ones.

use core::error::Error;
use core::fmt;
use core::hash::Hasher;
use core::iter::{ExactSizeIterator, FromIterator, FusedIterator};
use core::mem::{self, MaybeUninit};
use core::pin::Pin;
use core::ptr::{self, NonNull};

use super::Box;
use crate::alloc::{AllocError, Allocator, Layout};
use crate::borrow::Cow;
use crate::string::String;
use crate::vec::{self, Vec};

impl<T, A: Allocator> Box<T, A> {
    /// The value, and its memory to use again.
    #[inline]
    pub fn take(boxed: Self) -> (T, Box<MaybeUninit<T>, A>) {
        let (raw, alloc) = Box::into_non_null_with_allocator(boxed);
        unsafe { (raw.read(), Box::from_non_null_in(raw.cast(), alloc)) }
    }

    /// The result of `f` for the value, in the same memory if it fits.
    pub fn map<U>(this: Self, f: impl FnOnce(T) -> U) -> Box<U, A> {
        let (value, memory) = Box::take(this);
        let (raw, alloc) = Box::into_non_null_with_allocator(memory);
        if mem::size_of::<T>() == mem::size_of::<U>() && mem::align_of::<T>() == mem::align_of::<U>() {
            let memory: Box<MaybeUninit<U>, A> = unsafe { Box::from_non_null_in(raw.cast(), alloc) };
            Box::write(memory, f(value))
        } else {
            let layout = Layout::new::<T>();
            if layout.size() != 0 {
                unsafe { alloc.deallocate(raw.cast(), layout) };
            }
            Box::new_in(f(value), alloc)
        }
    }
}

macro_rules! downcast_error {
    ($($ty:ty;)*) => {$(
        impl $ty {
            /// The error as a `T`, or this error back if it is of another type.
            pub fn downcast<T: Error + 'static>(self: Box<Self>) -> Result<Box<T>, Box<$ty>> {
                if self.is::<T>() {
                    unsafe { Ok(Box::from_raw(Box::into_raw(self) as *mut T)) }
                } else {
                    Err(self)
                }
            }
        }
    )*};
}
downcast_error! {
    dyn Error;
    dyn Error + Send;
    dyn Error + Send + Sync;
}

impl<T, A: Allocator> Box<MaybeUninit<T>, A> {
    /// Puts `value` into the memory.
    #[inline]
    pub fn write(mut boxed: Self, value: T) -> Box<T, A> {
        unsafe {
            (*boxed).write(value);
            boxed.assume_init()
        }
    }
}

impl<T: ?Sized> Box<T> {
    /// The box that owns the value at `ptr`.
    #[inline]
    pub unsafe fn from_non_null(ptr: NonNull<T>) -> Self {
        Self::from_raw(ptr.as_ptr())
    }

}

impl<T: ?Sized, A: Allocator> Box<T, A> {
    /// Where the value is.
    #[inline]
    pub fn as_ptr(b: &Self) -> *const T {
        &raw const **b
    }

    /// Where the value is, for writing.
    #[inline]
    pub fn as_mut_ptr(b: &mut Self) -> *mut T {
        &raw mut **b
    }
}

impl<T: Default> Default for Pin<Box<T>> {
    #[inline]
    fn default() -> Self {
        Box::into_pin(Box::default())
    }
}

impl<T: ?Sized, A: Allocator + 'static> From<Box<T, A>> for Pin<Box<T, A>> {
    #[inline]
    fn from(boxed: Box<T, A>) -> Self {
        Box::into_pin(boxed)
    }
}

impl<T: ?Sized + Hasher, A: Allocator> Hasher for Box<T, A> {
    fn finish(&self) -> u64 {
        (**self).finish()
    }
    fn write(&mut self, bytes: &[u8]) {
        (**self).write(bytes)
    }
    fn write_u8(&mut self, i: u8) {
        (**self).write_u8(i)
    }
    fn write_u16(&mut self, i: u16) {
        (**self).write_u16(i)
    }
    fn write_u32(&mut self, i: u32) {
        (**self).write_u32(i)
    }
    fn write_u64(&mut self, i: u64) {
        (**self).write_u64(i)
    }
    fn write_u128(&mut self, i: u128) {
        (**self).write_u128(i)
    }
    fn write_usize(&mut self, i: usize) {
        (**self).write_usize(i)
    }
    fn write_i8(&mut self, i: i8) {
        (**self).write_i8(i)
    }
    fn write_i16(&mut self, i: i16) {
        (**self).write_i16(i)
    }
    fn write_i32(&mut self, i: i32) {
        (**self).write_i32(i)
    }
    fn write_i64(&mut self, i: i64) {
        (**self).write_i64(i)
    }
    fn write_i128(&mut self, i: i128) {
        (**self).write_i128(i)
    }
    fn write_isize(&mut self, i: isize) {
        (**self).write_isize(i)
    }
}

impl<E: core::error::Error, A: Allocator> core::error::Error for Box<E, A> {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        (**self).source()
    }
    #[allow(deprecated)]
    fn description(&self) -> &str {
        (**self).description()
    }
    #[allow(deprecated)]
    fn cause(&self) -> Option<&dyn core::error::Error> {
        (**self).cause()
    }
}

impl<T: Clone> From<Cow<'_, [T]>> for Box<[T]> {
    fn from(cow: Cow<'_, [T]>) -> Box<[T]> {
        match cow {
            Cow::Borrowed(s) => Box::from(s),
            Cow::Owned(v) => v.into_boxed_slice(),
        }
    }
}

impl<T, const N: usize> TryFrom<Box<[T]>> for Box<[T; N]> {
    type Error = Box<[T]>;

    /// The same elements as an array, if there are exactly `N`.
    fn try_from(boxed: Box<[T]>) -> Result<Self, Box<[T]>> {
        if boxed.len() == N {
            Ok(unsafe { Box::from_raw(Box::into_raw(boxed) as *mut [T; N]) })
        } else {
            Err(boxed)
        }
    }
}

impl<T, const N: usize> TryFrom<Vec<T>> for Box<[T; N]> {
    type Error = Vec<T>;

    /// The same elements as an array, if there are exactly `N`.
    fn try_from(vec: Vec<T>) -> Result<Self, Vec<T>> {
        if vec.len() == N {
            Ok(unsafe { Box::from_raw(Box::into_raw(vec.into_boxed_slice()) as *mut [T; N]) })
        } else {
            Err(vec)
        }
    }
}

macro_rules! collect_str {
    ($([$($lifetime:lifetime)?] $item:ty;)*) => {$(
        impl$(<$lifetime>)? FromIterator<$item> for Box<str> {
            fn from_iter<I: IntoIterator<Item = $item>>(iter: I) -> Self {
                String::from_iter(iter).into_boxed_str()
            }
        }
    )*};
}
collect_str! {
    [] char;
    ['a] &'a char;
    ['a] &'a str;
    [] String;
    [] Box<str>;
    ['a] Cow<'a, str>;
}

impl<T, A: Allocator> IntoIterator for Box<[T], A> {
    type Item = T;
    type IntoIter = vec::IntoIter<T, A>;

    #[inline]
    fn into_iter(self) -> vec::IntoIter<T, A> {
        crate::slice::into_vec(self).into_iter()
    }
}

impl<'a, T, A: Allocator> IntoIterator for &'a mut Box<[T], A> {
    type Item = &'a mut T;
    type IntoIter = core::slice::IterMut<'a, T>;

    #[inline]
    fn into_iter(self) -> core::slice::IterMut<'a, T> {
        self.iter_mut()
    }
}

/// Iterator over the elements of a boxed array.
pub struct BoxedArrayIntoIter<T, const N: usize> {
    inner: vec::IntoIter<T>,
}

impl<T, const N: usize> BoxedArrayIntoIter<T, N> {
    /// The elements that are left.
    pub fn as_slice(&self) -> &[T] {
        self.inner.as_slice()
    }

    /// The elements that are left, for writing.
    pub fn as_mut_slice(&mut self) -> &mut [T] {
        self.inner.as_mut_slice()
    }
}

impl<T, const N: usize> IntoIterator for Box<[T; N]> {
    type Item = T;
    type IntoIter = BoxedArrayIntoIter<T, N>;

    fn into_iter(self) -> BoxedArrayIntoIter<T, N> {
        let slice: Box<[T]> = self;
        BoxedArrayIntoIter { inner: IntoIterator::into_iter(slice) }
    }
}

impl<'a, T, const N: usize> IntoIterator for &'a Box<[T; N]> {
    type Item = &'a T;
    type IntoIter = core::slice::Iter<'a, T>;

    fn into_iter(self) -> core::slice::Iter<'a, T> {
        self.iter()
    }
}

impl<'a, T, const N: usize> IntoIterator for &'a mut Box<[T; N]> {
    type Item = &'a mut T;
    type IntoIter = core::slice::IterMut<'a, T>;

    fn into_iter(self) -> core::slice::IterMut<'a, T> {
        self.iter_mut()
    }
}

impl<T, const N: usize> Iterator for BoxedArrayIntoIter<T, N> {
    type Item = T;
    fn next(&mut self) -> Option<T> {
        self.inner.next()
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl<T, const N: usize> DoubleEndedIterator for BoxedArrayIntoIter<T, N> {
    fn next_back(&mut self) -> Option<T> {
        self.inner.next_back()
    }
}

impl<T, const N: usize> ExactSizeIterator for BoxedArrayIntoIter<T, N> {}
impl<T, const N: usize> FusedIterator for BoxedArrayIntoIter<T, N> {}

impl<T: Clone, const N: usize> Clone for BoxedArrayIntoIter<T, N> {
    fn clone(&self) -> Self {
        BoxedArrayIntoIter { inner: self.inner.clone() }
    }
}

impl<T: fmt::Debug, const N: usize> fmt::Debug for BoxedArrayIntoIter<T, N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("BoxedArrayIntoIter").field(&self.as_slice()).finish()
    }
}

unsafe impl<T: ?Sized + Allocator, A: Allocator> Allocator for Box<T, A> {
    fn allocate(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
        (**self).allocate(layout)
    }
    fn allocate_zeroed(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
        (**self).allocate_zeroed(layout)
    }
    unsafe fn deallocate(&self, ptr: NonNull<u8>, layout: Layout) {
        unsafe { (**self).deallocate(ptr, layout) }
    }
    unsafe fn grow(&self, ptr: NonNull<u8>, old: Layout, new: Layout) -> Result<NonNull<[u8]>, AllocError> {
        unsafe { (**self).grow(ptr, old, new) }
    }
    unsafe fn grow_zeroed(&self, ptr: NonNull<u8>, old: Layout, new: Layout) -> Result<NonNull<[u8]>, AllocError> {
        unsafe { (**self).grow_zeroed(ptr, old, new) }
    }
    unsafe fn shrink(&self, ptr: NonNull<u8>, old: Layout, new: Layout) -> Result<NonNull<[u8]>, AllocError> {
        unsafe { (**self).shrink(ptr, old, new) }
    }
}

impl<T: core::panic::UnwindSafe + ?Sized, A: Allocator + core::panic::UnwindSafe> core::panic::UnwindSafe for Box<T, A> {}
