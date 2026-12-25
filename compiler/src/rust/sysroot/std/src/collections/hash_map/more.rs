//! `extract_if`, several values at once, and Debug output and defaults of the iterators.

use core::borrow::Borrow;
use core::fmt;
use core::hash::{BuildHasher, Hash};
use core::iter::FusedIterator;
use core::marker::PhantomData;
use core::mem;
use core::ptr::{self, NonNull};

use super::{
    is_full, Drain, Entry, HashMap, IntoIter, IntoKeys, IntoValues, Iter, IterMut, Keys, OccupiedEntry, VacantEntry,
    Values, ValuesMut, CTRL_DELETED,
};

/// Iterator that removes the entries that a function selects.
#[must_use = "iterators are lazy and do nothing unless consumed; use `retain` to remove and discard elements"]
pub struct ExtractIf<'a, K, V, F> {
    pred: F,
    ptr: NonNull<u8>,
    cap: usize,
    idx: usize,
    len: &'a mut usize,
    _marker: PhantomData<&'a mut (K, V)>,
}

unsafe impl<K: Send, V: Send, F: Send> Send for ExtractIf<'_, K, V, F> {}
unsafe impl<K: Sync, V: Sync, F: Sync> Sync for ExtractIf<'_, K, V, F> {}

impl<K, V, S> HashMap<K, V, S> {
    /// Removes and gives the entries that `pred` returns true for.
    pub fn extract_if<F>(&mut self, pred: F) -> ExtractIf<'_, K, V, F>
    where
        F: FnMut(&K, &mut V) -> bool,
    {
        ExtractIf { pred, ptr: self.ptr, cap: self.cap, idx: 0, len: &mut self.len, _marker: PhantomData }
    }
}

impl<K, V, F> ExtractIf<'_, K, V, F> {
    /// The rest of the entries of `map`, for `next_where`.
    pub(in crate::collections) fn all<S>(map: &mut HashMap<K, V, S>) -> ExtractIf<'_, K, V, ()> {
        ExtractIf { pred: (), ptr: map.ptr, cap: map.cap, idx: 0, len: &mut map.len, _marker: PhantomData }
    }

    /// What `size_hint` tells.
    pub(in crate::collections) fn bounds(&self) -> (usize, Option<usize>) {
        (0, Some(*self.len))
    }

    /// Removes and gives the next entry that `pred` returns true for.
    pub(in crate::collections) fn next_where(
        &mut self,
        mut pred: impl FnMut(&K, &mut V) -> bool,
    ) -> Option<(K, V)> {
        unsafe {
            let ctrl = self.ptr.as_ptr().add(self.cap * mem::size_of::<(K, V)>());
            let buckets = self.ptr.as_ptr() as *mut (K, V);
            while self.idx < self.cap {
                let i = self.idx;
                self.idx += 1;
                if is_full(*ctrl.add(i)) {
                    let entry = &mut *buckets.add(i);
                    if pred(&entry.0, &mut entry.1) {
                        *ctrl.add(i) = CTRL_DELETED;
                        *self.len -= 1;
                        return Some(ptr::read(entry));
                    }
                }
            }
        }
        None
    }
}

impl<K, V, F> Iterator for ExtractIf<'_, K, V, F>
where
    F: FnMut(&K, &mut V) -> bool,
{
    type Item = (K, V);

    fn next(&mut self) -> Option<(K, V)> {
        let pred = &raw mut self.pred;
        self.next_where(|k, v| unsafe { (*pred)(k, v) })
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.bounds()
    }
}

impl<K, V, F> FusedIterator for ExtractIf<'_, K, V, F> where F: FnMut(&K, &mut V) -> bool {}

impl<K, V, F> fmt::Debug for ExtractIf<'_, K, V, F> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ExtractIf").finish_non_exhaustive()
    }
}

impl<K, V, S> HashMap<K, V, S>
where
    K: Eq + Hash,
    S: BuildHasher,
{
    /// The values of several keys at once. Panics when two keys are the same.
    pub fn get_disjoint_mut<Q: ?Sized, const N: usize>(&mut self, ks: [&Q; N]) -> [Option<&'_ mut V>; N]
    where
        K: Borrow<Q>,
        Q: Hash + Eq,
    {
        let slots = ks.map(|k| self.find_slot(k));
        for i in 0..N {
            for j in 0..i {
                if slots[i].is_some() && slots[i] == slots[j] {
                    panic!("duplicate keys found");
                }
            }
        }
        slots.map(|slot| slot.map(|i| unsafe { &mut (*self.bucket_ptr(i)).1 }))
    }

    /// Like `get_disjoint_mut` without the check: no two keys may be the same.
    pub unsafe fn get_disjoint_unchecked_mut<Q: ?Sized, const N: usize>(
        &mut self,
        ks: [&Q; N],
    ) -> [Option<&'_ mut V>; N]
    where
        K: Borrow<Q>,
        Q: Hash + Eq,
    {
        ks.map(|k| self.find_slot(k)).map(|slot| slot.map(|i| unsafe { &mut (*self.bucket_ptr(i)).1 }))
    }
}

impl<'a, K, V> Entry<'a, K, V> {
    /// Puts `value` into the entry, and gives the entry.
    pub fn insert_entry(self, value: V) -> OccupiedEntry<'a, K, V> {
        match self {
            Entry::Occupied(mut entry) => {
                let _ = entry.insert(value);
                entry
            }
            Entry::Vacant(entry) => entry.insert_entry(value),
        }
    }
}

impl<'a, K: 'a, V: 'a> VacantEntry<'a, K, V> {
    /// Puts `value` into the entry, and gives the entry.
    pub fn insert_entry(self, value: V) -> OccupiedEntry<'a, K, V> {
        let (idx, ptr, cap) = (self.idx, self.ptr, self.cap);
        let len = self.put(value);
        OccupiedEntry { idx, ptr, cap, len, _marker: PhantomData }
    }
}

/// An iterator over the entries of the slots from `idx` on.
fn rest<'a, K, V>(ptr: NonNull<u8>, cap: usize, idx: usize, rem: usize) -> Iter<'a, K, V> {
    Iter { ptr, cap, idx, rem, _marker: PhantomData }
}

impl<K, V> IntoIter<K, V> {
    /// An iterator over what is left.
    pub(in crate::collections) fn rest(&self) -> Iter<'_, K, V> {
        rest(self.ptr, self.cap, self.idx, self.rem)
    }
}

impl<K, V> Drain<'_, K, V> {
    /// An iterator over what is left.
    pub(in crate::collections) fn rest(&self) -> Iter<'_, K, V> {
        rest(self.ptr, self.cap, self.idx, *self.len)
    }
}

impl<K: fmt::Debug, V: fmt::Debug> fmt::Debug for Iter<'_, K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.clone()).finish()
    }
}

impl<K: fmt::Debug, V: fmt::Debug> fmt::Debug for IterMut<'_, K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(rest::<K, V>(self.ptr, self.cap, self.idx, self.rem)).finish()
    }
}

impl<K: fmt::Debug, V: fmt::Debug> fmt::Debug for IntoIter<K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.rest()).finish()
    }
}

impl<K: fmt::Debug, V: fmt::Debug> fmt::Debug for Drain<'_, K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.rest()).finish()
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
        let it = &self.inner;
        f.debug_list().entries(rest::<K, V>(it.ptr, it.cap, it.idx, it.rem).map(|(_, v)| v)).finish()
    }
}

impl<K: fmt::Debug, V> fmt::Debug for IntoKeys<K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.inner.rest().map(|(k, _)| k)).finish()
    }
}

impl<K, V: fmt::Debug> fmt::Debug for IntoValues<K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.inner.rest().map(|(_, v)| v)).finish()
    }
}

impl<K, V> Default for Iter<'_, K, V> {
    #[inline]
    fn default() -> Self {
        rest(NonNull::dangling(), 0, 0, 0)
    }
}

impl<K, V> Default for IterMut<'_, K, V> {
    #[inline]
    fn default() -> Self {
        IterMut { ptr: NonNull::dangling(), cap: 0, idx: 0, rem: 0, _marker: PhantomData }
    }
}

impl<K, V> Default for IntoIter<K, V> {
    #[inline]
    fn default() -> Self {
        HashMap::<K, V, ()>::with_hasher(()).into_iter()
    }
}

impl<K, V> Default for Keys<'_, K, V> {
    #[inline]
    fn default() -> Self {
        Keys { inner: Iter::default() }
    }
}

impl<K, V> Default for Values<'_, K, V> {
    #[inline]
    fn default() -> Self {
        Values { inner: Iter::default() }
    }
}

impl<K, V> Default for ValuesMut<'_, K, V> {
    #[inline]
    fn default() -> Self {
        ValuesMut { inner: IterMut::default() }
    }
}

impl<K, V> Default for IntoKeys<K, V> {
    #[inline]
    fn default() -> Self {
        IntoKeys { inner: IntoIter::default() }
    }
}

impl<K, V> Default for IntoValues<K, V> {
    #[inline]
    fn default() -> Self {
        IntoValues { inner: IntoIter::default() }
    }
}

impl<K: core::panic::RefUnwindSafe, V: core::panic::RefUnwindSafe> core::panic::UnwindSafe for super::Drain<'_, K, V> {}
