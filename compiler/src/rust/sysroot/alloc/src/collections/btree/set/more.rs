//! `ExtractIf`, and trait impls of the iterators of `BTreeSet`.

use core::fmt;
use core::iter::FusedIterator;
use core::ops::RangeBounds;

use super::{map, BTreeSet, Difference, Intersection, IntoIter, Iter, Range, SymmetricDifference, Union};

impl<T> BTreeSet<T> {
    /// Takes the values of `range` for which `pred` holds, as the iterator goes over them.
    pub fn extract_if<F, R>(&mut self, range: R, pred: F) -> ExtractIf<'_, T, R, F>
    where
        T: Ord,
        R: RangeBounds<T>,
        F: FnMut(&T) -> bool,
    {
        ExtractIf { inner: self.map.raw_extract_if(range), pred }
    }
}

/// Iterator that takes the matching values, see `BTreeSet::extract_if`.
pub struct ExtractIf<'a, T, R, F> {
    inner: map::RawExtractIf<'a, T, (), R>,
    pred: F,
}

impl<T: PartialOrd, R: RangeBounds<T>, F: FnMut(&T) -> bool> Iterator for ExtractIf<'_, T, R, F> {
    type Item = T;

    fn next(&mut self) -> Option<T> {
        let pred = &mut self.pred;
        self.inner.next_where(|k, _| pred(k)).map(|(k, _)| k)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl<T: PartialOrd, R: RangeBounds<T>, F: FnMut(&T) -> bool> FusedIterator for ExtractIf<'_, T, R, F> {}

impl<T: fmt::Debug, R, F> fmt::Debug for ExtractIf<'_, T, R, F> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let next = self.inner.peek().map(|(k, _)| k);
        f.debug_struct("ExtractIf").field("peek", &next).finish_non_exhaustive()
    }
}

impl<T: fmt::Debug> fmt::Debug for Iter<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Iter").field(&self.iter).finish()
    }
}

impl<T: fmt::Debug> fmt::Debug for IntoIter<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.iter.keys_left()).finish()
    }
}

impl<T: fmt::Debug> fmt::Debug for Range<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.clone()).finish()
    }
}

impl<T> Default for Iter<'_, T> {
    fn default() -> Self {
        Iter { iter: Default::default() }
    }
}

impl<T> Default for Range<'_, T> {
    fn default() -> Self {
        Range { iter: Default::default() }
    }
}

impl<T> Default for IntoIter<T> {
    fn default() -> Self {
        IntoIter { iter: Default::default() }
    }
}

macro_rules! set_operation {
    ($($name:ident)*) => {$(
        impl<T> Clone for $name<'_, T> {
            fn clone(&self) -> Self {
                $name { a: self.a.clone(), b: self.b.clone() }
            }
        }

        impl<T: Ord> FusedIterator for $name<'_, T> {}
    )*};
}
set_operation! { Difference SymmetricDifference Intersection Union }
