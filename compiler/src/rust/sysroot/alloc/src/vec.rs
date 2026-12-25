use core::borrow::{Borrow, BorrowMut};
use core::cmp::Ordering;
use core::fmt;
use core::hash::{Hash, Hasher};
use core::iter::{FromIterator, FusedIterator};
use core::marker::PhantomData;
use core::mem::{self, ManuallyDrop, MaybeUninit};
use core::ops::{Bound, Deref, DerefMut, Index, IndexMut, RangeBounds};
use core::ptr::{self, NonNull};
use core::slice::SliceIndex;

use crate::alloc::handle_alloc_error;
use crate::boxed::Box;
use crate::collections::TryReserveError;
use crate::raw_vec::RawVec;

pub struct Vec<T> {
    buf: RawVec<T>,
    len: usize,
}

unsafe impl<T: Send> Send for Vec<T> {}
unsafe impl<T: Sync> Sync for Vec<T> {}

#[macro_export]
macro_rules! vec {
    () => {
        $crate::vec::Vec::new()
    };
    ($elem:expr; $n:expr) => {
        $crate::vec::from_elem($elem, $n)
    };
    ($($x:expr),+ $(,)?) => {
        $crate::slice::into_vec($crate::boxed::Box::new([$($x),+]))
    };
}

/// Creates a `Vec<T>` with `n` copies of `elem`.
pub fn from_elem<T: Clone>(elem: T, n: usize) -> Vec<T> {
    if n == 0 {
        return Vec::new();
    }
    let mut v = Vec::with_capacity(n);
    for _ in 0..(n - 1) {
        v.push(elem.clone());
    }
    v.push(elem);
    v
}

impl<T> Vec<T> {
    #[inline]
    pub const fn new() -> Self {
        Self {
            buf: RawVec::new(),
            len: 0,
        }
    }

    #[inline]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            buf: RawVec::with_capacity(capacity),
            len: 0,
        }
    }

    #[inline]
    pub unsafe fn from_raw_parts(ptr: *mut T, length: usize, capacity: usize) -> Self {
        Self {
            buf: unsafe { RawVec::from_raw_parts(ptr, capacity) },
            len: length,
        }
    }

    #[inline]
    pub fn into_raw_parts(self) -> (*mut T, usize, usize) {
        let me = ManuallyDrop::new(self);
        (me.buf.ptr(), me.len, me.buf.capacity(me.len))
    }

    #[inline]
    pub const fn capacity(&self) -> usize {
        self.buf.capacity(self.len)
    }

    #[inline]
    pub const fn len(&self) -> usize {
        self.len
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline]
    pub const fn as_ptr(&self) -> *const T {
        self.buf.ptr()
    }

    #[inline]
    pub const fn as_mut_ptr(&mut self) -> *mut T {
        self.buf.ptr()
    }

    #[inline]
    pub const fn as_slice(&self) -> &[T] {
        unsafe { core::slice::from_raw_parts(self.as_ptr(), self.len) }
    }

    #[inline]
    pub const fn as_mut_slice(&mut self) -> &mut [T] {
        unsafe { core::slice::from_raw_parts_mut(self.as_mut_ptr(), self.len) }
    }

    #[inline]
    pub unsafe fn set_len(&mut self, new_len: usize) {
        debug_assert!(new_len <= self.capacity());
        self.len = new_len;
    }

    #[inline]
    pub fn spare_capacity_mut(&mut self) -> &mut [MaybeUninit<T>] {
        let len = self.len;
        let cap = self.capacity();
        let spare = cap.saturating_sub(len);
        unsafe {
            core::slice::from_raw_parts_mut(
                (self.as_mut_ptr() as *mut MaybeUninit<T>).add(len),
                spare,
            )
        }
    }

    #[inline]
    pub fn reserve(&mut self, additional: usize) {
        self.buf.reserve(self.len, additional);
    }

    #[inline]
    pub fn reserve_exact(&mut self, additional: usize) {
        self.buf.reserve_exact(self.len, additional);
    }

    #[inline]
    pub fn try_reserve(&mut self, additional: usize) -> Result<(), TryReserveError> {
        self.buf.try_reserve(self.len, additional)
    }

    #[inline]
    pub fn try_reserve_exact(&mut self, additional: usize) -> Result<(), TryReserveError> {
        self.buf.try_reserve_exact(self.len, additional)
    }

    pub fn shrink_to_fit(&mut self) {
        if self.capacity() > self.len {
            self.buf.shrink_to_fit(self.len);
        }
    }

    pub fn shrink_to(&mut self, min_capacity: usize) {
        let target = if min_capacity > self.len {
            min_capacity
        } else {
            self.len
        };
        if self.capacity() > target {
            self.buf.shrink_to_fit(target);
        }
    }

    pub fn into_boxed_slice(mut self) -> Box<[T]> {
        self.shrink_to_fit();
        let me = ManuallyDrop::new(self);
        let ptr = if me.len == 0 || mem::size_of::<T>() == 0 {
            NonNull::<T>::dangling()
        } else {
            me.buf.non_null()
        };
        unsafe { Box::from_raw(NonNull::slice_from_raw_parts(ptr, me.len).as_ptr()) }
    }

    pub fn leak<'a>(self) -> &'a mut [T] {
        let mut me = ManuallyDrop::new(self);
        unsafe { core::slice::from_raw_parts_mut(me.as_mut_ptr(), me.len) }
    }

    #[inline]
    pub fn push(&mut self, value: T) {
        if self.len == self.capacity() {
            self.buf.reserve(self.len, 1);
        }
        unsafe {
            let end = self.as_mut_ptr().add(self.len);
            ptr::write(end, value);
            self.len += 1;
        }
    }

    #[inline]
    pub fn pop(&mut self) -> Option<T> {
        if self.len == 0 {
            None
        } else {
            unsafe {
                self.len -= 1;
                Some(ptr::read(self.as_ptr().add(self.len)))
            }
        }
    }

    #[cfg_attr(silk_rustc, track_caller)]
    pub fn insert(&mut self, index: usize, element: T) {
        let len = self.len;
        if index > len {
            panic!("insertion index (is {index}) should be <= len (is {len})");
        }
        if len == self.capacity() {
            self.buf.reserve(len, 1);
        }
        unsafe {
            let p = self.as_mut_ptr().add(index);
            if index < len {
                ptr::copy(p, p.add(1), len - index);
            }
            ptr::write(p, element);
            self.len = len + 1;
        }
    }

    #[cfg_attr(silk_rustc, track_caller)]
    pub fn remove(&mut self, index: usize) -> T {
        let len = self.len;
        if index >= len {
            panic!("removal index (is {index}) should be < len (is {len})");
        }
        unsafe {
            let p = self.as_mut_ptr().add(index);
            let ret = ptr::read(p);
            ptr::copy(p.add(1), p, len - index - 1);
            self.len = len - 1;
            ret
        }
    }

    #[inline]
    pub fn swap_remove(&mut self, index: usize) -> T {
        let len = self.len;
        if index >= len {
            panic!("swap_remove index (is {index}) should be < len (is {len})");
        }
        unsafe {
            let value = ptr::read(self.as_ptr().add(index));
            let base = self.as_mut_ptr();
            ptr::copy(base.add(len - 1), base.add(index), 1);
            self.len = len - 1;
            value
        }
    }

    pub fn truncate(&mut self, len: usize) {
        if len >= self.len {
            return;
        }
        let remaining_len = self.len - len;
        unsafe {
            let s = ptr::slice_from_raw_parts_mut(self.as_mut_ptr().add(len), remaining_len);
            self.len = len;
            ptr::drop_in_place(s);
        }
    }

    #[inline]
    pub fn clear(&mut self) {
        self.truncate(0);
    }

    pub fn append(&mut self, other: &mut Self) {
        if other.is_empty() {
            return;
        }
        self.reserve(other.len);
        let len = self.len;
        let other_len = other.len;
        unsafe {
            ptr::copy_nonoverlapping(other.as_ptr(), self.as_mut_ptr().add(len), other_len);
            self.len = len + other_len;
            other.len = 0;
        }
    }

    #[cfg_attr(silk_rustc, track_caller)]
    pub fn split_off(&mut self, at: usize) -> Self {
        let len = self.len;
        if at > len {
            panic!("`at` split index (is {at}) should be <= len (is {len})");
        }
        let other_len = len - at;
        let mut other = Self::with_capacity(other_len);
        unsafe {
            self.len = at;
            ptr::copy_nonoverlapping(self.as_ptr().add(at), other.as_mut_ptr(), other_len);
            other.len = other_len;
        }
        other
    }

    pub fn retain<F>(&mut self, mut f: F)
    where
        F: FnMut(&T) -> bool,
    {
        self.retain_mut(|elem| f(elem));
    }

    pub fn retain_mut<F>(&mut self, mut f: F)
    where
        F: FnMut(&mut T) -> bool,
    {
        struct BackshiftOnDrop<'a, T> {
            v: &'a mut Vec<T>,
            processed_len: usize,
            deleted_cnt: usize,
            original_len: usize,
        }

        impl<T> Drop for BackshiftOnDrop<'_, T> {
            fn drop(&mut self) {
                if self.deleted_cnt > 0 {
                    unsafe {
                        let ptr = self.v.as_mut_ptr();
                        ptr::copy(
                            ptr.add(self.processed_len),
                            ptr.add(self.processed_len - self.deleted_cnt),
                            self.original_len - self.processed_len,
                        );
                    }
                }
                self.v.len = self.original_len - self.deleted_cnt;
            }
        }

        let original_len = self.len;
        self.len = 0;
        let mut g = BackshiftOnDrop {
            v: self,
            processed_len: 0,
            deleted_cnt: 0,
            original_len,
        };

        while g.processed_len < g.original_len {
            let cur = unsafe { g.v.as_mut_ptr().add(g.processed_len) };
            let keep = f(unsafe { &mut *cur });
            if !keep {
                g.processed_len += 1;
                g.deleted_cnt += 1;
                unsafe { ptr::drop_in_place(cur) };
            } else {
                if g.deleted_cnt > 0 {
                    unsafe {
                        let dst = g.v.as_mut_ptr().add(g.processed_len - g.deleted_cnt);
                        ptr::copy_nonoverlapping(cur, dst, 1);
                    }
                }
                g.processed_len += 1;
            }
        }
    }

    pub fn dedup(&mut self)
    where
        T: PartialEq,
    {
        self.dedup_by(|a, b| a == b);
    }

    pub fn dedup_by_key<F, K>(&mut self, mut key: F)
    where
        F: FnMut(&mut T) -> K,
        K: PartialEq,
    {
        self.dedup_by(|a, b| key(a) == key(b));
    }

    pub fn dedup_by<F>(&mut self, mut same_bucket: F)
    where
        F: FnMut(&mut T, &mut T) -> bool,
    {
        let len = self.len;
        if len <= 1 {
            return;
        }

        struct FillGapOnDrop<'a, T> {
            read: usize,
            write: usize,
            vec: &'a mut Vec<T>,
            orig_len: usize,
        }

        impl<T> Drop for FillGapOnDrop<'_, T> {
            fn drop(&mut self) {
                unsafe {
                    if self.read < self.orig_len && self.write < self.read {
                        let p = self.vec.as_mut_ptr();
                        ptr::copy(p.add(self.read), p.add(self.write), self.orig_len - self.read);
                    }
                    self.vec.len = self.orig_len - (self.read - self.write);
                }
            }
        }

        self.len = 0;
        let mut gap = FillGapOnDrop {
            read: 1,
            write: 1,
            vec: self,
            orig_len: len,
        };

        while gap.read < gap.orig_len {
            unsafe {
                let base = gap.vec.as_mut_ptr();
                let prev = &mut *base.add(gap.write - 1);
                let cur = &mut *base.add(gap.read);
                if same_bucket(cur, prev) {
                    gap.read += 1;
                    ptr::drop_in_place(cur);
                } else {
                    if gap.read != gap.write {
                        ptr::copy_nonoverlapping(base.add(gap.read), base.add(gap.write), 1);
                    }
                    gap.write += 1;
                    gap.read += 1;
                }
            }
        }
    }

    pub fn resize(&mut self, new_len: usize, value: T)
    where
        T: Clone,
    {
        let len = self.len;
        if new_len > len {
            let add = new_len - len;
            self.reserve(add);
            for _ in 0..(add - 1) {
                self.push(value.clone());
            }
            self.push(value);
        } else {
            self.truncate(new_len);
        }
    }

    pub fn resize_with<F>(&mut self, new_len: usize, mut f: F)
    where
        F: FnMut() -> T,
    {
        let len = self.len;
        if new_len > len {
            let add = new_len - len;
            self.reserve(add);
            for _ in 0..add {
                self.push(f());
            }
        } else {
            self.truncate(new_len);
        }
    }

    pub fn extend_from_slice(&mut self, other: &[T])
    where
        T: Clone,
    {
        self.reserve(other.len());
        for item in other {
            self.push(item.clone());
        }
    }

    pub fn extend_from_within<R>(&mut self, src: R)
    where
        T: Clone,
        R: RangeBounds<usize>,
    {
        let (start, end) = resolve_range(&src, self.len);
        let count = end - start;
        self.reserve(count);
        for i in start..end {
            let cloned = unsafe { (*self.as_ptr().add(i)).clone() };
            self.push(cloned);
        }
    }

    pub fn drain<R>(&mut self, range: R) -> Drain<'_, T>
    where
        R: RangeBounds<usize>,
    {
        let len = self.len;
        let (start, end) = resolve_range(&range, len);
        unsafe {
            self.len = start;
            let range_slice = core::slice::from_raw_parts_mut(self.as_mut_ptr().add(start), end - start);
            Drain {
                tail_start: end,
                tail_len: len - end,
                iter: range_slice.iter(),
                vec: NonNull::from(self),
            }
        }
    }

    pub fn splice<R, I>(&mut self, range: R, replace_with: I) -> Splice<'_, I::IntoIter>
    where
        R: RangeBounds<usize>,
        I: IntoIterator<Item = T>,
    {
        Splice {
            drain: self.drain(range),
            replace_with: replace_with.into_iter(),
        }
    }
}

#[cfg_attr(silk_rustc, track_caller)]
pub(crate) fn resolve_range<R: RangeBounds<usize>>(range: &R, len: usize) -> (usize, usize) {
    // rustc's `core::slice::range`.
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
    (start, end)
}

#[cold]
#[inline(never)]
#[cfg_attr(silk_rustc, track_caller)]
fn slice_index_fail(start: usize, end: usize, len: usize) -> ! {
    if start > len {
        panic!("range start index {start} out of range for slice of length {len}")
    }
    if end > len {
        panic!("range end index {end} out of range for slice of length {len}")
    }
    if start > end {
        panic!("slice index starts at {start} but ends at {end}")
    }
    panic!("range end index {end} out of range for slice of length {len}")
}

impl<#[cfg_attr(silk_rustc, may_dangle)] T> Drop for Vec<T> {
    fn drop(&mut self) {
        if self.len != 0 {
            unsafe {
                ptr::drop_in_place(ptr::slice_from_raw_parts_mut(self.as_mut_ptr(), self.len));
            }
        }
    }
}

impl<T, const N: usize> TryFrom<Vec<T>> for [T; N] {
    type Error = Vec<T>;

    fn try_from(mut vec: Vec<T>) -> Result<[T; N], Vec<T>> {
        if vec.len() != N {
            return Err(vec);
        }
        unsafe {
            // The items move into the array; the vector frees only its buffer.
            vec.set_len(0);
            Ok(ptr::read(vec.as_ptr() as *const [T; N]))
        }
    }
}

impl<T: Clone> Clone for Vec<T> {
    fn clone(&self) -> Self {
        let mut out = Vec::with_capacity(self.len);
        out.extend_from_slice(self.as_slice());
        out
    }

    fn clone_from(&mut self, source: &Self) {
        if self.len > source.len() {
            self.truncate(source.len());
        }
        let (init, tail) = source.split_at(self.len);
        for (dst, src) in self.iter_mut().zip(init.iter()) {
            dst.clone_from(src);
        }
        self.extend_from_slice(tail);
    }
}

impl<T> Default for Vec<T> {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Deref for Vec<T> {
    type Target = [T];

    #[inline]
    fn deref(&self) -> &[T] {
        self.as_slice()
    }
}

impl<T> DerefMut for Vec<T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut [T] {
        self.as_mut_slice()
    }
}

impl<T, I: SliceIndex<[T]>> Index<I> for Vec<T> {
    type Output = I::Output;

    #[inline]
    fn index(&self, index: I) -> &Self::Output {
        Index::index(&**self, index)
    }
}

impl<T, I: SliceIndex<[T]>> IndexMut<I> for Vec<T> {
    #[inline]
    fn index_mut(&mut self, index: I) -> &mut Self::Output {
        IndexMut::index_mut(&mut **self, index)
    }
}

impl<T: fmt::Debug> fmt::Debug for Vec<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, f)
    }
}

impl<T: PartialEq> PartialEq for Vec<T> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self[..] == other[..]
    }
}

impl<T: PartialEq> PartialEq<[T]> for Vec<T> {
    #[inline]
    fn eq(&self, other: &[T]) -> bool {
        &self[..] == other
    }
}

impl<T: PartialEq> PartialEq<&[T]> for Vec<T> {
    #[inline]
    fn eq(&self, other: &&[T]) -> bool {
        &self[..] == *other
    }
}

impl<T: PartialEq> PartialEq<&mut [T]> for Vec<T> {
    #[inline]
    fn eq(&self, other: &&mut [T]) -> bool {
        &self[..] == &**other
    }
}

impl<T: PartialEq> PartialEq<Vec<T>> for &[T] {
    #[inline]
    fn eq(&self, other: &Vec<T>) -> bool {
        *self == &other[..]
    }
}

impl<T: PartialEq> PartialEq<Vec<T>> for [T] {
    #[inline]
    fn eq(&self, other: &Vec<T>) -> bool {
        self == &other[..]
    }
}

impl<T: PartialEq, const N: usize> PartialEq<[T; N]> for Vec<T> {
    #[inline]
    fn eq(&self, other: &[T; N]) -> bool {
        &self[..] == &other[..]
    }
}

impl<T: PartialEq, const N: usize> PartialEq<&[T; N]> for Vec<T> {
    #[inline]
    fn eq(&self, other: &&[T; N]) -> bool {
        &self[..] == &other[..]
    }
}

impl<T: Eq> Eq for Vec<T> {}

impl<T: PartialOrd> PartialOrd for Vec<T> {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        PartialOrd::partial_cmp(&**self, &**other)
    }
}

impl<T: Ord> Ord for Vec<T> {
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering {
        Ord::cmp(&**self, &**other)
    }
}

impl<T: Hash> Hash for Vec<T> {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        Hash::hash(&**self, state);
    }
}

impl<T> AsRef<[T]> for Vec<T> {
    #[inline]
    fn as_ref(&self) -> &[T] {
        self
    }
}

impl<T> AsMut<[T]> for Vec<T> {
    #[inline]
    fn as_mut(&mut self) -> &mut [T] {
        self
    }
}

impl<T> AsRef<Vec<T>> for Vec<T> {
    #[inline]
    fn as_ref(&self) -> &Vec<T> {
        self
    }
}

impl<T> AsMut<Vec<T>> for Vec<T> {
    #[inline]
    fn as_mut(&mut self) -> &mut Vec<T> {
        self
    }
}

impl<T> Borrow<[T]> for Vec<T> {
    #[inline]
    fn borrow(&self) -> &[T] {
        self
    }
}

impl<T> BorrowMut<[T]> for Vec<T> {
    #[inline]
    fn borrow_mut(&mut self) -> &mut [T] {
        self
    }
}

impl<T: Clone> From<&[T]> for Vec<T> {
    fn from(s: &[T]) -> Self {
        let mut v = Self::with_capacity(s.len());
        v.extend_from_slice(s);
        v
    }
}

impl<T: Clone> From<&mut [T]> for Vec<T> {
    fn from(s: &mut [T]) -> Self {
        Self::from(&*s)
    }
}

impl<T, const N: usize> From<[T; N]> for Vec<T> {
    fn from(arr: [T; N]) -> Self {
        let arr = ManuallyDrop::new(arr);
        let mut v = Self::with_capacity(N);
        unsafe {
            ptr::copy_nonoverlapping(arr.as_ptr(), v.as_mut_ptr(), N);
            v.len = N;
        }
        v
    }
}

impl<T> From<Box<[T]>> for Vec<T> {
    fn from(b: Box<[T]>) -> Self {
        b.into_vec()
    }
}

impl From<&str> for Vec<u8> {
    #[inline]
    fn from(s: &str) -> Self {
        Self::from(s.as_bytes())
    }
}

impl From<crate::string::String> for Vec<u8> {
    #[inline]
    fn from(s: crate::string::String) -> Self {
        s.into_bytes()
    }
}

impl<T> FromIterator<T> for Vec<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        let iter = iter.into_iter();
        let (lower, _) = iter.size_hint();
        let mut v = Self::with_capacity(lower);
        for item in iter {
            v.push(item);
        }
        v
    }
}

impl<T> Extend<T> for Vec<T> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, iter: I) {
        let iter = iter.into_iter();
        let (lower, _) = iter.size_hint();
        self.reserve(lower);
        for item in iter {
            self.push(item);
        }
    }
}

impl<'a, T: Copy + 'a> Extend<&'a T> for Vec<T> {
    fn extend<I: IntoIterator<Item = &'a T>>(&mut self, iter: I) {
        let iter = iter.into_iter();
        let (lower, _) = iter.size_hint();
        self.reserve(lower);
        for &item in iter {
            self.push(item);
        }
    }
}

pub struct IntoIter<T> {
    buf: NonNull<u8>,
    cap: usize,
    ptr: *const T,
    end: *const T,
    _marker: PhantomData<T>,
}

unsafe impl<T: Send> Send for IntoIter<T> {}
unsafe impl<T: Sync> Sync for IntoIter<T> {}

impl<T> IntoIter<T> {
    #[inline]
    pub fn as_slice(&self) -> &[T] {
        let len = self.len();
        unsafe { core::slice::from_raw_parts(self.ptr, len) }
    }

    #[inline]
    pub fn as_mut_slice(&mut self) -> &mut [T] {
        let len = self.len();
        unsafe { core::slice::from_raw_parts_mut(self.ptr as *mut T, len) }
    }
}

impl<T> Iterator for IntoIter<T> {
    type Item = T;

    #[inline]
    fn next(&mut self) -> Option<T> {
        if self.ptr == self.end {
            None
        } else if mem::size_of::<T>() == 0 {
            self.ptr = (self.ptr as usize + 1) as *const T;
            unsafe { Some(ptr::read(NonNull::<T>::dangling().as_ptr())) }
        } else {
            unsafe {
                let old = self.ptr;
                self.ptr = self.ptr.add(1);
                Some(ptr::read(old))
            }
        }
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let len = self.len();
        (len, Some(len))
    }

    #[inline]
    fn count(self) -> usize {
        self.len()
    }
}

impl<T> DoubleEndedIterator for IntoIter<T> {
    #[inline]
    fn next_back(&mut self) -> Option<T> {
        if self.ptr == self.end {
            None
        } else if mem::size_of::<T>() == 0 {
            self.end = (self.end as usize - 1) as *const T;
            unsafe { Some(ptr::read(NonNull::<T>::dangling().as_ptr())) }
        } else {
            unsafe {
                self.end = self.end.sub(1);
                Some(ptr::read(self.end))
            }
        }
    }
}

impl<T> ExactSizeIterator for IntoIter<T> {
    #[inline]
    fn len(&self) -> usize {
        if mem::size_of::<T>() == 0 {
            (self.end as usize).wrapping_sub(self.ptr as usize)
        } else {
            unsafe { self.end.offset_from(self.ptr) as usize }
        }
    }
}

impl<T> FusedIterator for IntoIter<T> {}

impl<#[cfg_attr(silk_rustc, may_dangle)] T> Drop for IntoIter<T> {
    fn drop(&mut self) {
        struct DropDealloc<T> {
            buf: NonNull<u8>,
            cap: usize,
            _marker: PhantomData<T>,
        }
        impl<T> Drop for DropDealloc<T> {
            fn drop(&mut self) {
                crate::raw_vec::raw_dealloc_buf(
                    self.buf,
                    self.cap,
                    mem::size_of::<T>(),
                    mem::align_of::<T>(),
                );
            }
        }
        let _guard = DropDealloc::<T> {
            buf: self.buf,
            cap: self.cap,
            _marker: PhantomData,
        };
        let remaining = self.len();
        if remaining != 0 {
            unsafe {
                let slice_ptr = if mem::size_of::<T>() == 0 {
                    ptr::slice_from_raw_parts_mut(NonNull::<T>::dangling().as_ptr(), remaining)
                } else {
                    ptr::slice_from_raw_parts_mut(self.ptr as *mut T, remaining)
                };
                ptr::drop_in_place(slice_ptr);
            }
        }
    }
}

impl<T: Clone> Clone for IntoIter<T> {
    fn clone(&self) -> Self {
        Vec::from(self.as_slice()).into_iter()
    }
}

impl<T: fmt::Debug> fmt::Debug for IntoIter<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("IntoIter").field(&self.as_slice()).finish()
    }
}

impl<T> IntoIterator for Vec<T> {
    type Item = T;
    type IntoIter = IntoIter<T>;

    #[inline]
    fn into_iter(self) -> IntoIter<T> {
        let me = ManuallyDrop::new(self);
        let ptr = me.as_ptr();
        let len = me.len;
        let cap = if mem::size_of::<T>() == 0 {
            0
        } else {
            me.capacity()
        };
        let buf = unsafe { NonNull::new_unchecked(ptr as *mut u8) };
        let (begin, end) = if mem::size_of::<T>() == 0 {
            let p = NonNull::<T>::dangling().as_ptr() as *const T;
            (p, (p as usize + len) as *const T)
        } else {
            unsafe { (ptr, ptr.add(len)) }
        };
        IntoIter {
            buf,
            cap,
            ptr: begin,
            end,
            _marker: PhantomData,
        }
    }
}

impl<'a, T> IntoIterator for &'a Vec<T> {
    type Item = &'a T;
    type IntoIter = core::slice::Iter<'a, T>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<'a, T> IntoIterator for &'a mut Vec<T> {
    type Item = &'a mut T;
    type IntoIter = core::slice::IterMut<'a, T>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}

pub struct Drain<'a, T: 'a> {
    tail_start: usize,
    tail_len: usize,
    iter: core::slice::Iter<'a, T>,
    vec: NonNull<Vec<T>>,
}

unsafe impl<T: Sync> Sync for Drain<'_, T> {}
unsafe impl<T: Send> Send for Drain<'_, T> {}

impl<T> Drain<'_, T> {
    #[inline]
    pub fn as_slice(&self) -> &[T] {
        self.iter.as_slice()
    }

    pub fn keep_rest(self) {
        let mut this = ManuallyDrop::new(self);
        unsafe {
            let v = this.vec.as_mut();
            let start = v.len();
            let unyielded_len = this.iter.len();
            let unyielded_ptr = this.iter.as_slice().as_ptr();
            if unyielded_len > 0 {
                ptr::copy(unyielded_ptr, v.as_mut_ptr().add(start), unyielded_len);
            }
            let tail_len = this.tail_len;
            if tail_len > 0 && start + unyielded_len != this.tail_start {
                ptr::copy(
                    v.as_ptr().add(this.tail_start),
                    v.as_mut_ptr().add(start + unyielded_len),
                    tail_len,
                );
            }
            v.set_len(start + unyielded_len + tail_len);
        }
    }
}

impl<T> Iterator for Drain<'_, T> {
    type Item = T;

    #[inline]
    fn next(&mut self) -> Option<T> {
        self.iter.next().map(|elt| unsafe { ptr::read(elt) })
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.iter.size_hint()
    }
}

impl<T> DoubleEndedIterator for Drain<'_, T> {
    #[inline]
    fn next_back(&mut self) -> Option<T> {
        self.iter.next_back().map(|elt| unsafe { ptr::read(elt) })
    }
}

impl<T> ExactSizeIterator for Drain<'_, T> {
    #[inline]
    fn len(&self) -> usize {
        self.iter.len()
    }
}

impl<T> FusedIterator for Drain<'_, T> {}

impl<T> Drop for Drain<'_, T> {
    fn drop(&mut self) {
        struct DropGuard<'r, 'a, T>(&'r mut Drain<'a, T>);

        impl<'r, 'a, T> Drop for DropGuard<'r, 'a, T> {
            fn drop(&mut self) {
                if self.0.tail_len > 0 {
                    unsafe {
                        let source_vec = self.0.vec.as_mut();
                        let start = source_vec.len();
                        let tail = self.0.tail_start;
                        if tail != start {
                            let src = source_vec.as_ptr().add(tail);
                            let dst = source_vec.as_mut_ptr().add(start);
                            ptr::copy(src, dst, self.0.tail_len);
                        }
                        source_vec.set_len(start + self.0.tail_len);
                    }
                }
            }
        }

        let iter = mem::replace(&mut self.iter, [].iter());
        let drop_len = iter.len();
        let mut vec = self.vec;
        if mem::size_of::<T>() == 0 {
            unsafe {
                let source_vec = vec.as_mut();
                let start = source_vec.len();
                let tail_len = self.tail_len;
                source_vec.set_len(start + tail_len);
                let _ = drop_len;
            }
            for item in iter {
                drop(unsafe { ptr::read(item) });
            }
            return;
        }
        let guard = DropGuard(self);
        let slice_ptr = iter.as_slice().as_ptr() as *mut T;
        unsafe {
            ptr::drop_in_place(ptr::slice_from_raw_parts_mut(slice_ptr, drop_len));
        }
        drop(guard);
    }
}

impl<T: fmt::Debug> fmt::Debug for Drain<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Drain").field(&self.as_slice()).finish()
    }
}

pub struct Splice<'a, I: Iterator + 'a> {
    drain: Drain<'a, I::Item>,
    replace_with: I,
}

impl<I: Iterator> Iterator for Splice<'_, I> {
    type Item = I::Item;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        self.drain.next()
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.drain.size_hint()
    }
}

impl<I: Iterator> DoubleEndedIterator for Splice<'_, I> {
    #[inline]
    fn next_back(&mut self) -> Option<Self::Item> {
        self.drain.next_back()
    }
}

impl<I: Iterator> ExactSizeIterator for Splice<'_, I> {
    #[inline]
    fn len(&self) -> usize {
        self.drain.len()
    }
}

impl<I: Iterator> Drop for Splice<'_, I> {
    fn drop(&mut self) {
        self.drain.by_ref().for_each(drop);
        unsafe {
            if self.drain.tail_len == 0 {
                self.drain.vec.as_mut().extend(self.replace_with.by_ref());
                return;
            }
            // Fast path: try filling drained gap directly
            let fill_ok = self.fill_gap_fast();
            if !fill_ok {
                return;
            }
        }
        // Remaining items in `replace_with` didn't fit in the hole: collect tail or shift out.
        let mut rest: Vec<I::Item> = self.replace_with.by_ref().collect();
        if !rest.is_empty() {
            unsafe {
                let v = self.drain.vec.as_mut();
                let start = v.len();
                let tail_len = self.drain.tail_len;
                let tail_start = self.drain.tail_start;
                // Move tail to end after reserving space
                let needed_total = start + rest.len() + tail_len;
                if v.capacity() < needed_total {
                    // Temporarily shift tail down to `start`, reserve, then shift back up!
                    if tail_start != start {
                        ptr::copy(v.as_ptr().add(tail_start), v.as_mut_ptr().add(start), tail_len);
                    }
                    v.set_len(start + tail_len);
                    v.reserve(rest.len());
                    ptr::copy(v.as_ptr().add(start), v.as_mut_ptr().add(start + rest.len()), tail_len);
                    v.set_len(start);
                    self.drain.tail_start = start + rest.len();
                } else {
                    let new_tail_start = start + rest.len();
                    if tail_start != new_tail_start {
                        ptr::copy(v.as_ptr().add(tail_start), v.as_mut_ptr().add(new_tail_start), tail_len);
                        self.drain.tail_start = new_tail_start;
                    }
                }
                ptr::copy_nonoverlapping(rest.as_ptr(), v.as_mut_ptr().add(start), rest.len());
                v.set_len(start + rest.len());
                rest.set_len(0);
            }
        }
    }
}

impl<I: Iterator> Splice<'_, I> {
    unsafe fn fill_gap_fast(&mut self) -> bool {
        let v = unsafe { self.drain.vec.as_mut() };
        let mut len = v.len();
        let gap_end = self.drain.tail_start;
        while len < gap_end {
            if let Some(item) = self.replace_with.next() {
                unsafe {
                    ptr::write(v.as_mut_ptr().add(len), item);
                    len += 1;
                    v.set_len(len);
                }
            } else {
                return false;
            }
        }
        true
    }
}

pub fn make_oom(layout: crate::alloc::Layout) -> ! {
    handle_alloc_error(layout)
}
