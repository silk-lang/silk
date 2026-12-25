//! `VecDeque` methods that build on the basic ones.

use core::cmp::Ordering;
use core::fmt;
use core::ops::RangeBounds;

use super::{Drain, Iter, IterMut, VecDeque};
use crate::vec::resolve_range;

impl<T> VecDeque<T> {
    /// Drops all but the last `len` values.
    pub fn retain_back(&mut self, len: usize) {
        if len < self.len {
            drop(self.drain(..self.len - len));
        }
    }

    /// The values of a part.
    #[track_caller]
    pub fn range<R: RangeBounds<usize>>(&self, range: R) -> Iter<'_, T> {
        let (start, end) = resolve_range(&range, self.len);
        let (a, b) = self.as_slices();
        let mid = a.len();
        Iter {
            i1: a[start.min(mid)..end.min(mid)].iter(),
            i2: b[start.max(mid) - mid..end.max(mid) - mid].iter(),
        }
    }

    /// The values of a part, for writing.
    #[track_caller]
    pub fn range_mut<R: RangeBounds<usize>>(&mut self, range: R) -> IterMut<'_, T> {
        let (start, end) = resolve_range(&range, self.len);
        let (a, b) = self.as_mut_slices();
        let mid = a.len();
        IterMut {
            i1: a[start.min(mid)..end.min(mid)].iter_mut(),
            i2: b[start.max(mid) - mid..end.max(mid) - mid].iter_mut(),
        }
    }

    /// Takes the first value if `predicate` holds for it.
    pub fn pop_front_if(&mut self, predicate: impl FnOnce(&mut T) -> bool) -> Option<T> {
        if predicate(self.front_mut()?) { self.pop_front() } else { None }
    }

    /// Takes the last value if `predicate` holds for it.
    pub fn pop_back_if(&mut self, predicate: impl FnOnce(&mut T) -> bool) -> Option<T> {
        if predicate(self.back_mut()?) { self.pop_back() } else { None }
    }

    /// Adds `value` at the front and returns where it is.
    pub fn push_front_mut(&mut self, value: T) -> &mut T {
        self.push_front(value);
        &mut self[0]
    }

    /// Adds `value` at the back and returns where it is.
    pub fn push_back_mut(&mut self, value: T) -> &mut T {
        self.push_back(value);
        let last = self.len - 1;
        &mut self[last]
    }

    /// Adds `value` before `index` and returns where it is.
    #[track_caller]
    pub fn insert_mut(&mut self, index: usize, value: T) -> &mut T {
        self.insert(index, value);
        &mut self[index]
    }

    /// Makes the length `new_len` with values of `generator` at the back, or by dropping some.
    pub fn resize_with(&mut self, new_len: usize, mut generator: impl FnMut() -> T) {
        while self.len < new_len {
            self.push_back(generator());
        }
        self.truncate(new_len);
    }

    /// Makes the length `new_len` with copies of `value` at the back, or by dropping some.
    pub fn resize(&mut self, new_len: usize, value: T)
    where
        T: Clone,
    {
        while self.len + 1 < new_len {
            self.push_back(value.clone());
        }
        if self.len < new_len {
            self.push_back(value);
        } else {
            self.truncate(new_len);
        }
    }

    /// Where the value with the key `b` is, or where it would be.
    #[inline]
    pub fn binary_search_by_key<'a, B, F>(&'a self, b: &B, mut f: F) -> Result<usize, usize>
    where
        F: FnMut(&'a T) -> B,
        B: Ord,
    {
        self.binary_search_by(|k| f(k).cmp(b))
    }

    /// Where the values begin for which `pred` does not hold.
    pub fn partition_point<P>(&self, mut pred: P) -> usize
    where
        P: FnMut(&T) -> bool,
    {
        match self.binary_search_by(|x| if pred(x) { Ordering::Less } else { Ordering::Greater }) {
            Ok(i) | Err(i) => i,
        }
    }
}

impl<T: fmt::Debug> fmt::Debug for Drain<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Drain")
            .field(&(self.tail_start - self.start))
            .field(&self.next)
            .field(&self.tail_len)
            .field(&(self.next_back - self.next))
            .finish()
    }
}

macro_rules! debug_iter {
    ($($name:ident;)*) => {$(
        impl<T: fmt::Debug> fmt::Debug for $name<'_, T> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_tuple(stringify!($name)).field(&self.i1.as_slice()).field(&self.i2.as_slice()).finish()
            }
        }
    )*};
}
debug_iter! {
    Iter;
    IterMut;
}

impl<T> VecDeque<T> {
    fn eq_slice<U>(&self, other: &[U]) -> bool
    where
        T: PartialEq<U>,
    {
        self.len == other.len() && self.iter().zip(other).all(|(a, b)| a == b)
    }
}

impl<T: PartialEq<U>, U> PartialEq<crate::vec::Vec<U>> for VecDeque<T> {
    fn eq(&self, other: &crate::vec::Vec<U>) -> bool {
        self.eq_slice(&other[..])
    }
}

impl<T: PartialEq<U>, U> PartialEq<&[U]> for VecDeque<T> {
    fn eq(&self, other: &&[U]) -> bool {
        self.eq_slice(&**other)
    }
}

impl<T: PartialEq<U>, U> PartialEq<&mut [U]> for VecDeque<T> {
    fn eq(&self, other: &&mut [U]) -> bool {
        self.eq_slice(&**other)
    }
}

impl<T: PartialEq<U>, U, const N: usize> PartialEq<[U; N]> for VecDeque<T> {
    fn eq(&self, other: &[U; N]) -> bool {
        self.eq_slice(&other[..])
    }
}

impl<T: PartialEq<U>, U, const N: usize> PartialEq<&[U; N]> for VecDeque<T> {
    fn eq(&self, other: &&[U; N]) -> bool {
        self.eq_slice(&other[..])
    }
}

impl<T: PartialEq<U>, U, const N: usize> PartialEq<&mut [U; N]> for VecDeque<T> {
    fn eq(&self, other: &&mut [U; N]) -> bool {
        self.eq_slice(&other[..])
    }
}

impl<T> Default for super::Iter<'_, T> {
    fn default() -> Self {
        super::Iter { i1: Default::default(), i2: Default::default() }
    }
}

impl<T> Default for super::IterMut<'_, T> {
    fn default() -> Self {
        super::IterMut { i1: Default::default(), i2: Default::default() }
    }
}
