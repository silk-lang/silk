use core::cmp::Ordering;
use core::fmt;
use core::hash::{Hash, Hasher};
use core::iter::{FromIterator, FusedIterator};
use core::marker::PhantomData;
use core::mem::{self, ManuallyDrop};
use core::ops::{Index, IndexMut, RangeBounds};
use core::ptr;

use crate::collections::TryReserveError;
use crate::raw_vec::{unwrap_try_reserve, RawVec};
use crate::vec::{resolve_range, Vec};

mod more;

pub struct VecDeque<T> {
    // head is index of first element; len is number of elements; ring wraps modulo cap().
    head: usize,
    len: usize,
    buf: RawVec<T>,
}

unsafe impl<T: Send> Send for VecDeque<T> {}
unsafe impl<T: Sync> Sync for VecDeque<T> {}

impl<T> VecDeque<T> {
    #[inline]
    pub const fn new() -> Self {
        Self {
            head: 0,
            len: 0,
            buf: RawVec::new(),
        }
    }

    #[inline]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            head: 0,
            len: 0,
            buf: RawVec::with_capacity(capacity),
        }
    }

    #[inline]
    fn cap(&self) -> usize {
        if mem::size_of::<T>() == 0 {
            usize::MAX
        } else {
            self.buf.capacity(self.len)
        }
    }

    #[inline]
    pub fn capacity(&self) -> usize {
        self.cap()
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.len
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline]
    fn to_physical_idx(&self, idx: usize) -> usize {
        let cap = self.cap();
        if cap == 0 || mem::size_of::<T>() == 0 {
            return 0;
        }
        let sum = self.head + idx;
        if sum >= cap {
            sum - cap
        } else {
            sum
        }
    }

    #[inline]
    fn wrap_add(&self, idx: usize, add: usize) -> usize {
        let cap = self.cap();
        if cap == 0 {
            return 0;
        }
        let sum = idx + add;
        if sum >= cap {
            sum - cap
        } else {
            sum
        }
    }

    #[inline]
    fn wrap_sub(&self, idx: usize, sub: usize) -> usize {
        let cap = self.cap();
        if cap == 0 {
            return 0;
        }
        if idx >= sub {
            idx - sub
        } else {
            idx + cap - sub
        }
    }

    #[inline]
    unsafe fn buffer_read(&self, off: usize) -> T {
        unsafe { ptr::read(self.buf.ptr().add(off)) }
    }

    #[inline]
    unsafe fn buffer_write(&mut self, off: usize, value: T) {
        unsafe { ptr::write(self.buf.ptr().add(off), value) }
    }

    fn handle_capacity_increase(&mut self, old_cap: usize) {
        let new_cap = self.cap();
        if mem::size_of::<T>() == 0 || old_cap == 0 || new_cap <= old_cap {
            return;
        }
        // If wrapped around: [head..old_cap) and [0..tail)
        if self.head + self.len > old_cap {
            let head_len = old_cap - self.head;
            let tail_len = self.len - head_len;
            let ptr = self.buf.ptr();
            if tail_len <= new_cap - old_cap {
                // Move tail to follow head cleanly
                unsafe {
                    ptr::copy_nonoverlapping(ptr, ptr.add(old_cap), tail_len);
                }
            } else {
                // Move head to the end of new buffer
                let new_head = new_cap - head_len;
                unsafe {
                    ptr::copy(ptr.add(self.head), ptr.add(new_head), head_len);
                }
                self.head = new_head;
            }
        }
    }

    pub fn reserve(&mut self, additional: usize) {
        unwrap_try_reserve(self.try_reserve(additional));
    }

    pub fn try_reserve(&mut self, additional: usize) -> Result<(), TryReserveError> {
        let old_cap = self.cap();
        if additional <= old_cap.saturating_sub(self.len) {
            return Ok(());
        }
        self.buf.try_reserve(self.len, additional)?;
        self.handle_capacity_increase(old_cap);
        Ok(())
    }

    pub fn reserve_exact(&mut self, additional: usize) {
        unwrap_try_reserve(self.try_reserve_exact(additional));
    }

    pub fn try_reserve_exact(&mut self, additional: usize) -> Result<(), TryReserveError> {
        let old_cap = self.cap();
        if additional <= old_cap.saturating_sub(self.len) {
            return Ok(());
        }
        self.buf.try_reserve_exact(self.len, additional)?;
        self.handle_capacity_increase(old_cap);
        Ok(())
    }

    pub fn shrink_to_fit(&mut self) {
        self.shrink_to(0);
    }

    pub fn shrink_to(&mut self, min_capacity: usize) {
        if mem::size_of::<T>() == 0 {
            return;
        }
        let target = min_capacity.max(self.len);
        if target >= self.cap() {
            return;
        }
        self.make_contiguous();
        if self.head != 0 && self.len > 0 {
            unsafe {
                let p = self.buf.ptr();
                ptr::copy(p.add(self.head), p, self.len);
            }
            self.head = 0;
        } else if self.len == 0 {
            self.head = 0;
        }
        self.buf.shrink_to_fit(target);
    }

    pub fn make_contiguous(&mut self) -> &mut [T] {
        if mem::size_of::<T>() == 0 {
            self.head = 0;
            return unsafe { core::slice::from_raw_parts_mut(self.buf.ptr(), self.len) };
        }
        if self.len == 0 {
            self.head = 0;
            return &mut [];
        }
        let cap = self.cap();
        let ptr = self.buf.ptr();
        if self.head + self.len <= cap {
            return unsafe { core::slice::from_raw_parts_mut(ptr.add(self.head), self.len) };
        }
        let head_len = cap - self.head;
        let tail_len = self.len - head_len;
        let free = cap - self.len;
        unsafe {
            if free >= head_len {
                ptr::copy(ptr, ptr.add(head_len), tail_len);
                ptr::copy_nonoverlapping(ptr.add(self.head), ptr, head_len);
                self.head = 0;
            } else if free >= tail_len {
                let new_head = self.head - tail_len;
                ptr::copy(ptr.add(self.head), ptr.add(new_head), head_len);
                ptr::copy_nonoverlapping(ptr, ptr.add(new_head + head_len), tail_len);
                self.head = new_head;
            } else {
                // Rotate in-place
                core::slice::from_raw_parts_mut(ptr, cap).rotate_left(self.head);
                // Re-compact free gap if tail wrapped
                // After rotate_left(head): [head_elems.., free_gap.., tail_elems..]
                // Wait: rotate_left(head) on [tail(0..tail_len), free(tail_len..head), head(head..cap)]
                // yields [head(0..head_len), tail(head_len..head_len+tail_len), free(...)]!
                // That puts head followed directly by tail at index 0!
                self.head = 0;
            }
            core::slice::from_raw_parts_mut(ptr.add(self.head), self.len)
        }
    }

    pub fn as_slices(&self) -> (&[T], &[T]) {
        if mem::size_of::<T>() == 0 || self.len == 0 {
            let s = unsafe { core::slice::from_raw_parts(self.buf.ptr(), self.len) };
            return (s, &[]);
        }
        let cap = self.cap();
        let ptr = self.buf.ptr();
        if self.head + self.len <= cap {
            let s = unsafe { core::slice::from_raw_parts(ptr.add(self.head), self.len) };
            (s, &[])
        } else {
            let first_len = cap - self.head;
            let second_len = self.len - first_len;
            unsafe {
                (
                    core::slice::from_raw_parts(ptr.add(self.head), first_len),
                    core::slice::from_raw_parts(ptr, second_len),
                )
            }
        }
    }

    pub fn as_mut_slices(&mut self) -> (&mut [T], &mut [T]) {
        if mem::size_of::<T>() == 0 || self.len == 0 {
            let s = unsafe { core::slice::from_raw_parts_mut(self.buf.ptr(), self.len) };
            return (s, &mut []);
        }
        let cap = self.cap();
        let ptr = self.buf.ptr();
        if self.head + self.len <= cap {
            let s = unsafe { core::slice::from_raw_parts_mut(ptr.add(self.head), self.len) };
            (s, &mut [])
        } else {
            let first_len = cap - self.head;
            let second_len = self.len - first_len;
            unsafe {
                (
                    core::slice::from_raw_parts_mut(ptr.add(self.head), first_len),
                    core::slice::from_raw_parts_mut(ptr, second_len),
                )
            }
        }
    }

    #[inline]
    pub fn get(&self, index: usize) -> Option<&T> {
        if index < self.len {
            let idx = self.to_physical_idx(index);
            unsafe { Some(&*self.buf.ptr().add(idx)) }
        } else {
            None
        }
    }

    #[inline]
    pub fn get_mut(&mut self, index: usize) -> Option<&mut T> {
        if index < self.len {
            let idx = self.to_physical_idx(index);
            unsafe { Some(&mut *self.buf.ptr().add(idx)) }
        } else {
            None
        }
    }

    #[inline]
    pub fn swap(&mut self, i: usize, j: usize) {
        assert!(i < self.len());
        assert!(j < self.len());
        if i == j {
            return;
        }
        let pi = self.to_physical_idx(i);
        let pj = self.to_physical_idx(j);
        unsafe {
            let p = self.buf.ptr();
            ptr::swap(p.add(pi), p.add(pj));
        }
    }

    #[inline]
    pub fn front(&self) -> Option<&T> {
        self.get(0)
    }

    #[inline]
    pub fn front_mut(&mut self) -> Option<&mut T> {
        self.get_mut(0)
    }

    #[inline]
    pub fn back(&self) -> Option<&T> {
        if self.len == 0 {
            None
        } else {
            self.get(self.len - 1)
        }
    }

    #[inline]
    pub fn back_mut(&mut self) -> Option<&mut T> {
        if self.len == 0 {
            None
        } else {
            self.get_mut(self.len - 1)
        }
    }

    pub fn push_front(&mut self, value: T) {
        if self.len == self.cap() {
            self.reserve(1);
        }
        self.head = self.wrap_sub(self.head, 1);
        let h = self.head;
        unsafe {
            self.buffer_write(h, value);
        }
        self.len += 1;
    }

    pub fn push_back(&mut self, value: T) {
        if self.len == self.cap() {
            self.reserve(1);
        }
        let idx = self.to_physical_idx(self.len);
        unsafe {
            self.buffer_write(idx, value);
        }
        self.len += 1;
    }

    pub fn pop_front(&mut self) -> Option<T> {
        if self.len == 0 {
            None
        } else {
            let h = self.head;
            self.head = self.wrap_add(self.head, 1);
            self.len -= 1;
            unsafe { Some(self.buffer_read(h)) }
        }
    }

    pub fn pop_back(&mut self) -> Option<T> {
        if self.len == 0 {
            None
        } else {
            self.len -= 1;
            let idx = self.to_physical_idx(self.len);
            unsafe { Some(self.buffer_read(idx)) }
        }
    }

    pub fn insert(&mut self, index: usize, value: T) {
        assert!(index <= self.len, "index out of bounds");
        if self.len == self.cap() {
            self.reserve(1);
        }
        if index == 0 {
            self.push_front(value);
            return;
        }
        if index == self.len {
            self.push_back(value);
            return;
        }
        // Move the shorter side
        let len = self.len;
        if index <= len - index {
            let new_head = self.wrap_sub(self.head, 1);
            for i in 0..index {
                let dst = self.wrap_add(new_head, i);
                let src = self.wrap_add(self.head, i);
                unsafe {
                    let v = self.buffer_read(src);
                    self.buffer_write(dst, v);
                }
            }
            self.head = new_head;
            let pos = self.to_physical_idx(index);
            unsafe {
                self.buffer_write(pos, value);
            }
        } else {
            for i in (index..len).rev() {
                let src = self.to_physical_idx(i);
                let dst = self.to_physical_idx(i + 1);
                unsafe {
                    let v = self.buffer_read(src);
                    self.buffer_write(dst, v);
                }
            }
            let pos = self.to_physical_idx(index);
            unsafe {
                self.buffer_write(pos, value);
            }
        }
        self.len += 1;
    }

    pub fn remove(&mut self, index: usize) -> Option<T> {
        if index >= self.len {
            return None;
        }
        if index == 0 {
            return self.pop_front();
        }
        if index == self.len - 1 {
            return self.pop_back();
        }
        let pos = self.to_physical_idx(index);
        let removed = unsafe { self.buffer_read(pos) };
        if index <= self.len - index - 1 {
            for i in (0..index).rev() {
                let src = self.to_physical_idx(i);
                let dst = self.to_physical_idx(i + 1);
                unsafe {
                    let v = self.buffer_read(src);
                    self.buffer_write(dst, v);
                }
            }
            self.head = self.wrap_add(self.head, 1);
        } else {
            for i in (index + 1)..self.len {
                let src = self.to_physical_idx(i);
                let dst = self.to_physical_idx(i - 1);
                unsafe {
                    let v = self.buffer_read(src);
                    self.buffer_write(dst, v);
                }
            }
        }
        self.len -= 1;
        Some(removed)
    }

    pub fn swap_remove_front(&mut self, index: usize) -> Option<T> {
        if index >= self.len {
            return None;
        }
        self.swap(0, index);
        self.pop_front()
    }

    pub fn swap_remove_back(&mut self, index: usize) -> Option<T> {
        if index >= self.len {
            return None;
        }
        let last = self.len - 1;
        self.swap(index, last);
        self.pop_back()
    }

    pub fn truncate(&mut self, len: usize) {
        while self.len > len {
            let _ = self.pop_back();
        }
    }

    #[inline]
    pub fn clear(&mut self) {
        self.truncate(0);
        self.head = 0;
    }

    pub fn rotate_left(&mut self, n: usize) {
        assert!(n <= self.len());
        let k = n;
        let len = self.len;
        if k == 0 || k == len {
            return;
        }
        if len == self.cap() && mem::size_of::<T>() != 0 {
            self.head = self.wrap_add(self.head, k);
            return;
        }
        if k <= len - k {
            for _ in 0..k {
                if let Some(v) = self.pop_front() {
                    self.push_back(v);
                }
            }
        } else {
            for _ in 0..(len - k) {
                if let Some(v) = self.pop_back() {
                    self.push_front(v);
                }
            }
        }
    }

    pub fn rotate_right(&mut self, n: usize) {
        assert!(n <= self.len());
        self.rotate_left(self.len - n);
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
        let len = self.len;
        let mut idx = 0usize;
        let mut cur = 0usize;
        while idx < len {
            let keep = {
                let elem = self.get_mut(cur).unwrap();
                f(elem)
            };
            if keep {
                cur += 1;
            } else {
                let _ = self.remove(cur);
            }
            idx += 1;
        }
    }

    pub fn contains(&self, x: &T) -> bool
    where
        T: PartialEq,
    {
        let (a, b) = self.as_slices();
        a.contains(x) || b.contains(x)
    }

    pub fn binary_search(&self, x: &T) -> Result<usize, usize>
    where
        T: Ord,
    {
        self.binary_search_by(|p| p.cmp(x))
    }

    pub fn binary_search_by<'a, F>(&'a self, mut f: F) -> Result<usize, usize>
    where
        F: FnMut(&'a T) -> Ordering,
    {
        let mut size = self.len;
        let mut base = 0usize;
        while size > 0 {
            let half = size / 2;
            let mid = base + half;
            let cmp = f(self.get(mid).unwrap());
            base = if cmp == Ordering::Greater { base } else { mid };
            if cmp == Ordering::Equal {
                return Ok(mid);
            }
            if cmp == Ordering::Less {
                base = mid + 1;
                size -= half + 1;
            } else {
                size = half;
            }
        }
        Err(base)
    }

    pub fn split_off(&mut self, at: usize) -> Self {
        assert!(at <= self.len, "`at` out of bounds");
        let other_len = self.len - at;
        let mut other = Self::with_capacity(other_len);
        while self.len > at {
            other.push_front(self.pop_back().unwrap());
        }
        other
    }

    pub fn append(&mut self, other: &mut Self) {
        self.reserve(other.len);
        while let Some(v) = other.pop_front() {
            self.push_back(v);
        }
    }

    #[inline]
    pub fn iter(&self) -> Iter<'_, T> {
        let (a, b) = self.as_slices();
        Iter {
            i1: a.iter(),
            i2: b.iter(),
        }
    }

    #[inline]
    pub fn iter_mut(&mut self) -> IterMut<'_, T> {
        let (a, b) = self.as_mut_slices();
        IterMut {
            i1: a.iter_mut(),
            i2: b.iter_mut(),
        }
    }

    pub fn drain<R>(&mut self, range: R) -> Drain<'_, T>
    where
        R: RangeBounds<usize>,
    {
        let (start, end) = resolve_range(&range, self.len);
        let old_len = self.len;
        // A drain that is leaked loses what follows, but no element is seen twice.
        self.len = start;
        Drain {
            deque: core::ptr::NonNull::from(self),
            start,
            next: start,
            next_back: end,
            tail_start: end,
            tail_len: old_len - end,
            _marker: PhantomData,
        }
    }
}

impl<#[cfg_attr(silk_rustc, may_dangle)] T> Drop for VecDeque<T> {
    fn drop(&mut self) {
        struct DeallocDefer;
        let _d = DeallocDefer;
        self.clear();
    }
}

impl<T: Clone> Clone for VecDeque<T> {
    fn clone(&self) -> Self {
        let mut out = Self::with_capacity(self.len);
        for item in self.iter() {
            out.push_back(item.clone());
        }
        out
    }
}

impl<T> Default for VecDeque<T> {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Index<usize> for VecDeque<T> {
    type Output = T;

    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    fn index(&self, index: usize) -> &T {
        self.get(index).expect("out of bounds access")
    }
}

impl<T> IndexMut<usize> for VecDeque<T> {
    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    fn index_mut(&mut self, index: usize) -> &mut T {
        self.get_mut(index).expect("out of bounds access")
    }
}

impl<T: fmt::Debug> fmt::Debug for VecDeque<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

impl<T: PartialEq> PartialEq for VecDeque<T> {
    fn eq(&self, other: &Self) -> bool {
        if self.len != other.len {
            return false;
        }
        self.iter().eq(other.iter())
    }
}

impl<T: Eq> Eq for VecDeque<T> {}

impl<T: PartialOrd> PartialOrd for VecDeque<T> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        self.iter().partial_cmp(other.iter())
    }
}

impl<T: Ord> Ord for VecDeque<T> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.iter().cmp(other.iter())
    }
}

impl<T: Hash> Hash for VecDeque<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.len.hash(state);
        for item in self {
            item.hash(state);
        }
    }
}

impl<T> From<Vec<T>> for VecDeque<T> {
    fn from(v: Vec<T>) -> Self {
        let (ptr, len, cap) = v.into_raw_parts();
        Self {
            head: 0,
            len,
            buf: unsafe { RawVec::from_raw_parts(ptr, cap) },
        }
    }
}

impl<T> From<VecDeque<T>> for Vec<T> {
    fn from(mut d: VecDeque<T>) -> Self {
        d.make_contiguous();
        let len = d.len;
        let cap = d.cap();
        let head = d.head;
        let ptr = d.buf.ptr();
        if head != 0 && len > 0 && mem::size_of::<T>() != 0 {
            unsafe {
                ptr::copy(ptr.add(head), ptr, len);
            }
        }
        let me = ManuallyDrop::new(d);
        let _ = &me;
        unsafe { Vec::from_raw_parts(ptr, len, if mem::size_of::<T>() == 0 { 0 } else { cap }) }
    }
}

impl<T, const N: usize> From<[T; N]> for VecDeque<T> {
    fn from(arr: [T; N]) -> Self {
        Self::from(Vec::from(arr))
    }
}

impl<T> FromIterator<T> for VecDeque<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        let iter = iter.into_iter();
        let (lower, _) = iter.size_hint();
        let mut d = Self::with_capacity(lower);
        d.extend(iter);
        d
    }
}

impl<T> Extend<T> for VecDeque<T> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, iter: I) {
        let iter = iter.into_iter();
        let (lower, _) = iter.size_hint();
        self.reserve(lower);
        for item in iter {
            self.push_back(item);
        }
    }
}

impl<'a, T: Copy + 'a> Extend<&'a T> for VecDeque<T> {
    fn extend<I: IntoIterator<Item = &'a T>>(&mut self, iter: I) {
        for &item in iter {
            self.push_back(item);
        }
    }
}

pub struct Iter<'a, T: 'a> {
    i1: core::slice::Iter<'a, T>,
    i2: core::slice::Iter<'a, T>,
}

impl<'a, T> Iterator for Iter<'a, T> {
    type Item = &'a T;

    #[inline]
    fn next(&mut self) -> Option<&'a T> {
        match self.i1.next() {
            Some(v) => Some(v),
            None => {
                mem::swap(&mut self.i1, &mut self.i2);
                self.i1.next()
            }
        }
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let len = self.len();
        (len, Some(len))
    }
}

impl<'a, T> DoubleEndedIterator for Iter<'a, T> {
    #[inline]
    fn next_back(&mut self) -> Option<&'a T> {
        match self.i2.next_back() {
            Some(v) => Some(v),
            None => {
                mem::swap(&mut self.i1, &mut self.i2);
                self.i2.next_back()
            }
        }
    }
}

impl<T> ExactSizeIterator for Iter<'_, T> {
    #[inline]
    fn len(&self) -> usize {
        self.i1.len() + self.i2.len()
    }
}

impl<T> FusedIterator for Iter<'_, T> {}

impl<T> Clone for Iter<'_, T> {
    fn clone(&self) -> Self {
        Self {
            i1: self.i1.clone(),
            i2: self.i2.clone(),
        }
    }
}

pub struct IterMut<'a, T: 'a> {
    i1: core::slice::IterMut<'a, T>,
    i2: core::slice::IterMut<'a, T>,
}

impl<'a, T> Iterator for IterMut<'a, T> {
    type Item = &'a mut T;

    #[inline]
    fn next(&mut self) -> Option<&'a mut T> {
        match self.i1.next() {
            Some(v) => Some(v),
            None => {
                mem::swap(&mut self.i1, &mut self.i2);
                self.i1.next()
            }
        }
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let len = self.len();
        (len, Some(len))
    }
}

impl<'a, T> DoubleEndedIterator for IterMut<'a, T> {
    #[inline]
    fn next_back(&mut self) -> Option<&'a mut T> {
        match self.i2.next_back() {
            Some(v) => Some(v),
            None => {
                mem::swap(&mut self.i1, &mut self.i2);
                self.i2.next_back()
            }
        }
    }
}

impl<T> ExactSizeIterator for IterMut<'_, T> {
    #[inline]
    fn len(&self) -> usize {
        self.i1.len() + self.i2.len()
    }
}

impl<T> FusedIterator for IterMut<'_, T> {}

pub struct IntoIter<T> {
    inner: VecDeque<T>,
}

impl<T> Iterator for IntoIter<T> {
    type Item = T;

    #[inline]
    fn next(&mut self) -> Option<T> {
        self.inner.pop_front()
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let len = self.inner.len();
        (len, Some(len))
    }
}

impl<T> DoubleEndedIterator for IntoIter<T> {
    #[inline]
    fn next_back(&mut self) -> Option<T> {
        self.inner.pop_back()
    }
}

impl<T> ExactSizeIterator for IntoIter<T> {
    #[inline]
    fn len(&self) -> usize {
        self.inner.len()
    }
}

impl<T> FusedIterator for IntoIter<T> {}

impl<T: Clone> Clone for IntoIter<T> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

impl<T: fmt::Debug> fmt::Debug for IntoIter<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("IntoIter").field(&self.inner).finish()
    }
}

impl<T> IntoIterator for VecDeque<T> {
    type Item = T;
    type IntoIter = IntoIter<T>;

    #[inline]
    fn into_iter(self) -> IntoIter<T> {
        IntoIter { inner: self }
    }
}

impl<'a, T> IntoIterator for &'a VecDeque<T> {
    type Item = &'a T;
    type IntoIter = Iter<'a, T>;

    #[inline]
    fn into_iter(self) -> Iter<'a, T> {
        self.iter()
    }
}

impl<'a, T> IntoIterator for &'a mut VecDeque<T> {
    type Item = &'a mut T;
    type IntoIter = IterMut<'a, T>;

    #[inline]
    fn into_iter(self) -> IterMut<'a, T> {
        self.iter_mut()
    }
}

pub struct Drain<'a, T: 'a> {
    deque: core::ptr::NonNull<VecDeque<T>>,
    /// Where the drained range began.
    start: usize,
    next: usize,
    next_back: usize,
    tail_start: usize,
    tail_len: usize,
    _marker: PhantomData<&'a mut T>,
}

unsafe impl<T: Send> Send for Drain<'_, T> {}
unsafe impl<T: Sync> Sync for Drain<'_, T> {}

impl<T> Iterator for Drain<'_, T> {
    type Item = T;

    #[inline]
    fn next(&mut self) -> Option<T> {
        if self.next == self.next_back {
            return None;
        }
        let i = self.next;
        self.next += 1;
        unsafe {
            let d = self.deque.as_ref();
            Some(d.buffer_read(d.to_physical_idx(i)))
        }
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let n = self.next_back - self.next;
        (n, Some(n))
    }
}

impl<T> DoubleEndedIterator for Drain<'_, T> {
    #[inline]
    fn next_back(&mut self) -> Option<T> {
        if self.next == self.next_back {
            return None;
        }
        self.next_back -= 1;
        unsafe {
            let d = self.deque.as_ref();
            Some(d.buffer_read(d.to_physical_idx(self.next_back)))
        }
    }
}

impl<T> ExactSizeIterator for Drain<'_, T> {
    #[inline]
    fn len(&self) -> usize {
        self.next_back - self.next
    }
}

impl<T> FusedIterator for Drain<'_, T> {}

impl<T> Drop for Drain<'_, T> {
    fn drop(&mut self) {
        /// Closes the gap, also when the drop of an element panics.
        struct Guard<'r, 'a, T>(&'r mut Drain<'a, T>);
        impl<T> Drop for Guard<'_, '_, T> {
            fn drop(&mut self) {
                let (start, tail_start, tail_len) =
                    (self.0.start, self.0.tail_start, self.0.tail_len);
                let gap = tail_start - start;
                unsafe {
                    let d = self.0.deque.as_mut();
                    let base = d.buf.ptr();
                    if start <= tail_len {
                        // The front part moves up to the tail.
                        for i in (0..start).rev() {
                            let (from, to) = (d.to_physical_idx(i), d.to_physical_idx(i + gap));
                            ptr::copy(base.add(from), base.add(to), 1);
                        }
                        d.head = if start + tail_len == 0 {
                            0
                        } else {
                            d.to_physical_idx(gap)
                        };
                    } else {
                        for i in 0..tail_len {
                            let from = d.to_physical_idx(tail_start + i);
                            let to = d.to_physical_idx(start + i);
                            ptr::copy(base.add(from), base.add(to), 1);
                        }
                    }
                    d.len = start + tail_len;
                }
            }
        }
        let guard = Guard(self);
        while let Some(x) = guard.0.next() {
            drop(x);
        }
    }
}
