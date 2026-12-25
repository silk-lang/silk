use core::borrow::Borrow;
use core::cmp::Ordering;
use core::fmt;
use core::hash::{Hash, Hasher};
use core::iter::{FromIterator, FusedIterator};
use core::marker::PhantomData;
use core::mem::{self, MaybeUninit};
use core::ops::{Bound, Index, RangeBounds};
use core::ptr::{self, NonNull};

use crate::boxed::Box;

const B: usize = 6;
const CAPACITY: usize = 2 * B - 1; // 11
const MIN_LEN: usize = B - 1; // 5

#[repr(C)]
struct LeafNode<K, V> {
    parent: Option<NonNull<InternalNode<K, V>>>,
    parent_idx: u16,
    len: u16,
    height: u16,
    keys: [MaybeUninit<K>; CAPACITY],
    vals: [MaybeUninit<V>; CAPACITY],
}

#[repr(C)]
struct InternalNode<K, V> {
    data: LeafNode<K, V>,
    edges: [MaybeUninit<NonNull<LeafNode<K, V>>>; CAPACITY + 1],
}

impl<K, V> LeafNode<K, V> {
    fn new(height: u16) -> NonNull<Self> {
        let b = Box::new(LeafNode {
            parent: None,
            parent_idx: 0,
            len: 0,
            height,
            keys: unsafe { MaybeUninit::uninit().assume_init() },
            vals: unsafe { MaybeUninit::uninit().assume_init() },
        });
        unsafe { NonNull::new_unchecked(Box::into_raw(b)) }
    }
}

impl<K, V> InternalNode<K, V> {
    fn new(height: u16) -> NonNull<Self> {
        let b = Box::new(InternalNode {
            data: LeafNode {
                parent: None,
                parent_idx: 0,
                len: 0,
                height,
                keys: unsafe { MaybeUninit::uninit().assume_init() },
                vals: unsafe { MaybeUninit::uninit().assume_init() },
            },
            edges: unsafe { MaybeUninit::uninit().assume_init() },
        });
        unsafe { NonNull::new_unchecked(Box::into_raw(b)) }
    }

    #[inline]
    fn as_leaf(ptr: NonNull<Self>) -> NonNull<LeafNode<K, V>> {
        ptr.cast()
    }
}

#[inline]
unsafe fn as_internal<K, V>(node: NonNull<LeafNode<K, V>>) -> NonNull<InternalNode<K, V>> {
    debug_assert!(unsafe { node.as_ref().height > 0 });
    node.cast()
}

unsafe fn dealloc_node<K, V>(node: NonNull<LeafNode<K, V>>) {
    unsafe {
        if node.as_ref().height == 0 {
            drop(Box::from_raw(node.as_ptr()));
        } else {
            drop(Box::from_raw(node.cast::<InternalNode<K, V>>().as_ptr()));
        }
    }
}

unsafe fn set_edge<K, V>(
    parent: NonNull<InternalNode<K, V>>,
    idx: usize,
    child: NonNull<LeafNode<K, V>>,
) {
    unsafe {
        (*parent.as_ptr()).edges[idx].write(child);
        (*child.as_ptr()).parent = Some(parent);
        (*child.as_ptr()).parent_idx = idx as u16;
    }
}

unsafe fn fix_child_parents<K, V>(
    parent: NonNull<InternalNode<K, V>>,
    start: usize,
    end_inclusive: usize,
) {
    unsafe {
        let p = parent.as_ptr();
        for i in start..=end_inclusive {
            let child = (*p).edges[i].assume_init();
            (*child.as_ptr()).parent = Some(parent);
            (*child.as_ptr()).parent_idx = i as u16;
        }
    }
}

enum SearchResult<K, V> {
    Found {
        node: NonNull<LeafNode<K, V>>,
        idx: usize,
    },
    GoDown {
        node: NonNull<LeafNode<K, V>>,
        idx: usize,
    },
}

unsafe fn search_node<K, V, Q: ?Sized>(
    node: NonNull<LeafNode<K, V>>,
    key: &Q,
) -> (usize, bool)
where
    K: Borrow<Q>,
    Q: Ord,
{
    unsafe {
        let n = node.as_ref();
        let len = n.len as usize;
        for i in 0..len {
            let k = n.keys[i].assume_init_ref().borrow();
            match k.cmp(key) {
                Ordering::Less => {}
                Ordering::Equal => return (i, true),
                Ordering::Greater => return (i, false),
            }
        }
        (len, false)
    }
}

unsafe fn search_tree<K, V, Q: ?Sized>(
    mut cur: NonNull<LeafNode<K, V>>,
    key: &Q,
) -> SearchResult<K, V>
where
    K: Borrow<Q>,
    Q: Ord,
{
    loop {
        let (idx, found) = unsafe { search_node(cur, key) };
        if found {
            return SearchResult::Found { node: cur, idx };
        }
        let h = unsafe { cur.as_ref().height };
        if h == 0 {
            return SearchResult::GoDown { node: cur, idx };
        }
        cur = unsafe { (*as_internal(cur).as_ptr()).edges[idx].assume_init() };
    }
}

unsafe fn leftmost_leaf<K, V>(mut cur: NonNull<LeafNode<K, V>>) -> NonNull<LeafNode<K, V>> {
    unsafe {
        while cur.as_ref().height > 0 {
            cur = (*as_internal(cur).as_ptr()).edges[0].assume_init();
        }
        cur
    }
}

unsafe fn rightmost_leaf<K, V>(mut cur: NonNull<LeafNode<K, V>>) -> NonNull<LeafNode<K, V>> {
    unsafe {
        while cur.as_ref().height > 0 {
            let len = cur.as_ref().len as usize;
            cur = (*as_internal(cur).as_ptr()).edges[len].assume_init();
        }
        cur
    }
}

struct CursorPos<K, V> {
    node: NonNull<LeafNode<K, V>>,
    idx: usize,
}

impl<K, V> Copy for CursorPos<K, V> {}

impl<K, V> Clone for CursorPos<K, V> {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}

impl<K, V> PartialEq for CursorPos<K, V> {
    fn eq(&self, other: &Self) -> bool {
        ptr::addr_eq(self.node.as_ptr(), other.node.as_ptr()) && self.idx == other.idx
    }
}

unsafe fn step_forward<K, V>(pos: CursorPos<K, V>) -> Option<CursorPos<K, V>> {
    unsafe {
        let n = pos.node.as_ref();
        if n.height > 0 {
            let child = (*as_internal(pos.node).as_ptr()).edges[pos.idx + 1].assume_init();
            let leaf = leftmost_leaf(child);
            return Some(CursorPos { node: leaf, idx: 0 });
        }
        if pos.idx + 1 < n.len as usize {
            return Some(CursorPos {
                node: pos.node,
                idx: pos.idx + 1,
            });
        }
        let mut cur = pos.node;
        while let Some(parent) = cur.as_ref().parent {
            let pidx = cur.as_ref().parent_idx as usize;
            let plen = (*parent.as_ptr()).data.len as usize;
            if pidx < plen {
                return Some(CursorPos {
                    node: InternalNode::as_leaf(parent),
                    idx: pidx,
                });
            }
            cur = InternalNode::as_leaf(parent);
        }
        None
    }
}

unsafe fn step_backward<K, V>(pos: CursorPos<K, V>) -> Option<CursorPos<K, V>> {
    unsafe {
        let n = pos.node.as_ref();
        if n.height > 0 {
            let child = (*as_internal(pos.node).as_ptr()).edges[pos.idx].assume_init();
            let leaf = rightmost_leaf(child);
            let llen = leaf.as_ref().len as usize;
            debug_assert!(llen > 0);
            return Some(CursorPos {
                node: leaf,
                idx: llen - 1,
            });
        }
        if pos.idx > 0 {
            return Some(CursorPos {
                node: pos.node,
                idx: pos.idx - 1,
            });
        }
        let mut cur = pos.node;
        while let Some(parent) = cur.as_ref().parent {
            let pidx = cur.as_ref().parent_idx as usize;
            if pidx > 0 {
                return Some(CursorPos {
                    node: InternalNode::as_leaf(parent),
                    idx: pidx - 1,
                });
            }
            cur = InternalNode::as_leaf(parent);
        }
        None
    }
}

pub struct BTreeMap<K, V> {
    root: Option<NonNull<LeafNode<K, V>>>,
    length: usize,
    _marker: PhantomData<(K, V)>,
}

unsafe impl<K: Send, V: Send> Send for BTreeMap<K, V> {}
unsafe impl<K: Sync, V: Sync> Sync for BTreeMap<K, V> {}

impl<K, V> BTreeMap<K, V> {
    #[inline]
    pub const fn new() -> Self {
        Self {
            root: None,
            length: 0,
            _marker: PhantomData,
        }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.length
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.length == 0
    }

    pub fn clear(&mut self) {
        if let Some(root) = self.root.take() {
            self.length = 0;
            unsafe {
                drop_subtree(root);
            }
        }
    }

    pub fn get<Q: ?Sized>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q> + Ord,
        Q: Ord,
    {
        let root = self.root?;
        unsafe {
            match search_tree(root, key) {
                SearchResult::Found { node, idx } => Some((*node.as_ptr()).vals[idx].assume_init_ref()),
                SearchResult::GoDown { .. } => None,
            }
        }
    }

    pub fn get_key_value<Q: ?Sized>(&self, key: &Q) -> Option<(&K, &V)>
    where
        K: Borrow<Q> + Ord,
        Q: Ord,
    {
        let root = self.root?;
        unsafe {
            match search_tree(root, key) {
                SearchResult::Found { node, idx } => {
                    let n = &*node.as_ptr();
                    Some((n.keys[idx].assume_init_ref(), n.vals[idx].assume_init_ref()))
                }
                SearchResult::GoDown { .. } => None,
            }
        }
    }

    pub fn get_mut<Q: ?Sized>(&mut self, key: &Q) -> Option<&mut V>
    where
        K: Borrow<Q> + Ord,
        Q: Ord,
    {
        let root = self.root?;
        unsafe {
            match search_tree(root, key) {
                SearchResult::Found { node, idx } => Some((*node.as_ptr()).vals[idx].assume_init_mut()),
                SearchResult::GoDown { .. } => None,
            }
        }
    }

    pub fn contains_key<Q: ?Sized>(&self, key: &Q) -> bool
    where
        K: Borrow<Q> + Ord,
        Q: Ord,
    {
        self.get(key).is_some()
    }

    pub fn first_key_value(&self) -> Option<(&K, &V)> {
        let root = self.root?;
        unsafe {
            let leaf = leftmost_leaf(root);
            let n = &*leaf.as_ptr();
            if n.len == 0 {
                None
            } else {
                Some((n.keys[0].assume_init_ref(), n.vals[0].assume_init_ref()))
            }
        }
    }

    pub fn last_key_value(&self) -> Option<(&K, &V)> {
        let root = self.root?;
        unsafe {
            let leaf = rightmost_leaf(root);
            let n = &*leaf.as_ptr();
            if n.len == 0 {
                None
            } else {
                let last = n.len as usize - 1;
                Some((n.keys[last].assume_init_ref(), n.vals[last].assume_init_ref()))
            }
        }
    }

    pub fn first_entry(&mut self) -> Option<OccupiedEntry<'_, K, V>> {
        let root = self.root?;
        unsafe {
            let leaf = leftmost_leaf(root);
            if leaf.as_ref().len == 0 {
                None
            } else {
                Some(OccupiedEntry {
                    map: self,
                    node: leaf,
                    idx: 0,
                })
            }
        }
    }

    pub fn last_entry(&mut self) -> Option<OccupiedEntry<'_, K, V>> {
        let root = self.root?;
        unsafe {
            let leaf = rightmost_leaf(root);
            let len = leaf.as_ref().len as usize;
            if len == 0 {
                None
            } else {
                Some(OccupiedEntry {
                    map: self,
                    node: leaf,
                    idx: len - 1,
                })
            }
        }
    }

    pub fn pop_first(&mut self) -> Option<(K, V)> {
        self.first_entry().map(|e| e.remove_entry())
    }

    pub fn pop_last(&mut self) -> Option<(K, V)> {
        self.last_entry().map(|e| e.remove_entry())
    }

    pub fn insert(&mut self, key: K, value: V) -> Option<V>
    where
        K: Ord,
    {
        match self.entry(key) {
            Entry::Occupied(mut o) => Some(o.insert(value)),
            Entry::Vacant(v) => {
                v.insert(value);
                None
            }
        }
    }

    pub fn remove<Q: ?Sized>(&mut self, key: &Q) -> Option<V>
    where
        K: Borrow<Q> + Ord,
        Q: Ord,
    {
        self.remove_entry(key).map(|(_, v)| v)
    }

    pub fn remove_entry<Q: ?Sized>(&mut self, key: &Q) -> Option<(K, V)>
    where
        K: Borrow<Q> + Ord,
        Q: Ord,
    {
        let root = self.root?;
        unsafe {
            match search_tree(root, key) {
                SearchResult::Found { node, idx } => Some(self.remove_at(node, idx)),
                SearchResult::GoDown { .. } => None,
            }
        }
    }

    pub fn entry(&mut self, key: K) -> Entry<'_, K, V>
    where
        K: Ord,
    {
        let Some(root) = self.root else {
            return Entry::Vacant(VacantEntry {
                map: self,
                key,
                node: None,
                idx: 0,
            });
        };
        unsafe {
            match search_tree(root, &key) {
                SearchResult::Found { node, idx } => Entry::Occupied(OccupiedEntry {
                    map: self,
                    node,
                    idx,
                }),
                SearchResult::GoDown { node, idx } => Entry::Vacant(VacantEntry {
                    map: self,
                    key,
                    node: Some(node),
                    idx,
                }),
            }
        }
    }

    unsafe fn insert_at(
        &mut self,
        leaf: NonNull<LeafNode<K, V>>,
        idx: usize,
        key: K,
        val: V,
    ) -> *mut V {
        unsafe {
            self.length += 1;
            let n = leaf.as_ptr();
            let len = (*n).len as usize;
            if len < CAPACITY {
                if idx < len {
                    ptr::copy((*n).keys.as_ptr().add(idx), (*n).keys.as_mut_ptr().add(idx + 1), len - idx);
                    ptr::copy((*n).vals.as_ptr().add(idx), (*n).vals.as_mut_ptr().add(idx + 1), len - idx);
                }
                (*n).keys[idx].write(key);
                (*n).vals[idx].write(val);
                (*n).len = (len + 1) as u16;
                return (*n).vals[idx].as_mut_ptr();
            }

            // Full leaf: split 12 elements into left(5), median(1), right(6).
            let mut tmp_k: [MaybeUninit<K>; CAPACITY + 1] = MaybeUninit::uninit().assume_init();
            let mut tmp_v: [MaybeUninit<V>; CAPACITY + 1] = MaybeUninit::uninit().assume_init();
            if idx > 0 {
                ptr::copy_nonoverlapping((*n).keys.as_ptr(), tmp_k.as_mut_ptr(), idx);
                ptr::copy_nonoverlapping((*n).vals.as_ptr(), tmp_v.as_mut_ptr(), idx);
            }
            tmp_k[idx].write(key);
            tmp_v[idx].write(val);
            if idx < CAPACITY {
                ptr::copy_nonoverlapping((*n).keys.as_ptr().add(idx), tmp_k.as_mut_ptr().add(idx + 1), CAPACITY - idx);
                ptr::copy_nonoverlapping((*n).vals.as_ptr().add(idx), tmp_v.as_mut_ptr().add(idx + 1), CAPACITY - idx);
            }

            let left_len = MIN_LEN; // 5
            let right_len = CAPACITY + 1 - left_len - 1; // 6
            let right = LeafNode::new(0);
            let r = right.as_ptr();

            ptr::copy_nonoverlapping(tmp_k.as_ptr(), (*n).keys.as_mut_ptr(), left_len);
            ptr::copy_nonoverlapping(tmp_v.as_ptr(), (*n).vals.as_mut_ptr(), left_len);
            (*n).len = left_len as u16;

            let med_k = tmp_k[left_len].assume_init_read();
            let med_v = tmp_v[left_len].assume_init_read();

            ptr::copy_nonoverlapping(tmp_k.as_ptr().add(left_len + 1), (*r).keys.as_mut_ptr(), right_len);
            ptr::copy_nonoverlapping(tmp_v.as_ptr().add(left_len + 1), (*r).vals.as_mut_ptr(), right_len);
            (*r).len = right_len as u16;

            let mut target_val_ptr: *mut V = if idx < left_len {
                (*n).vals[idx].as_mut_ptr()
            } else if idx > left_len {
                (*r).vals[idx - left_len - 1].as_mut_ptr()
            } else {
                // Median was the newly inserted entry: track through push_up
                ptr::null_mut()
            };

            let med_val_ptr = self.push_split_up(leaf, med_k, med_v, right);
            if target_val_ptr.is_null() {
                target_val_ptr = med_val_ptr;
            }
            target_val_ptr
        }
    }

    unsafe fn push_split_up(
        &mut self,
        mut left: NonNull<LeafNode<K, V>>,
        mut med_k: K,
        mut med_v: V,
        mut right: NonNull<LeafNode<K, V>>,
    ) -> *mut V {
        unsafe {
            let mut tracked_ptr: *mut V = ptr::null_mut();
            loop {
                let Some(parent) = left.as_ref().parent else {
                    let new_root = InternalNode::new(left.as_ref().height + 1);
                    let nr = new_root.as_ptr();
                    (*nr).data.keys[0].write(med_k);
                    (*nr).data.vals[0].write(med_v);
                    (*nr).data.len = 1;
                    set_edge(new_root, 0, left);
                    set_edge(new_root, 1, right);
                    if tracked_ptr.is_null() {
                        tracked_ptr = (*nr).data.vals[0].as_mut_ptr();
                    }
                    self.root = Some(InternalNode::as_leaf(new_root));
                    return tracked_ptr;
                };

                let pidx = left.as_ref().parent_idx as usize;
                let p = parent.as_ptr();
                let plen = (*p).data.len as usize;
                if plen < CAPACITY {
                    if pidx < plen {
                        ptr::copy((*p).data.keys.as_ptr().add(pidx), (*p).data.keys.as_mut_ptr().add(pidx + 1), plen - pidx);
                        ptr::copy((*p).data.vals.as_ptr().add(pidx), (*p).data.vals.as_mut_ptr().add(pidx + 1), plen - pidx);
                        ptr::copy((*p).edges.as_ptr().add(pidx + 1), (*p).edges.as_mut_ptr().add(pidx + 2), plen - pidx);
                    }
                    (*p).data.keys[pidx].write(med_k);
                    (*p).data.vals[pidx].write(med_v);
                    (*p).data.len = (plen + 1) as u16;
                    set_edge(parent, pidx + 1, right);
                    fix_child_parents(parent, pidx + 1, plen + 1);
                    if tracked_ptr.is_null() {
                        tracked_ptr = (*p).data.vals[pidx].as_mut_ptr();
                    }
                    return tracked_ptr;
                }

                // Parent internal node is full (11 keys, 12 edges): split into 5 left, 1 up, 6 right.
                let mut tmp_k: [MaybeUninit<K>; CAPACITY + 1] = MaybeUninit::uninit().assume_init();
                let mut tmp_v: [MaybeUninit<V>; CAPACITY + 1] = MaybeUninit::uninit().assume_init();
                let mut tmp_e: [MaybeUninit<NonNull<LeafNode<K, V>>>; CAPACITY + 2] =
                    MaybeUninit::uninit().assume_init();

                if pidx > 0 {
                    ptr::copy_nonoverlapping((*p).data.keys.as_ptr(), tmp_k.as_mut_ptr(), pidx);
                    ptr::copy_nonoverlapping((*p).data.vals.as_ptr(), tmp_v.as_mut_ptr(), pidx);
                }
                tmp_k[pidx].write(med_k);
                tmp_v[pidx].write(med_v);
                if pidx < CAPACITY {
                    ptr::copy_nonoverlapping((*p).data.keys.as_ptr().add(pidx), tmp_k.as_mut_ptr().add(pidx + 1), CAPACITY - pidx);
                    ptr::copy_nonoverlapping((*p).data.vals.as_ptr().add(pidx), tmp_v.as_mut_ptr().add(pidx + 1), CAPACITY - pidx);
                }

                ptr::copy_nonoverlapping((*p).edges.as_ptr(), tmp_e.as_mut_ptr(), pidx + 1);
                tmp_e[pidx + 1].write(right);
                if pidx < CAPACITY {
                    ptr::copy_nonoverlapping((*p).edges.as_ptr().add(pidx + 1), tmp_e.as_mut_ptr().add(pidx + 2), CAPACITY - pidx);
                }

                let left_len = MIN_LEN;
                let right_len = CAPACITY + 1 - left_len - 1;
                let new_right = InternalNode::new((*p).data.height);
                let nr = new_right.as_ptr();

                ptr::copy_nonoverlapping(tmp_k.as_ptr(), (*p).data.keys.as_mut_ptr(), left_len);
                ptr::copy_nonoverlapping(tmp_v.as_ptr(), (*p).data.vals.as_mut_ptr(), left_len);
                ptr::copy_nonoverlapping(tmp_e.as_ptr(), (*p).edges.as_mut_ptr(), left_len + 1);
                (*p).data.len = left_len as u16;
                fix_child_parents(parent, 0, left_len);

                med_k = tmp_k[left_len].assume_init_read();
                med_v = tmp_v[left_len].assume_init_read();

                ptr::copy_nonoverlapping(tmp_k.as_ptr().add(left_len + 1), (*nr).data.keys.as_mut_ptr(), right_len);
                ptr::copy_nonoverlapping(tmp_v.as_ptr().add(left_len + 1), (*nr).data.vals.as_mut_ptr(), right_len);
                ptr::copy_nonoverlapping(tmp_e.as_ptr().add(left_len + 1), (*nr).edges.as_mut_ptr(), right_len + 1);
                (*nr).data.len = right_len as u16;
                fix_child_parents(new_right, 0, right_len);

                if tracked_ptr.is_null() {
                    if pidx < left_len {
                        tracked_ptr = (*p).data.vals[pidx].as_mut_ptr();
                    } else if pidx > left_len {
                        tracked_ptr = (*nr).data.vals[pidx - left_len - 1].as_mut_ptr();
                    }
                    // if pidx == left_len, `tracked_ptr` stays null so outer parent gets it!
                }

                left = InternalNode::as_leaf(parent);
                right = InternalNode::as_leaf(new_right);
            }
        }
    }

    unsafe fn remove_at(&mut self, node: NonNull<LeafNode<K, V>>, idx: usize) -> (K, V) {
        unsafe {
            self.length -= 1;
            let mut leaf = node;
            let mut leaf_idx = idx;
            let removed_k;
            let removed_v;

            if node.as_ref().height > 0 {
                // Swap with predecessor leaf's last entry
                let left_child = (*as_internal(node).as_ptr()).edges[idx].assume_init();
                let pred = rightmost_leaf(left_child);
                let p_ptr = pred.as_ptr();
                let p_last = (*p_ptr).len as usize - 1;
                let n_ptr = node.as_ptr();
                removed_k = (*n_ptr).keys[idx].assume_init_read();
                removed_v = (*n_ptr).vals[idx].assume_init_read();
                (*n_ptr).keys[idx].write((*p_ptr).keys[p_last].assume_init_read());
                (*n_ptr).vals[idx].write((*p_ptr).vals[p_last].assume_init_read());
                leaf = pred;
                leaf_idx = p_last;
            } else {
                let n_ptr = node.as_ptr();
                removed_k = (*n_ptr).keys[idx].assume_init_read();
                removed_v = (*n_ptr).vals[idx].assume_init_read();
            }

            let l_ptr = leaf.as_ptr();
            let llen = (*l_ptr).len as usize;
            if leaf_idx + 1 < llen {
                ptr::copy((*l_ptr).keys.as_ptr().add(leaf_idx + 1), (*l_ptr).keys.as_mut_ptr().add(leaf_idx), llen - leaf_idx - 1);
                ptr::copy((*l_ptr).vals.as_ptr().add(leaf_idx + 1), (*l_ptr).vals.as_mut_ptr().add(leaf_idx), llen - leaf_idx - 1);
            }
            (*l_ptr).len = (llen - 1) as u16;

            self.rebalance_after_remove(leaf);
            (removed_k, removed_v)
        }
    }

    unsafe fn rebalance_after_remove(&mut self, mut cur: NonNull<LeafNode<K, V>>) {
        unsafe {
            loop {
                let c_len = cur.as_ref().len as usize;
                let Some(parent) = cur.as_ref().parent else {
                    // Root node
                    if c_len == 0 {
                        if cur.as_ref().height == 0 {
                            dealloc_node(cur);
                            self.root = None;
                        } else {
                            let new_root = (*as_internal(cur).as_ptr()).edges[0].assume_init();
                            (*new_root.as_ptr()).parent = None;
                            (*new_root.as_ptr()).parent_idx = 0;
                            dealloc_node(cur);
                            self.root = Some(new_root);
                        }
                    }
                    return;
                };

                if c_len >= MIN_LEN {
                    return;
                }

                let p = parent.as_ptr();
                let plen = (*p).data.len as usize;
                let pidx = cur.as_ref().parent_idx as usize;

                // 1. Try borrow from left sibling
                if pidx > 0 {
                    let left_sib = (*p).edges[pidx - 1].assume_init();
                    let l_len = left_sib.as_ref().len as usize;
                    if l_len > MIN_LEN {
                        borrow_from_left(parent, pidx - 1, left_sib, cur);
                        return;
                    }
                }

                // 2. Try borrow from right sibling
                if pidx < plen {
                    let right_sib = (*p).edges[pidx + 1].assume_init();
                    let r_len = right_sib.as_ref().len as usize;
                    if r_len > MIN_LEN {
                        borrow_from_right(parent, pidx, cur, right_sib);
                        return;
                    }
                }

                // 3. Merge with a sibling
                if pidx > 0 {
                    let left_sib = (*p).edges[pidx - 1].assume_init();
                    merge_siblings(parent, pidx - 1, left_sib, cur);
                } else {
                    let right_sib = (*p).edges[pidx + 1].assume_init();
                    merge_siblings(parent, pidx, cur, right_sib);
                }

                cur = InternalNode::as_leaf(parent);
            }
        }
    }

    pub fn retain<F>(&mut self, mut f: F)
    where
        K: Ord,
        F: FnMut(&K, &mut V) -> bool,
    {
        // Collect or step through safely via key/pop or drain-rebuild:
        // Rebuilding or draining keeps invariants 100% intact.
        let drained = mem::replace(self, Self::new());
        for (k, mut v) in drained.into_iter() {
            if f(&k, &mut v) {
                self.insert(k, v);
            }
        }
    }

    pub fn append(&mut self, other: &mut Self)
    where
        K: Ord,
    {
        if other.is_empty() {
            return;
        }
        let moved = mem::take(other);
        for (k, v) in moved {
            self.insert(k, v);
        }
    }

    pub fn split_off<Q: ?Sized>(&mut self, key: &Q) -> Self
    where
        K: Borrow<Q> + Ord,
        Q: Ord,
    {
        if self.is_empty() {
            return Self::new();
        }
        let mut right = Self::new();
        while let Some((k, v)) = self.pop_last() {
            if k.borrow() >= key {
                right.insert(k, v);
            } else {
                self.insert(k, v);
                break;
            }
        }
        right
    }

    #[inline]
    pub fn iter(&self) -> Iter<'_, K, V> {
        let (front, back) = match self.root {
            Some(root) if self.length > 0 => unsafe {
                let first = leftmost_leaf(root);
                let last_leaf = rightmost_leaf(root);
                let last_len = last_leaf.as_ref().len as usize;
                (
                    Some(CursorPos { node: first, idx: 0 }),
                    Some(CursorPos {
                        node: last_leaf,
                        idx: last_len - 1,
                    }),
                )
            },
            _ => (None, None),
        };
        Iter {
            front,
            back,
            len: self.length,
            _marker: PhantomData,
        }
    }

    #[inline]
    pub fn iter_mut(&mut self) -> IterMut<'_, K, V> {
        let (front, back) = match self.root {
            Some(root) if self.length > 0 => unsafe {
                let first = leftmost_leaf(root);
                let last_leaf = rightmost_leaf(root);
                let last_len = last_leaf.as_ref().len as usize;
                (
                    Some(CursorPos { node: first, idx: 0 }),
                    Some(CursorPos {
                        node: last_leaf,
                        idx: last_len - 1,
                    }),
                )
            },
            _ => (None, None),
        };
        IterMut {
            front,
            back,
            len: self.length,
            _marker: PhantomData,
        }
    }

    #[inline]
    pub fn keys(&self) -> Keys<'_, K, V> {
        Keys { inner: self.iter() }
    }

    #[inline]
    pub fn into_keys(self) -> IntoKeys<K, V> {
        IntoKeys {
            inner: self.into_iter(),
        }
    }

    #[inline]
    pub fn values(&self) -> Values<'_, K, V> {
        Values { inner: self.iter() }
    }

    #[inline]
    pub fn values_mut(&mut self) -> ValuesMut<'_, K, V> {
        ValuesMut {
            inner: self.iter_mut(),
        }
    }

    #[inline]
    pub fn into_values(self) -> IntoValues<K, V> {
        IntoValues {
            inner: self.into_iter(),
        }
    }

    pub fn range<T: ?Sized, R>(&self, range: R) -> Range<'_, K, V>
    where
        K: Borrow<T> + Ord,
        T: Ord,
        R: RangeBounds<T>,
    {
        let (front, back) = self.compute_range_cursors(&range);
        Range {
            front,
            back,
            _marker: PhantomData,
        }
    }

    pub fn range_mut<T: ?Sized, R>(&mut self, range: R) -> RangeMut<'_, K, V>
    where
        K: Borrow<T> + Ord,
        T: Ord,
        R: RangeBounds<T>,
    {
        let (front, back) = self.compute_range_cursors(&range);
        RangeMut {
            front,
            back,
            _marker: PhantomData,
        }
    }

    fn compute_range_cursors<T: ?Sized, R>(
        &self,
        range: &R,
    ) -> (Option<CursorPos<K, V>>, Option<CursorPos<K, V>>)
    where
        K: Borrow<T> + Ord,
        T: Ord,
        R: RangeBounds<T>,
    {
        match (range.start_bound(), range.end_bound()) {
            (Bound::Included(s), Bound::Included(e)) if s > e => {
                panic!("range start is greater than range end in BTreeMap");
            }
            (Bound::Included(s), Bound::Excluded(e)) if s > e => {
                panic!("range start is greater than range end in BTreeMap");
            }
            (Bound::Excluded(s), Bound::Included(e)) if s > e => {
                panic!("range start is greater than range end in BTreeMap");
            }
            (Bound::Excluded(s), Bound::Excluded(e)) if s >= e => {
                panic!("range start is greater than range end in BTreeMap");
            }
            _ => {}
        }
        let Some(root) = self.root else {
            return (None, None);
        };
        if self.length == 0 {
            return (None, None);
        }

        unsafe {
            let front = match range.start_bound() {
                Bound::Unbounded => Some(CursorPos {
                    node: leftmost_leaf(root),
                    idx: 0,
                }),
                Bound::Included(k) => lower_bound(root, k, true),
                Bound::Excluded(k) => lower_bound(root, k, false),
            };
            let back = match range.end_bound() {
                Bound::Unbounded => None,
                Bound::Included(k) => lower_bound(root, k, false),
                Bound::Excluded(k) => lower_bound(root, k, true),
            };
            (front, back)
        }
    }
}

unsafe fn lower_bound<K, V, Q: ?Sized>(
    mut cur: NonNull<LeafNode<K, V>>,
    key: &Q,
    inclusive: bool,
) -> Option<CursorPos<K, V>>
where
    K: Borrow<Q>,
    Q: Ord,
{
    unsafe {
        let mut candidate: Option<CursorPos<K, V>> = None;
        loop {
            let n = cur.as_ref();
            let len = n.len as usize;
            let mut idx = len;
            for i in 0..len {
                let k = n.keys[i].assume_init_ref().borrow();
                let ok = if inclusive { k >= key } else { k > key };
                if ok {
                    idx = i;
                    candidate = Some(CursorPos { node: cur, idx: i });
                    break;
                }
            }
            if n.height == 0 {
                return candidate;
            }
            cur = (*as_internal(cur).as_ptr()).edges[idx].assume_init();
        }
    }
}

unsafe fn borrow_from_left<K, V>(
    parent: NonNull<InternalNode<K, V>>,
    sep_idx: usize,
    left: NonNull<LeafNode<K, V>>,
    right: NonNull<LeafNode<K, V>>,
) {
    unsafe {
        let p = parent.as_ptr();
        let l = left.as_ptr();
        let r = right.as_ptr();
        let l_len = (*l).len as usize;
        let r_len = (*r).len as usize;

        if r_len > 0 {
            ptr::copy((*r).keys.as_ptr(), (*r).keys.as_mut_ptr().add(1), r_len);
            ptr::copy((*r).vals.as_ptr(), (*r).vals.as_mut_ptr().add(1), r_len);
        }
        (*r).keys[0].write((*p).data.keys[sep_idx].assume_init_read());
        (*r).vals[0].write((*p).data.vals[sep_idx].assume_init_read());
        (*r).len = (r_len + 1) as u16;

        (*p).data.keys[sep_idx].write((*l).keys[l_len - 1].assume_init_read());
        (*p).data.vals[sep_idx].write((*l).vals[l_len - 1].assume_init_read());

        if (*r).height > 0 {
            let li = as_internal(left).as_ptr();
            let ri = as_internal(right).as_ptr();
            ptr::copy((*ri).edges.as_ptr(), (*ri).edges.as_mut_ptr().add(1), r_len + 1);
            let moved_edge = (*li).edges[l_len].assume_init();
            (*ri).edges[0].write(moved_edge);
            fix_child_parents(as_internal(right), 0, r_len + 1);
        }
        (*l).len = (l_len - 1) as u16;
    }
}

unsafe fn borrow_from_right<K, V>(
    parent: NonNull<InternalNode<K, V>>,
    sep_idx: usize,
    left: NonNull<LeafNode<K, V>>,
    right: NonNull<LeafNode<K, V>>,
) {
    unsafe {
        let p = parent.as_ptr();
        let l = left.as_ptr();
        let r = right.as_ptr();
        let l_len = (*l).len as usize;
        let r_len = (*r).len as usize;

        (*l).keys[l_len].write((*p).data.keys[sep_idx].assume_init_read());
        (*l).vals[l_len].write((*p).data.vals[sep_idx].assume_init_read());
        (*l).len = (l_len + 1) as u16;

        (*p).data.keys[sep_idx].write((*r).keys[0].assume_init_read());
        (*p).data.vals[sep_idx].write((*r).vals[0].assume_init_read());

        if r_len > 1 {
            ptr::copy((*r).keys.as_ptr().add(1), (*r).keys.as_mut_ptr(), r_len - 1);
            ptr::copy((*r).vals.as_ptr().add(1), (*r).vals.as_mut_ptr(), r_len - 1);
        }

        if (*l).height > 0 {
            let ri = as_internal(right).as_ptr();
            let moved_edge = (*ri).edges[0].assume_init();
            set_edge(as_internal(left), l_len + 1, moved_edge);
            ptr::copy((*ri).edges.as_ptr().add(1), (*ri).edges.as_mut_ptr(), r_len);
            fix_child_parents(as_internal(right), 0, r_len - 1);
        }
        (*r).len = (r_len - 1) as u16;
    }
}

unsafe fn merge_siblings<K, V>(
    parent: NonNull<InternalNode<K, V>>,
    sep_idx: usize,
    left: NonNull<LeafNode<K, V>>,
    right: NonNull<LeafNode<K, V>>,
) {
    unsafe {
        let p = parent.as_ptr();
        let l = left.as_ptr();
        let r = right.as_ptr();
        let plen = (*p).data.len as usize;
        let l_len = (*l).len as usize;
        let r_len = (*r).len as usize;

        (*l).keys[l_len].write((*p).data.keys[sep_idx].assume_init_read());
        (*l).vals[l_len].write((*p).data.vals[sep_idx].assume_init_read());

        if r_len > 0 {
            ptr::copy_nonoverlapping((*r).keys.as_ptr(), (*l).keys.as_mut_ptr().add(l_len + 1), r_len);
            ptr::copy_nonoverlapping((*r).vals.as_ptr(), (*l).vals.as_mut_ptr().add(l_len + 1), r_len);
        }

        if (*l).height > 0 {
            let li = as_internal(left).as_ptr();
            let ri = as_internal(right).as_ptr();
            ptr::copy_nonoverlapping((*ri).edges.as_ptr(), (*li).edges.as_mut_ptr().add(l_len + 1), r_len + 1);
            fix_child_parents(as_internal(left), l_len + 1, l_len + 1 + r_len);
        }
        (*l).len = (l_len + 1 + r_len) as u16;

        dealloc_node(right);

        if sep_idx + 1 < plen {
            ptr::copy((*p).data.keys.as_ptr().add(sep_idx + 1), (*p).data.keys.as_mut_ptr().add(sep_idx), plen - sep_idx - 1);
            ptr::copy((*p).data.vals.as_ptr().add(sep_idx + 1), (*p).data.vals.as_mut_ptr().add(sep_idx), plen - sep_idx - 1);
            ptr::copy((*p).edges.as_ptr().add(sep_idx + 2), (*p).edges.as_mut_ptr().add(sep_idx + 1), plen - sep_idx - 1);
            fix_child_parents(parent, sep_idx + 1, plen - 1);
        }
        (*p).data.len = (plen - 1) as u16;
    }
}

unsafe fn drop_subtree<K, V>(node: NonNull<LeafNode<K, V>>) {
    unsafe {
        let len = node.as_ref().len as usize;
        let height = node.as_ref().height;
        if height > 0 {
            let in_ptr = as_internal(node).as_ptr();
            for i in 0..=len {
                let child = (*in_ptr).edges[i].assume_init();
                drop_subtree(child);
            }
        }
        let n_ptr = node.as_ptr();
        for i in 0..len {
            ptr::drop_in_place((*n_ptr).keys[i].as_mut_ptr());
            ptr::drop_in_place((*n_ptr).vals[i].as_mut_ptr());
        }
        dealloc_node(node);
    }
}

impl<#[cfg_attr(silk_rustc, may_dangle)] K, #[cfg_attr(silk_rustc, may_dangle)] V> Drop for BTreeMap<K, V> {
    fn drop(&mut self) {
        self.clear();
    }
}

unsafe fn clone_subtree<K: Clone, V: Clone>(
    src: NonNull<LeafNode<K, V>>,
    parent: Option<NonNull<InternalNode<K, V>>>,
    parent_idx: u16,
) -> NonNull<LeafNode<K, V>> {
    unsafe {
        let s = src.as_ref();
        let len = s.len as usize;
        let height = s.height;
        if height == 0 {
            let dst = LeafNode::new(0);
            let d = dst.as_ptr();
            (*d).parent = parent;
            (*d).parent_idx = parent_idx;
            for i in 0..len {
                (*d).keys[i].write(s.keys[i].assume_init_ref().clone());
                (*d).vals[i].write(s.vals[i].assume_init_ref().clone());
                (*d).len = (i + 1) as u16;
            }
            dst
        } else {
            let si = as_internal(src).as_ref();
            let dst = InternalNode::new(height);
            let d = dst.as_ptr();
            (*d).data.parent = parent;
            (*d).data.parent_idx = parent_idx;
            for i in 0..len {
                (*d).data.keys[i].write(s.keys[i].assume_init_ref().clone());
                (*d).data.vals[i].write(s.vals[i].assume_init_ref().clone());
                (*d).data.len = (i + 1) as u16;
            }
            for i in 0..=len {
                let child = clone_subtree(si.edges[i].assume_init(), Some(dst), i as u16);
                (*d).edges[i].write(child);
            }
            InternalNode::as_leaf(dst)
        }
    }
}

impl<K: Clone, V: Clone> Clone for BTreeMap<K, V> {
    fn clone(&self) -> Self {
        match self.root {
            None => Self::new(),
            Some(root) => Self {
                root: Some(unsafe { clone_subtree(root, None, 0) }),
                length: self.length,
                _marker: PhantomData,
            },
        }
    }
}

impl<K, V> Default for BTreeMap<K, V> {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl<K: fmt::Debug, V: fmt::Debug> fmt::Debug for BTreeMap<K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}

impl<K: PartialEq, V: PartialEq> PartialEq for BTreeMap<K, V> {
    fn eq(&self, other: &Self) -> bool {
        self.len() == other.len() && self.iter().eq(other.iter())
    }
}

impl<K: Eq, V: Eq> Eq for BTreeMap<K, V> {}

impl<K: PartialOrd, V: PartialOrd> PartialOrd for BTreeMap<K, V> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        self.iter().partial_cmp(other.iter())
    }
}

impl<K: Ord, V: Ord> Ord for BTreeMap<K, V> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.iter().cmp(other.iter())
    }
}

impl<K: Hash, V: Hash> Hash for BTreeMap<K, V> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.len().hash(state);
        for elt in self {
            elt.hash(state);
        }
    }
}

impl<K: Borrow<Q> + Ord, Q: ?Sized + Ord, V> Index<&Q> for BTreeMap<K, V> {
    type Output = V;

    #[inline]
    fn index(&self, key: &Q) -> &V {
        self.get(key).expect("no entry found for key")
    }
}

impl<K: Ord, V> FromIterator<(K, V)> for BTreeMap<K, V> {
    fn from_iter<T: IntoIterator<Item = (K, V)>>(iter: T) -> Self {
        let mut map = Self::new();
        map.extend(iter);
        map
    }
}

impl<K: Ord, V> Extend<(K, V)> for BTreeMap<K, V> {
    fn extend<T: IntoIterator<Item = (K, V)>>(&mut self, iter: T) {
        for (k, v) in iter {
            self.insert(k, v);
        }
    }
}

impl<'a, K: Ord + Copy, V: Copy> Extend<(&'a K, &'a V)> for BTreeMap<K, V> {
    fn extend<T: IntoIterator<Item = (&'a K, &'a V)>>(&mut self, iter: T) {
        for (&k, &v) in iter {
            self.insert(k, v);
        }
    }
}

impl<K: Ord, V, const N: usize> From<[(K, V); N]> for BTreeMap<K, V> {
    fn from(arr: [(K, V); N]) -> Self {
        Self::from_iter(arr)
    }
}

// --- Entry API ---
pub enum Entry<'a, K: 'a, V: 'a> {
    Vacant(VacantEntry<'a, K, V>),
    Occupied(OccupiedEntry<'a, K, V>),
}

pub struct VacantEntry<'a, K: 'a, V: 'a> {
    map: &'a mut BTreeMap<K, V>,
    key: K,
    node: Option<NonNull<LeafNode<K, V>>>,
    idx: usize,
}

pub struct OccupiedEntry<'a, K: 'a, V: 'a> {
    map: &'a mut BTreeMap<K, V>,
    node: NonNull<LeafNode<K, V>>,
    idx: usize,
}

impl<'a, K: Ord, V> Entry<'a, K, V> {
    pub fn or_insert(self, default: V) -> &'a mut V {
        match self {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => entry.insert(default),
        }
    }

    pub fn or_insert_with<F: FnOnce() -> V>(self, default: F) -> &'a mut V {
        match self {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => entry.insert(default()),
        }
    }

    pub fn or_insert_with_key<F: FnOnce(&K) -> V>(self, default: F) -> &'a mut V {
        match self {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                let value = default(entry.key());
                entry.insert(value)
            }
        }
    }

    pub fn key(&self) -> &K {
        match *self {
            Entry::Occupied(ref entry) => entry.key(),
            Entry::Vacant(ref entry) => entry.key(),
        }
    }

    pub fn and_modify<F: FnOnce(&mut V)>(self, f: F) -> Self {
        match self {
            Entry::Occupied(mut entry) => {
                f(entry.get_mut());
                Entry::Occupied(entry)
            }
            Entry::Vacant(entry) => Entry::Vacant(entry),
        }
    }

    pub fn or_default(self) -> &'a mut V
    where
        V: Default,
    {
        match self {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => entry.insert(Default::default()),
        }
    }
}

impl<'a, K: Ord, V> VacantEntry<'a, K, V> {
    #[inline]
    pub fn key(&self) -> &K {
        &self.key
    }

    #[inline]
    pub fn into_key(self) -> K {
        self.key
    }

    pub fn insert(self, value: V) -> &'a mut V {
        unsafe {
            match self.node {
                None => {
                    let leaf = LeafNode::new(0);
                    let l = leaf.as_ptr();
                    (*l).keys[0].write(self.key);
                    (*l).vals[0].write(value);
                    (*l).len = 1;
                    self.map.root = Some(leaf);
                    self.map.length = 1;
                    (*l).vals[0].assume_init_mut()
                }
                Some(leaf) => {
                    let ptr = self.map.insert_at(leaf, self.idx, self.key, value);
                    &mut *ptr
                }
            }
        }
    }
}

impl<'a, K, V> OccupiedEntry<'a, K, V> {
    #[inline]
    pub fn key(&self) -> &K {
        unsafe { (*self.node.as_ptr()).keys[self.idx].assume_init_ref() }
    }

    #[inline]
    pub fn remove_entry(self) -> (K, V) {
        unsafe { self.map.remove_at(self.node, self.idx) }
    }

    #[inline]
    pub fn get(&self) -> &V {
        unsafe { (*self.node.as_ptr()).vals[self.idx].assume_init_ref() }
    }

    #[inline]
    pub fn get_mut(&mut self) -> &mut V {
        unsafe { (*self.node.as_ptr()).vals[self.idx].assume_init_mut() }
    }

    #[inline]
    pub fn into_mut(self) -> &'a mut V {
        unsafe { (*self.node.as_ptr()).vals[self.idx].assume_init_mut() }
    }

    #[inline]
    pub fn insert(&mut self, value: V) -> V {
        mem::replace(self.get_mut(), value)
    }

    #[inline]
    pub fn remove(self) -> V {
        self.remove_entry().1
    }
}

impl<K: fmt::Debug + Ord, V: fmt::Debug> fmt::Debug for Entry<'_, K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Entry::Vacant(ref v) => f.debug_tuple("Entry").field(v).finish(),
            Entry::Occupied(ref o) => f.debug_tuple("Entry").field(o).finish(),
        }
    }
}

impl<K: fmt::Debug + Ord, V: fmt::Debug> fmt::Debug for VacantEntry<'_, K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("VacantEntry").field(self.key()).finish()
    }
}

impl<K: fmt::Debug + Ord, V: fmt::Debug> fmt::Debug for OccupiedEntry<'_, K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OccupiedEntry")
            .field("key", self.key())
            .field("value", self.get())
            .finish()
    }
}

// --- Iterators ---
pub struct Iter<'a, K: 'a, V: 'a> {
    front: Option<CursorPos<K, V>>,
    back: Option<CursorPos<K, V>>,
    len: usize,
    _marker: PhantomData<&'a (K, V)>,
}

impl<'a, K, V> Iterator for Iter<'a, K, V> {
    type Item = (&'a K, &'a V);

    fn next(&mut self) -> Option<Self::Item> {
        if self.len == 0 {
            return None;
        }
        let pos = self.front?;
        self.len -= 1;
        self.front = if self.len == 0 {
            None
        } else {
            unsafe { step_forward(pos) }
        };
        unsafe {
            let n = &*pos.node.as_ptr();
            Some((n.keys[pos.idx].assume_init_ref(), n.vals[pos.idx].assume_init_ref()))
        }
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.len, Some(self.len))
    }
}

impl<'a, K, V> DoubleEndedIterator for Iter<'a, K, V> {
    fn next_back(&mut self) -> Option<Self::Item> {
        if self.len == 0 {
            return None;
        }
        let pos = self.back?;
        self.len -= 1;
        self.back = if self.len == 0 {
            None
        } else {
            unsafe { step_backward(pos) }
        };
        unsafe {
            let n = &*pos.node.as_ptr();
            Some((n.keys[pos.idx].assume_init_ref(), n.vals[pos.idx].assume_init_ref()))
        }
    }
}

impl<K, V> ExactSizeIterator for Iter<'_, K, V> {
    #[inline]
    fn len(&self) -> usize {
        self.len
    }
}

impl<K, V> FusedIterator for Iter<'_, K, V> {}

impl<K, V> Clone for Iter<'_, K, V> {
    fn clone(&self) -> Self {
        Self {
            front: self.front,
            back: self.back,
            len: self.len,
            _marker: PhantomData,
        }
    }
}

pub struct IterMut<'a, K: 'a, V: 'a> {
    front: Option<CursorPos<K, V>>,
    back: Option<CursorPos<K, V>>,
    len: usize,
    _marker: PhantomData<&'a mut (K, V)>,
}

impl<'a, K, V> Iterator for IterMut<'a, K, V> {
    type Item = (&'a K, &'a mut V);

    fn next(&mut self) -> Option<Self::Item> {
        if self.len == 0 {
            return None;
        }
        let pos = self.front?;
        self.len -= 1;
        self.front = if self.len == 0 {
            None
        } else {
            unsafe { step_forward(pos) }
        };
        unsafe {
            let n = &mut *pos.node.as_ptr();
            Some((n.keys[pos.idx].assume_init_ref(), n.vals[pos.idx].assume_init_mut()))
        }
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.len, Some(self.len))
    }
}

impl<'a, K, V> DoubleEndedIterator for IterMut<'a, K, V> {
    fn next_back(&mut self) -> Option<Self::Item> {
        if self.len == 0 {
            return None;
        }
        let pos = self.back?;
        self.len -= 1;
        self.back = if self.len == 0 {
            None
        } else {
            unsafe { step_backward(pos) }
        };
        unsafe {
            let n = &mut *pos.node.as_ptr();
            Some((n.keys[pos.idx].assume_init_ref(), n.vals[pos.idx].assume_init_mut()))
        }
    }
}

impl<K, V> ExactSizeIterator for IterMut<'_, K, V> {
    #[inline]
    fn len(&self) -> usize {
        self.len
    }
}

impl<K, V> FusedIterator for IterMut<'_, K, V> {}

pub struct IntoIter<K, V> {
    map: BTreeMap<K, V>,
}

impl<K, V> Iterator for IntoIter<K, V> {
    type Item = (K, V);

    #[inline]
    fn next(&mut self) -> Option<(K, V)> {
        self.map.pop_first()
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.map.len(), Some(self.map.len()))
    }
}

impl<K, V> DoubleEndedIterator for IntoIter<K, V> {
    #[inline]
    fn next_back(&mut self) -> Option<(K, V)> {
        self.map.pop_last()
    }
}

impl<K, V> ExactSizeIterator for IntoIter<K, V> {
    #[inline]
    fn len(&self) -> usize {
        self.map.len()
    }
}

impl<K, V> FusedIterator for IntoIter<K, V> {}

impl<K, V> IntoIterator for BTreeMap<K, V> {
    type Item = (K, V);
    type IntoIter = IntoIter<K, V>;

    #[inline]
    fn into_iter(self) -> IntoIter<K, V> {
        IntoIter { map: self }
    }
}

impl<'a, K, V> IntoIterator for &'a BTreeMap<K, V> {
    type Item = (&'a K, &'a V);
    type IntoIter = Iter<'a, K, V>;

    #[inline]
    fn into_iter(self) -> Iter<'a, K, V> {
        self.iter()
    }
}

impl<'a, K, V> IntoIterator for &'a mut BTreeMap<K, V> {
    type Item = (&'a K, &'a mut V);
    type IntoIter = IterMut<'a, K, V>;

    #[inline]
    fn into_iter(self) -> IterMut<'a, K, V> {
        self.iter_mut()
    }
}

pub struct Keys<'a, K: 'a, V: 'a> {
    inner: Iter<'a, K, V>,
}

impl<'a, K, V> Iterator for Keys<'a, K, V> {
    type Item = &'a K;
    #[inline]
    fn next(&mut self) -> Option<&'a K> {
        self.inner.next().map(|(k, _)| k)
    }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl<'a, K, V> DoubleEndedIterator for Keys<'a, K, V> {
    #[inline]
    fn next_back(&mut self) -> Option<&'a K> {
        self.inner.next_back().map(|(k, _)| k)
    }
}

impl<K, V> ExactSizeIterator for Keys<'_, K, V> {
    #[inline]
    fn len(&self) -> usize {
        self.inner.len()
    }
}

impl<K, V> FusedIterator for Keys<'_, K, V> {}

impl<K, V> Clone for Keys<'_, K, V> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

pub struct Values<'a, K: 'a, V: 'a> {
    inner: Iter<'a, K, V>,
}

impl<'a, K, V> Iterator for Values<'a, K, V> {
    type Item = &'a V;
    #[inline]
    fn next(&mut self) -> Option<&'a V> {
        self.inner.next().map(|(_, v)| v)
    }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl<'a, K, V> DoubleEndedIterator for Values<'a, K, V> {
    #[inline]
    fn next_back(&mut self) -> Option<&'a V> {
        self.inner.next_back().map(|(_, v)| v)
    }
}

impl<K, V> ExactSizeIterator for Values<'_, K, V> {
    #[inline]
    fn len(&self) -> usize {
        self.inner.len()
    }
}

impl<K, V> FusedIterator for Values<'_, K, V> {}

impl<K, V> Clone for Values<'_, K, V> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

pub struct ValuesMut<'a, K: 'a, V: 'a> {
    inner: IterMut<'a, K, V>,
}

impl<'a, K, V> Iterator for ValuesMut<'a, K, V> {
    type Item = &'a mut V;
    #[inline]
    fn next(&mut self) -> Option<&'a mut V> {
        self.inner.next().map(|(_, v)| v)
    }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl<'a, K, V> DoubleEndedIterator for ValuesMut<'a, K, V> {
    #[inline]
    fn next_back(&mut self) -> Option<&'a mut V> {
        self.inner.next_back().map(|(_, v)| v)
    }
}

impl<K, V> ExactSizeIterator for ValuesMut<'_, K, V> {
    #[inline]
    fn len(&self) -> usize {
        self.inner.len()
    }
}

impl<K, V> FusedIterator for ValuesMut<'_, K, V> {}

pub struct IntoKeys<K, V> {
    inner: IntoIter<K, V>,
}

impl<K, V> Iterator for IntoKeys<K, V> {
    type Item = K;
    #[inline]
    fn next(&mut self) -> Option<K> {
        self.inner.next().map(|(k, _)| k)
    }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl<K, V> DoubleEndedIterator for IntoKeys<K, V> {
    #[inline]
    fn next_back(&mut self) -> Option<K> {
        self.inner.next_back().map(|(k, _)| k)
    }
}

impl<K, V> ExactSizeIterator for IntoKeys<K, V> {
    #[inline]
    fn len(&self) -> usize {
        self.inner.len()
    }
}

impl<K, V> FusedIterator for IntoKeys<K, V> {}

pub struct IntoValues<K, V> {
    inner: IntoIter<K, V>,
}

impl<K, V> Iterator for IntoValues<K, V> {
    type Item = V;
    #[inline]
    fn next(&mut self) -> Option<V> {
        self.inner.next().map(|(_, v)| v)
    }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl<K, V> DoubleEndedIterator for IntoValues<K, V> {
    #[inline]
    fn next_back(&mut self) -> Option<V> {
        self.inner.next_back().map(|(_, v)| v)
    }
}

impl<K, V> ExactSizeIterator for IntoValues<K, V> {
    #[inline]
    fn len(&self) -> usize {
        self.inner.len()
    }
}

impl<K, V> FusedIterator for IntoValues<K, V> {}

pub struct Range<'a, K: 'a, V: 'a> {
    front: Option<CursorPos<K, V>>,
    back: Option<CursorPos<K, V>>,
    _marker: PhantomData<&'a (K, V)>,
}

impl<'a, K, V> Iterator for Range<'a, K, V> {
    type Item = (&'a K, &'a V);

    fn next(&mut self) -> Option<Self::Item> {
        let pos = self.front?;
        if self.front == self.back {
            self.front = None;
            return None;
        }
        self.front = unsafe { step_forward(pos) };
        unsafe {
            let n = &*pos.node.as_ptr();
            Some((n.keys[pos.idx].assume_init_ref(), n.vals[pos.idx].assume_init_ref()))
        }
    }
}

impl<'a, K, V> DoubleEndedIterator for Range<'a, K, V> {
    fn next_back(&mut self) -> Option<Self::Item> {
        let f = self.front?;
        if self.front == self.back {
            self.front = None;
            return None;
        }
        let prev = match self.back {
            Some(b) => unsafe { step_backward(b)? },
            None => {
                // `back == None` means end of tree: find root via `f` then rightmost leaf
                let mut root = f.node;
                unsafe {
                    while let Some(p) = root.as_ref().parent {
                        root = InternalNode::as_leaf(p);
                    }
                    let rl = rightmost_leaf(root);
                    let rlen = rl.as_ref().len as usize;
                    CursorPos {
                        node: rl,
                        idx: rlen - 1,
                    }
                }
            }
        };
        self.back = Some(prev);
        unsafe {
            let n = &*prev.node.as_ptr();
            Some((n.keys[prev.idx].assume_init_ref(), n.vals[prev.idx].assume_init_ref()))
        }
    }
}

impl<K, V> FusedIterator for Range<'_, K, V> {}

impl<K, V> Clone for Range<'_, K, V> {
    fn clone(&self) -> Self {
        Self {
            front: self.front,
            back: self.back,
            _marker: PhantomData,
        }
    }
}

pub struct RangeMut<'a, K: 'a, V: 'a> {
    front: Option<CursorPos<K, V>>,
    back: Option<CursorPos<K, V>>,
    _marker: PhantomData<&'a mut (K, V)>,
}

impl<'a, K, V> Iterator for RangeMut<'a, K, V> {
    type Item = (&'a K, &'a mut V);

    fn next(&mut self) -> Option<Self::Item> {
        let pos = self.front?;
        if self.front == self.back {
            self.front = None;
            return None;
        }
        self.front = unsafe { step_forward(pos) };
        unsafe {
            let n = &mut *pos.node.as_ptr();
            Some((n.keys[pos.idx].assume_init_ref(), n.vals[pos.idx].assume_init_mut()))
        }
    }
}

impl<'a, K, V> DoubleEndedIterator for RangeMut<'a, K, V> {
    fn next_back(&mut self) -> Option<Self::Item> {
        let f = self.front?;
        if self.front == self.back {
            self.front = None;
            return None;
        }
        let prev = match self.back {
            Some(b) => unsafe { step_backward(b)? },
            None => {
                let mut root = f.node;
                unsafe {
                    while let Some(p) = root.as_ref().parent {
                        root = InternalNode::as_leaf(p);
                    }
                    let rl = rightmost_leaf(root);
                    let rlen = rl.as_ref().len as usize;
                    CursorPos {
                        node: rl,
                        idx: rlen - 1,
                    }
                }
            }
        };
        self.back = Some(prev);
        unsafe {
            let n = &mut *prev.node.as_ptr();
            Some((n.keys[prev.idx].assume_init_ref(), n.vals[prev.idx].assume_init_mut()))
        }
    }
}

impl<K, V> FusedIterator for RangeMut<'_, K, V> {}

impl<'a, K, V> IterMut<'a, K, V> {
    /// What is left, for reading.
    fn as_iter(&self) -> Iter<'_, K, V> {
        Iter {
            front: self.front,
            back: self.back,
            len: self.len,
            _marker: PhantomData,
        }
    }
}

impl<K, V> fmt::Debug for Iter<'_, K, V>
where
    K: fmt::Debug,
    V: fmt::Debug,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.clone()).finish()
    }
}

impl<K, V> fmt::Debug for IterMut<'_, K, V>
where
    K: fmt::Debug,
    V: fmt::Debug,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.as_iter()).finish()
    }
}

impl<K, V> fmt::Debug for IntoIter<K, V>
where
    K: fmt::Debug,
    V: fmt::Debug,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.map.iter()).finish()
    }
}

impl<K, V> fmt::Debug for Keys<'_, K, V>
where
    K: fmt::Debug,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.clone()).finish()
    }
}

impl<K, V> fmt::Debug for Values<'_, K, V>
where
    V: fmt::Debug,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.clone()).finish()
    }
}

impl<K, V> fmt::Debug for ValuesMut<'_, K, V>
where
    V: fmt::Debug,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.inner.as_iter().map(|(_, v)| v)).finish()
    }
}

impl<K, V> fmt::Debug for IntoKeys<K, V>
where
    K: fmt::Debug,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.inner.map.keys()).finish()
    }
}

impl<K, V> fmt::Debug for IntoValues<K, V>
where
    V: fmt::Debug,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.inner.map.values()).finish()
    }
}

impl<K, V> fmt::Debug for Range<'_, K, V>
where
    K: fmt::Debug,
    V: fmt::Debug,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.clone()).finish()
    }
}
