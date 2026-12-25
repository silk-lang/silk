//! Slices as arrays: chunks and windows of a fixed size, and runs of related elements.

use crate::clone::Clone;
use crate::fmt;
use crate::iter::{DoubleEndedIterator, ExactSizeIterator, FusedIterator, Iterator};
use crate::mem;
use crate::ops::FnMut;
use crate::option::Option::{self, None, Some};

use super::{from_raw_parts, from_raw_parts_mut};

impl<T> [T] {
    /// The first `N` elements as an array.
    #[inline]
    pub const fn first_chunk<const N: usize>(&self) -> Option<&[T; N]> {
        if self.len() < N {
            None
        } else {
            Some(unsafe { &*(self.as_ptr() as *const [T; N]) })
        }
    }

    /// The first `N` elements as a mutable array.
    #[inline]
    pub const fn first_chunk_mut<const N: usize>(&mut self) -> Option<&mut [T; N]> {
        if self.len() < N {
            None
        } else {
            Some(unsafe { &mut *(self.as_mut_ptr() as *mut [T; N]) })
        }
    }

    /// The first `N` elements as an array, and the rest.
    #[inline]
    pub const fn split_first_chunk<const N: usize>(&self) -> Option<(&[T; N], &[T])> {
        if self.len() < N {
            return None;
        }
        let p = self.as_ptr();
        Some(unsafe { (&*(p as *const [T; N]), from_raw_parts(p.add(N), self.len() - N)) })
    }

    /// The first `N` elements as a mutable array, and the rest.
    #[inline]
    pub const fn split_first_chunk_mut<const N: usize>(&mut self) -> Option<(&mut [T; N], &mut [T])> {
        if self.len() < N {
            return None;
        }
        let len = self.len();
        let p = self.as_mut_ptr();
        Some(unsafe { (&mut *(p as *mut [T; N]), from_raw_parts_mut(p.add(N), len - N)) })
    }

    /// The elements before the last `N`, and the last `N` as an array.
    #[inline]
    pub const fn split_last_chunk<const N: usize>(&self) -> Option<(&[T], &[T; N])> {
        if self.len() < N {
            return None;
        }
        let mid = self.len() - N;
        let p = self.as_ptr();
        Some(unsafe { (from_raw_parts(p, mid), &*(p.add(mid) as *const [T; N])) })
    }

    /// The elements before the last `N`, and the last `N` as a mutable array.
    #[inline]
    pub const fn split_last_chunk_mut<const N: usize>(&mut self) -> Option<(&mut [T], &mut [T; N])> {
        if self.len() < N {
            return None;
        }
        let mid = self.len() - N;
        let p = self.as_mut_ptr();
        Some(unsafe { (from_raw_parts_mut(p, mid), &mut *(p.add(mid) as *mut [T; N])) })
    }

    /// The last `N` elements as an array.
    #[inline]
    pub const fn last_chunk<const N: usize>(&self) -> Option<&[T; N]> {
        if self.len() < N {
            None
        } else {
            Some(unsafe { &*(self.as_ptr().add(self.len() - N) as *const [T; N]) })
        }
    }

    /// The last `N` elements as a mutable array.
    #[inline]
    pub const fn last_chunk_mut<const N: usize>(&mut self) -> Option<&mut [T; N]> {
        if self.len() < N {
            None
        } else {
            let at = self.len() - N;
            Some(unsafe { &mut *(self.as_mut_ptr().add(at) as *mut [T; N]) })
        }
    }

    /// The slice as an array, if it has exactly `N` elements.
    #[inline]
    pub const fn as_array<const N: usize>(&self) -> Option<&[T; N]> {
        if self.len() == N {
            Some(unsafe { &*(self.as_ptr() as *const [T; N]) })
        } else {
            None
        }
    }

    /// The slice as a mutable array, if it has exactly `N` elements.
    #[inline]
    pub const fn as_mut_array<const N: usize>(&mut self) -> Option<&mut [T; N]> {
        if self.len() == N {
            Some(unsafe { &mut *(self.as_mut_ptr() as *mut [T; N]) })
        } else {
            None
        }
    }

    /// The slice as arrays of `N` elements, assuming that nothing remains.
    #[inline]
    pub const unsafe fn as_chunks_unchecked<const N: usize>(&self) -> &[[T; N]] {
        from_raw_parts(self.as_ptr() as *const [T; N], self.len() / N)
    }

    /// The mutable slice as arrays of `N` elements, assuming that nothing remains.
    #[inline]
    pub const unsafe fn as_chunks_unchecked_mut<const N: usize>(&mut self) -> &mut [[T; N]] {
        let count = self.len() / N;
        from_raw_parts_mut(self.as_mut_ptr() as *mut [T; N], count)
    }

    /// The slice as arrays of `N` elements from the start, and what remains at the end.
    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    pub const fn as_chunks<const N: usize>(&self) -> (&[[T; N]], &[T]) {
        if N == 0 {
            crate::panicking::panic("chunk size must be non-zero");
        }
        let (whole, rest) = self.split_at(self.len() / N * N);
        (unsafe { whole.as_chunks_unchecked() }, rest)
    }

    /// What remains at the start, and the slice as arrays of `N` elements up to the end.
    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    pub const fn as_rchunks<const N: usize>(&self) -> (&[T], &[[T; N]]) {
        if N == 0 {
            crate::panicking::panic("chunk size must be non-zero");
        }
        let (rest, whole) = self.split_at(self.len() % N);
        (rest, unsafe { whole.as_chunks_unchecked() })
    }

    /// The mutable slice as arrays of `N` elements from the start, and what remains at the end.
    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    pub const fn as_chunks_mut<const N: usize>(&mut self) -> (&mut [[T; N]], &mut [T]) {
        if N == 0 {
            crate::panicking::panic("chunk size must be non-zero");
        }
        let at = self.len() / N * N;
        let (whole, rest) = self.split_at_mut(at);
        (unsafe { whole.as_chunks_unchecked_mut() }, rest)
    }

    /// What remains at the start, and the mutable slice as arrays of `N` elements up to the end.
    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    pub const fn as_rchunks_mut<const N: usize>(&mut self) -> (&mut [T], &mut [[T; N]]) {
        if N == 0 {
            crate::panicking::panic("chunk size must be non-zero");
        }
        let at = self.len() % N;
        let (rest, whole) = self.split_at_mut(at);
        (rest, unsafe { whole.as_chunks_unchecked_mut() })
    }

    /// The windows of `N` elements, as arrays.
    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    pub fn array_windows<const N: usize>(&self) -> ArrayWindows<'_, T, N> {
        if N == 0 {
            crate::panicking::panic("window size must be non-zero");
        }
        ArrayWindows { v: self }
    }

    /// The longest runs in which `pred` holds for all neighbors.
    #[inline]
    pub fn chunk_by<F: FnMut(&T, &T) -> bool>(&self, pred: F) -> ChunkBy<'_, T, F> {
        ChunkBy { slice: self, pred }
    }

    /// The longest runs in which `pred` holds for all neighbors, for writing.
    #[inline]
    pub fn chunk_by_mut<F: FnMut(&T, &T) -> bool>(&mut self, pred: F) -> ChunkByMut<'_, T, F> {
        ChunkByMut { slice: self, pred }
    }
}

impl<T, const N: usize> [[T; N]] {
    /// The elements of all arrays as one slice.
    #[cfg_attr(silk_rustc, track_caller)]
    pub const fn as_flattened(&self) -> &[T] {
        unsafe { from_raw_parts(self.as_ptr() as *const T, flat_len::<T, N>(self.len())) }
    }

    /// The elements of all arrays as one mutable slice.
    #[cfg_attr(silk_rustc, track_caller)]
    pub const fn as_flattened_mut(&mut self) -> &mut [T] {
        let len = flat_len::<T, N>(self.len());
        unsafe { from_raw_parts_mut(self.as_mut_ptr() as *mut T, len) }
    }
}

#[cfg_attr(silk_rustc, track_caller)]
const fn flat_len<T, const N: usize>(rows: usize) -> usize {
    // Only elements without a size can be so many.
    match rows.checked_mul(N) {
        Some(n) => n,
        None => crate::panicking::panic("slice len overflow"),
    }
}

/// Iterator over windows of `N` elements, see `<[T]>::array_windows`.
pub struct ArrayWindows<'a, T: 'a, const N: usize> {
    v: &'a [T],
}

impl<T, const N: usize> Clone for ArrayWindows<'_, T, N> {
    #[inline]
    fn clone(&self) -> Self {
        ArrayWindows { v: self.v }
    }
}

impl<T: fmt::Debug, const N: usize> fmt::Debug for ArrayWindows<'_, T, N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ArrayWindows").field("v", &self.v).finish()
    }
}

impl<'a, T, const N: usize> Iterator for ArrayWindows<'a, T, N> {
    type Item = &'a [T; N];

    #[inline]
    fn next(&mut self) -> Option<&'a [T; N]> {
        let first = self.v.first_chunk();
        if first.is_some() {
            self.v = &self.v[1..];
        }
        first
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let n = (self.v.len() + 1).saturating_sub(N);
        (n, Some(n))
    }

    #[inline]
    fn count(self) -> usize {
        self.size_hint().0
    }

    #[inline]
    fn nth(&mut self, n: usize) -> Option<&'a [T; N]> {
        let skip = n.min(self.v.len());
        let v = self.v;
        self.v = &v[skip..];
        self.next()
    }

    #[inline]
    fn last(self) -> Option<&'a [T; N]> {
        self.v.last_chunk()
    }
}

impl<'a, T, const N: usize> DoubleEndedIterator for ArrayWindows<'a, T, N> {
    #[inline]
    fn next_back(&mut self) -> Option<&'a [T; N]> {
        let last = self.v.last_chunk();
        if last.is_some() {
            self.v = &self.v[..self.v.len() - 1];
        }
        last
    }
}

impl<T, const N: usize> ExactSizeIterator for ArrayWindows<'_, T, N> {}
impl<T, const N: usize> FusedIterator for ArrayWindows<'_, T, N> {}

/// How many elements from the start belong to one run.
fn run_from_start<T, P: FnMut(&T, &T) -> bool>(s: &[T], pred: &mut P) -> usize {
    let mut n = 1;
    while n < s.len() && pred(&s[n - 1], &s[n]) {
        n += 1;
    }
    n
}

/// Where the last run starts.
fn run_from_end<T, P: FnMut(&T, &T) -> bool>(s: &[T], pred: &mut P) -> usize {
    let mut at = s.len() - 1;
    while at > 0 && pred(&s[at - 1], &s[at]) {
        at -= 1;
    }
    at
}

/// Iterator over runs, see `<[T]>::chunk_by`.
pub struct ChunkBy<'a, T: 'a, P> {
    slice: &'a [T],
    pred: P,
}

impl<T, P: Clone> Clone for ChunkBy<'_, T, P> {
    fn clone(&self) -> Self {
        ChunkBy { slice: self.slice, pred: self.pred.clone() }
    }
}

impl<'a, T, P: FnMut(&T, &T) -> bool> Iterator for ChunkBy<'a, T, P> {
    type Item = &'a [T];

    #[inline]
    fn next(&mut self) -> Option<&'a [T]> {
        if self.slice.is_empty() {
            return None;
        }
        let (head, tail) = self.slice.split_at(run_from_start(self.slice, &mut self.pred));
        self.slice = tail;
        Some(head)
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        if self.slice.is_empty() { (0, Some(0)) } else { (1, Some(self.slice.len())) }
    }

    #[inline]
    fn last(mut self) -> Option<&'a [T]> {
        self.next_back()
    }
}

impl<'a, T, P: FnMut(&T, &T) -> bool> DoubleEndedIterator for ChunkBy<'a, T, P> {
    #[inline]
    fn next_back(&mut self) -> Option<&'a [T]> {
        if self.slice.is_empty() {
            return None;
        }
        let (head, tail) = self.slice.split_at(run_from_end(self.slice, &mut self.pred));
        self.slice = head;
        Some(tail)
    }
}

impl<'a, T, P: FnMut(&T, &T) -> bool> FusedIterator for ChunkBy<'a, T, P> {}

impl<T: fmt::Debug, P> fmt::Debug for ChunkBy<'_, T, P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ChunkBy").field("slice", &self.slice).finish()
    }
}

/// Iterator over runs for writing, see `<[T]>::chunk_by_mut`.
pub struct ChunkByMut<'a, T: 'a, P> {
    slice: &'a mut [T],
    pred: P,
}

impl<'a, T, P: FnMut(&T, &T) -> bool> Iterator for ChunkByMut<'a, T, P> {
    type Item = &'a mut [T];

    #[inline]
    fn next(&mut self) -> Option<&'a mut [T]> {
        if self.slice.is_empty() {
            return None;
        }
        let n = run_from_start(self.slice, &mut self.pred);
        let (head, tail) = mem::replace(&mut self.slice, &mut []).split_at_mut(n);
        self.slice = tail;
        Some(head)
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        if self.slice.is_empty() { (0, Some(0)) } else { (1, Some(self.slice.len())) }
    }

    #[inline]
    fn last(mut self) -> Option<&'a mut [T]> {
        self.next_back()
    }
}

impl<'a, T, P: FnMut(&T, &T) -> bool> DoubleEndedIterator for ChunkByMut<'a, T, P> {
    #[inline]
    fn next_back(&mut self) -> Option<&'a mut [T]> {
        if self.slice.is_empty() {
            return None;
        }
        let n = run_from_end(self.slice, &mut self.pred);
        let (head, tail) = mem::replace(&mut self.slice, &mut []).split_at_mut(n);
        self.slice = head;
        Some(tail)
    }
}

impl<'a, T, P: FnMut(&T, &T) -> bool> FusedIterator for ChunkByMut<'a, T, P> {}

impl<T: fmt::Debug, P> fmt::Debug for ChunkByMut<'_, T, P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ChunkByMut").field("slice", &self.slice).finish()
    }
}
