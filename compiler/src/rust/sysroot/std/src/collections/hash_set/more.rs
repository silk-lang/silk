//! `extract_if`, and the traits of the iterators over sets.

use core::fmt;
use core::hash::{BuildHasher, Hash};
use core::iter::FusedIterator;

use super::super::hash_map;
use super::{Difference, Drain, HashSet, Intersection, IntoIter, Iter, SymmetricDifference, Union};

/// Iterator that removes the values that a function selects.
#[must_use = "iterators are lazy and do nothing unless consumed; use `retain` to remove and discard elements"]
pub struct ExtractIf<'a, T, F> {
    pred: F,
    inner: hash_map::ExtractIf<'a, T, (), ()>,
}

impl<T, S> HashSet<T, S> {
    /// Removes and gives the values that `pred` returns true for.
    pub fn extract_if<F>(&mut self, pred: F) -> ExtractIf<'_, T, F>
    where
        F: FnMut(&T) -> bool,
    {
        ExtractIf { pred, inner: hash_map::ExtractIf::<T, (), ()>::all(&mut self.map) }
    }
}

impl<T, F> Iterator for ExtractIf<'_, T, F>
where
    F: FnMut(&T) -> bool,
{
    type Item = T;

    fn next(&mut self) -> Option<T> {
        let pred = &mut self.pred;
        self.inner.next_where(|value, _| pred(value)).map(|(value, ())| value)
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.bounds()
    }
}

impl<T, F> FusedIterator for ExtractIf<'_, T, F> where F: FnMut(&T) -> bool {}

impl<T, F> fmt::Debug for ExtractIf<'_, T, F> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ExtractIf").finish_non_exhaustive()
    }
}

impl<T: fmt::Debug> fmt::Debug for Iter<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.clone()).finish()
    }
}

impl<T: fmt::Debug> fmt::Debug for IntoIter<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.iter, f)
    }
}

impl<T: fmt::Debug> fmt::Debug for Drain<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.iter.rest().map(|(value, _)| value)).finish()
    }
}

impl<T> Default for Iter<'_, T> {
    #[inline]
    fn default() -> Self {
        Iter { iter: Default::default() }
    }
}

impl<T> Default for IntoIter<T> {
    #[inline]
    fn default() -> Self {
        IntoIter { iter: Default::default() }
    }
}

macro_rules! set_operation {
    ($($ty:ident { $($field:ident)* })*) => {$(
        impl<T, S> Clone for $ty<'_, T, S> {
            #[inline]
            fn clone(&self) -> Self {
                $ty { $($field: self.$field.clone(),)* }
            }
        }

        impl<T: Eq + Hash, S: BuildHasher> FusedIterator for $ty<'_, T, S> {}

        impl<T: fmt::Debug + Eq + Hash, S: BuildHasher> fmt::Debug for $ty<'_, T, S> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_list().entries(self.clone()).finish()
            }
        }
    )*};
}
set_operation! {
    Difference { iter other }
    Intersection { iter other }
    SymmetricDifference { iter }
    Union { iter }
}
