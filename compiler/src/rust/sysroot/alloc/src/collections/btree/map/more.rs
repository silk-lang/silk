//! `ExtractIf`, and trait impls of the iterators of `BTreeMap`.

use core::fmt;
use core::iter::FusedIterator;
use core::marker::PhantomData;
use core::ops::{Bound, RangeBounds};

use super::{
    lower_bound, step_forward, BTreeMap, CursorPos, Entry, IntoIter, IntoKeys, IntoValues, Iter, IterMut, Keys,
    OccupiedEntry, Range, RangeMut, Values, ValuesMut,
};

impl<K, V> BTreeMap<K, V> {
    /// Takes the entries of `range` for which `pred` holds, as the iterator goes over them.
    pub fn extract_if<F, R>(&mut self, range: R, pred: F) -> ExtractIf<'_, K, V, R, F>
    where
        K: Ord,
        R: RangeBounds<K>,
        F: FnMut(&K, &mut V) -> bool,
    {
        ExtractIf { inner: self.raw_extract_if(range), pred }
    }

    pub(in super::super) fn raw_extract_if<R>(&mut self, range: R) -> RawExtractIf<'_, K, V, R>
    where
        K: Ord,
        R: RangeBounds<K>,
    {
        let (at, _) = self.compute_range_cursors(&range);
        RawExtractIf { map: self, at, after: Self::after, range }
    }

    /// The first entry behind `key`, which need not be in the map.
    fn after(&self, key: &K) -> Option<CursorPos<K, V>>
    where
        K: Ord,
    {
        if self.length == 0 {
            return None;
        }
        unsafe { lower_bound(self.root?, key, false) }
    }
}

/// The entries of `range`, of which some are taken from the map.
pub struct RawExtractIf<'a, K, V, R> {
    map: &'a mut BTreeMap<K, V>,
    at: Option<CursorPos<K, V>>,
    // Finds the place again after a removal, which moves the entries around.
    after: fn(&BTreeMap<K, V>, &K) -> Option<CursorPos<K, V>>,
    range: R,
}

impl<K, V, R> RawExtractIf<'_, K, V, R> {
    /// Takes the next entry for which `pred` holds.
    pub(in super::super) fn next_where(&mut self, mut pred: impl FnMut(&K, &mut V) -> bool) -> Option<(K, V)>
    where
        K: PartialOrd,
        R: RangeBounds<K>,
    {
        while let Some(pos) = self.at {
            unsafe {
                let node = pos.node.as_ptr();
                let key = (*node).keys[pos.idx].assume_init_ref();
                let inside = match self.range.end_bound() {
                    Bound::Included(end) => *key <= *end,
                    Bound::Excluded(end) => *key < *end,
                    Bound::Unbounded => true,
                };
                if !inside {
                    self.at = None;
                    return None;
                }
                self.at = step_forward(pos);
                if pred(key, (*node).vals[pos.idx].assume_init_mut()) {
                    let (k, v) = self.map.remove_at(pos.node, pos.idx);
                    self.at = (self.after)(self.map, &k);
                    return Some((k, v));
                }
            }
        }
        None
    }

    pub(in super::super) fn size_hint(&self) -> (usize, Option<usize>) {
        (0, Some(self.map.length))
    }

    /// The entry that is looked at next.
    pub(in super::super) fn peek(&self) -> Option<(&K, &V)> {
        let pos = self.at?;
        unsafe {
            let node = pos.node.as_ptr();
            Some(((*node).keys[pos.idx].assume_init_ref(), (*node).vals[pos.idx].assume_init_ref()))
        }
    }
}

/// Iterator that takes the matching entries, see `BTreeMap::extract_if`.
pub struct ExtractIf<'a, K, V, R, F> {
    inner: RawExtractIf<'a, K, V, R>,
    pred: F,
}

impl<K, V, R, F> Iterator for ExtractIf<'_, K, V, R, F>
where
    K: PartialOrd,
    R: RangeBounds<K>,
    F: FnMut(&K, &mut V) -> bool,
{
    type Item = (K, V);

    fn next(&mut self) -> Option<(K, V)> {
        self.inner.next_where(&mut self.pred)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl<K, V, R, F> FusedIterator for ExtractIf<'_, K, V, R, F>
where
    K: PartialOrd,
    R: RangeBounds<K>,
    F: FnMut(&K, &mut V) -> bool,
{
}

impl<K: fmt::Debug, V: fmt::Debug, R, F> fmt::Debug for ExtractIf<'_, K, V, R, F> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ExtractIf").field("peek", &self.inner.peek()).finish_non_exhaustive()
    }
}

impl<K, V> IterMut<'_, K, V> {
    /// The values of the entries that are left.
    fn values(&self) -> impl Iterator<Item = &V> {
        Iter { front: self.front, back: self.back, len: self.len, _marker: PhantomData }.map(|(_, v)| v)
    }
}

impl<'a, K: Ord, V> Entry<'a, K, V> {
    /// Sets the value and returns the entry with it.
    pub fn insert_entry(self, value: V) -> OccupiedEntry<'a, K, V> {
        match self {
            Entry::Occupied(mut entry) => {
                entry.insert(value);
                entry
            }
            Entry::Vacant(entry) => entry.insert_entry(value),
        }
    }
}

impl<K, V> IntoIter<K, V> {
    /// The entries that are left.
    pub(in super::super) fn iter(&self) -> Iter<'_, K, V> {
        self.map.iter()
    }
}

impl<K: fmt::Debug, V: fmt::Debug> fmt::Debug for Iter<'_, K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.clone()).finish()
    }
}

impl<K: fmt::Debug, V: fmt::Debug> fmt::Debug for IterMut<'_, K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(Iter { front: self.front, back: self.back, len: self.len, _marker: PhantomData }).finish()
    }
}

impl<K: fmt::Debug, V: fmt::Debug> fmt::Debug for IntoIter<K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

impl<K: fmt::Debug, V> fmt::Debug for Keys<'_, K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.clone()).finish()
    }
}

impl<K, V: fmt::Debug> fmt::Debug for Values<'_, K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.clone()).finish()
    }
}

impl<K, V: fmt::Debug> fmt::Debug for ValuesMut<'_, K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.inner.values()).finish()
    }
}

impl<K, V> IntoKeys<K, V> {
    /// The keys that are left.
    pub(in super::super) fn keys_left(&self) -> impl Iterator<Item = &K> {
        self.inner.iter().map(|(k, _)| k)
    }
}

impl<K: fmt::Debug, V> fmt::Debug for IntoKeys<K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.keys_left()).finish()
    }
}

impl<K, V: fmt::Debug> fmt::Debug for IntoValues<K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.inner.iter().map(|(_, v)| v)).finish()
    }
}

impl<K: fmt::Debug, V: fmt::Debug> fmt::Debug for Range<'_, K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.clone()).finish()
    }
}

impl<K: fmt::Debug, V: fmt::Debug> fmt::Debug for RangeMut<'_, K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(Range { front: self.front, back: self.back, _marker: PhantomData }).finish()
    }
}

macro_rules! default_iter {
    ($($name:ident $value:expr;)*) => {$(
        impl<K, V> Default for $name<'_, K, V> {
            /// An iterator without entries.
            fn default() -> Self {
                $value
            }
        }
    )*};
}
default_iter! {
    Iter Iter { front: None, back: None, len: 0, _marker: PhantomData };
    IterMut IterMut { front: None, back: None, len: 0, _marker: PhantomData };
    Range Range { front: None, back: None, _marker: PhantomData };
    RangeMut RangeMut { front: None, back: None, _marker: PhantomData };
    Keys Keys { inner: Iter::default() };
    Values Values { inner: Iter::default() };
    ValuesMut ValuesMut { inner: IterMut::default() };
}

macro_rules! default_owned_iter {
    ($($name:ident $value:expr;)*) => {$(
        impl<K, V> Default for $name<K, V> {
            /// An iterator without entries.
            fn default() -> Self {
                $value
            }
        }
    )*};
}
default_owned_iter! {
    IntoIter IntoIter { map: BTreeMap::new() };
    IntoKeys IntoKeys { inner: IntoIter::default() };
    IntoValues IntoValues { inner: IntoIter::default() };
}
