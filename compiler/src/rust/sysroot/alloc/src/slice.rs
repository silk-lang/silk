pub use core::slice::*;

use core::borrow::Borrow;
use core::cmp::Ordering;
use core::mem::{self, ManuallyDrop};
use core::ptr;

use crate::boxed::Box;
use crate::string::String;
use crate::alloc::Allocator;
use crate::vec::Vec;

#[inline]
pub fn into_vec<T, A: Allocator>(b: Box<[T], A>) -> Vec<T, A> {
    let len = b.len();
    let (raw, alloc) = Box::into_raw_with_allocator(b);
    unsafe { Vec::from_raw_parts_in(raw as *mut T, len, len, alloc) }
}

#[inline]
pub fn to_vec<T: Clone>(s: &[T]) -> Vec<T> {
    Vec::from(s)
}

pub trait Join<Separator> {
    type Output;
    fn join(&self, sep: Separator) -> Self::Output;
}

pub trait Concat<Item: ?Sized> {
    type Output;
    fn concat(&self) -> Self::Output;
}

impl<T: Clone, V: Borrow<[T]>> Concat<T> for [V] {
    type Output = Vec<T>;

    fn concat(&self) -> Vec<T> {
        let mut total = 0usize;
        for s in self {
            total = total.saturating_add(s.borrow().len());
        }
        let mut out = Vec::with_capacity(total);
        for s in self {
            out.extend_from_slice(s.borrow());
        }
        out
    }
}

impl<T: Clone, V: Borrow<[T]>> Join<&T> for [V] {
    type Output = Vec<T>;

    fn join(&self, sep: &T) -> Vec<T> {
        if self.is_empty() {
            return Vec::new();
        }
        let mut total = self.len() - 1;
        for s in self {
            total = total.saturating_add(s.borrow().len());
        }
        let mut out = Vec::with_capacity(total);
        let mut first = true;
        for s in self {
            if !first {
                out.push(sep.clone());
            }
            first = false;
            out.extend_from_slice(s.borrow());
        }
        out
    }
}

impl<T: Clone, V: Borrow<[T]>> Join<&[T]> for [V] {
    type Output = Vec<T>;

    fn join(&self, sep: &[T]) -> Vec<T> {
        if self.is_empty() {
            return Vec::new();
        }
        let mut total = (self.len() - 1).saturating_mul(sep.len());
        for s in self {
            total = total.saturating_add(s.borrow().len());
        }
        let mut out = Vec::with_capacity(total);
        let mut first = true;
        for s in self {
            if !first {
                out.extend_from_slice(sep);
            }
            first = false;
            out.extend_from_slice(s.borrow());
        }
        out
    }
}

impl<S: Borrow<str>> Concat<str> for [S] {
    type Output = String;

    fn concat(&self) -> String {
        let mut total = 0usize;
        for s in self {
            total = total.saturating_add(s.borrow().len());
        }
        let mut out = String::with_capacity(total);
        for s in self {
            out.push_str(s.borrow());
        }
        out
    }
}

impl<S: Borrow<str>> Join<&str> for [S] {
    type Output = String;

    fn join(&self, sep: &str) -> String {
        if self.is_empty() {
            return String::new();
        }
        let mut total = (self.len() - 1).saturating_mul(sep.len());
        for s in self {
            total = total.saturating_add(s.borrow().len());
        }
        let mut out = String::with_capacity(total);
        let mut first = true;
        for s in self {
            if !first {
                out.push_str(sep);
            }
            first = false;
            out.push_str(s.borrow());
        }
        out
    }
}

/// Stable natural-run merge sort (Timsort-style) with O(n/2) scratch and panic-safe drop guard.
pub fn merge_sort<T, F>(v: &mut [T], mut is_less: F)
where
    F: FnMut(&T, &T) -> bool,
{
    let len = v.len();
    if len <= 1 || mem::size_of::<T>() == 0 {
        return;
    }

    const MAX_INSERTION: usize = 20;
    if len <= MAX_INSERTION {
        insertion_sort_shift_left(v, 1, &mut is_less);
        return;
    }

    let min_run = calc_min_run(len);
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut i = 0usize;

    while i < len {
        let mut run_len = count_run_and_reverse(&mut v[i..], &mut is_less);
        if run_len < min_run {
            let force = if i + min_run <= len { min_run } else { len - i };
            insertion_sort_shift_left(&mut v[i..i + force], run_len, &mut is_less);
            run_len = force;
        }
        runs.push((i, run_len));
        i += run_len;

        // Collapse invariant: keep run stack balanced
        while runs.len() >= 2 {
            let n = runs.len();
            let should_merge = if n >= 3 && runs[n - 3].1 <= runs[n - 2].1 + runs[n - 1].1 {
                true
            } else {
                runs[n - 2].1 <= runs[n - 1].1
            };
            if !should_merge {
                break;
            }
            if n >= 3 && runs[n - 3].1 < runs[n - 1].1 {
                let (s1, l1) = runs[n - 3];
                let (s2, l2) = runs[n - 2];
                merge_adjacent(&mut v[s1..s2 + l2], l1, &mut is_less);
                runs[n - 3] = (s1, l1 + l2);
                runs.remove(n - 2);
            } else {
                let (s1, l1) = runs[n - 2];
                let (s2, l2) = runs[n - 1];
                merge_adjacent(&mut v[s1..s2 + l2], l1, &mut is_less);
                runs[n - 2] = (s1, l1 + l2);
                runs.pop();
            }
        }
    }

    while runs.len() > 1 {
        let n = runs.len();
        let (s1, l1) = runs[n - 2];
        let (s2, l2) = runs[n - 1];
        merge_adjacent(&mut v[s1..s2 + l2], l1, &mut is_less);
        runs[n - 2] = (s1, l1 + l2);
        runs.pop();
    }
}

#[inline]
fn calc_min_run(mut n: usize) -> usize {
    let mut r = 0usize;
    while n >= 32 {
        r |= n & 1;
        n >>= 1;
    }
    n + r
}

fn count_run_and_reverse<T, F>(v: &mut [T], is_less: &mut F) -> usize
where
    F: FnMut(&T, &T) -> bool,
{
    let len = v.len();
    if len <= 1 {
        return len;
    }
    let mut end = 2usize;
    if is_less(&v[1], &v[0]) {
        while end < len && is_less(&v[end], &v[end - 1]) {
            end += 1;
        }
        v[..end].reverse();
    } else {
        while end < len && !is_less(&v[end], &v[end - 1]) {
            end += 1;
        }
    }
    end
}

fn insertion_sort_shift_left<T, F>(v: &mut [T], start: usize, is_less: &mut F)
where
    F: FnMut(&T, &T) -> bool,
{
    for i in start..v.len() {
        let mut j = i;
        while j > 0 && is_less(&v[j], &v[j - 1]) {
            v.swap(j, j - 1);
            j -= 1;
        }
    }
}

fn merge_adjacent<T, F>(v: &mut [T], mid: usize, is_less: &mut F)
where
    F: FnMut(&T, &T) -> bool,
{
    let len = v.len();
    if mid == 0 || mid == len {
        return;
    }
    if !is_less(&v[mid], &v[mid - 1]) {
        return;
    }

    if mid <= len - mid {
        // Copy left side [0..mid] to scratch
        let mut buf: Vec<ManuallyDrop<T>> = Vec::with_capacity(mid);
        unsafe {
            ptr::copy_nonoverlapping(v.as_ptr(), buf.as_mut_ptr() as *mut T, mid);
            struct MergeLoGuard<T> {
                src: *mut T,
                dst: *mut T,
                len: usize,
            }
            impl<T> Drop for MergeLoGuard<T> {
                fn drop(&mut self) {
                    if self.len > 0 {
                        unsafe {
                            ptr::copy_nonoverlapping(self.src, self.dst, self.len);
                        }
                    }
                }
            }

            let left_buf = buf.as_mut_ptr() as *mut T;
            let mut guard = MergeLoGuard {
                src: left_buf,
                dst: v.as_mut_ptr(),
                len: mid,
            };
            let mut right = v.as_ptr().add(mid);
            let right_end = v.as_ptr().add(len);

            while guard.len > 0 && right < right_end {
                if is_less(&*right, &*guard.src) {
                    ptr::copy_nonoverlapping(right, guard.dst, 1);
                    right = right.add(1);
                } else {
                    ptr::copy_nonoverlapping(guard.src, guard.dst, 1);
                    guard.src = guard.src.add(1);
                    guard.len -= 1;
                }
                guard.dst = guard.dst.add(1);
            }
            drop(guard);
        }
    } else {
        // Copy right side [mid..len] to scratch
        let rlen = len - mid;
        let mut buf: Vec<ManuallyDrop<T>> = Vec::with_capacity(rlen);
        unsafe {
            ptr::copy_nonoverlapping(v.as_ptr().add(mid), buf.as_mut_ptr() as *mut T, rlen);
            struct MergeHiGuard<T> {
                src_base: *mut T,
                len: usize,
                dst_end: *mut T,
            }
            impl<T> Drop for MergeHiGuard<T> {
                fn drop(&mut self) {
                    if self.len > 0 {
                        unsafe {
                            ptr::copy_nonoverlapping(
                                self.src_base,
                                self.dst_end.sub(self.len),
                                self.len,
                            );
                        }
                    }
                }
            }

            let right_buf = buf.as_mut_ptr() as *mut T;
            let mut guard = MergeHiGuard {
                src_base: right_buf,
                len: rlen,
                dst_end: v.as_mut_ptr().add(len),
            };
            let left_start = v.as_ptr();
            let mut left = v.as_ptr().add(mid);

            while guard.len > 0 && left > left_start {
                let l_elem = left.sub(1);
                let r_elem = guard.src_base.add(guard.len - 1);
                guard.dst_end = guard.dst_end.sub(1);
                if is_less(&*r_elem, &*l_elem) {
                    ptr::copy_nonoverlapping(l_elem, guard.dst_end, 1);
                    left = l_elem;
                } else {
                    ptr::copy_nonoverlapping(r_elem, guard.dst_end, 1);
                    guard.len -= 1;
                }
            }
            drop(guard);
        }
    }
}

#[inline]
pub fn sort<T: Ord>(v: &mut [T]) {
    merge_sort(v, |a, b| a.lt(b));
}

#[inline]
pub fn sort_by<T, F>(v: &mut [T], mut compare: F)
where
    F: FnMut(&T, &T) -> Ordering,
{
    merge_sort(v, |a, b| compare(a, b) == Ordering::Less);
}

#[inline]
pub fn sort_by_key<T, K, F>(v: &mut [T], mut f: F)
where
    F: FnMut(&T) -> K,
    K: Ord,
{
    merge_sort(v, |a, b| f(a).lt(&f(b)));
}

pub fn sort_by_cached_key<T, K, F>(v: &mut [T], mut f: F)
where
    F: FnMut(&T) -> K,
    K: Ord,
{
    let len = v.len();
    if len <= 1 {
        return;
    }
    let mut keys: Vec<(K, usize)> = Vec::with_capacity(len);
    for (idx, item) in v.iter().enumerate() {
        keys.push((f(item), idx));
    }
    sort_by(&mut keys, |a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let mut indices: Vec<usize> = keys.into_iter().map(|(_, idx)| idx).collect();
    for i in 0..len {
        let mut cur = i;
        while indices[cur] != cur {
            let next = indices[cur];
            indices[cur] = cur;
            if next == i {
                break;
            }
            v.swap(cur, next);
            cur = next;
        }
    }
}

#[cfg(silk_rustc)]
impl<T> [T] {
    #[inline]
    pub fn to_vec(&self) -> Vec<T>
    where
        T: Clone,
    {
        to_vec(self)
    }

    #[inline]
    pub fn into_vec<A: Allocator>(self: Box<Self, A>) -> Vec<T, A> {
        into_vec(self)
    }

    #[inline]
    pub fn concat<Item>(&self) -> <[T] as Concat<Item>>::Output
    where
        [T]: Concat<Item>,
        Item: ?Sized,
    {
        Concat::concat(self)
    }

    #[deprecated(since = "1.3.0", note = "renamed to join")]
    pub fn connect<Separator>(&self, sep: Separator) -> <[T] as Join<Separator>>::Output
    where
        [T]: Join<Separator>,
    {
        Join::join(self, sep)
    }

    #[inline]
    pub fn join<Separator>(&self, sep: Separator) -> <[T] as Join<Separator>>::Output
    where
        [T]: Join<Separator>,
    {
        Join::join(self, sep)
    }

    #[inline]
    pub fn sort(&mut self)
    where
        T: Ord,
    {
        sort(self);
    }

    #[inline]
    pub fn sort_by<F>(&mut self, compare: F)
    where
        F: FnMut(&T, &T) -> Ordering,
    {
        sort_by(self, compare);
    }

    #[inline]
    pub fn sort_by_key<K, F>(&mut self, f: F)
    where
        F: FnMut(&T) -> K,
        K: Ord,
    {
        sort_by_key(self, f);
    }

    #[inline]
    pub fn sort_by_cached_key<K, F>(&mut self, f: F)
    where
        F: FnMut(&T) -> K,
        K: Ord,
    {
        sort_by_cached_key(self, f);
    }

    pub fn repeat(&self, n: usize) -> Vec<T>
    where
        T: Copy,
    {
        if n == 0 || self.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::with_capacity(self.len().checked_mul(n).expect("capacity overflow"));
        for _ in 0..n {
            out.extend_from_slice(self);
        }
        out
    }
}

#[cfg(silk_rustc)]
impl [u8] {
    #[inline]
    pub fn to_ascii_uppercase(&self) -> Vec<u8> {
        let mut me = self.to_vec();
        me.make_ascii_uppercase();
        me
    }

    #[inline]
    pub fn to_ascii_lowercase(&self) -> Vec<u8> {
        let mut me = self.to_vec();
        me.make_ascii_lowercase();
        me
    }
}
