use alloc_crate::boxed::Box;
use core::borrow::Borrow;
use core::fmt;
use core::hash::{BuildHasher, Hash, Hasher};
use core::iter::{FromIterator, FusedIterator};
use core::marker::PhantomData;
use core::mem::{self, MaybeUninit};
use core::ops::Index;
use core::ptr::{self, NonNull};
use core::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};

mod more;
pub use more::ExtractIf;

use crate::alloc::{alloc, dealloc, handle_alloc_error, Layout};
use crate::collections::TryReserveError;
use crate::sys::unix::{clock_gettime, Timespec, CLOCK_MONOTONIC};

// ============================================================================
// SipHash-1-3 (`DefaultHasher`) and `RandomState`
// ============================================================================

const DEFAULT_K0: u64 = 0x736f6d6570736575;
const DEFAULT_K1: u64 = 0x646f72616e646f6d;

#[inline]
fn sipround(v0: &mut u64, v1: &mut u64, v2: &mut u64, v3: &mut u64) {
    *v0 = v0.wrapping_add(*v1);
    *v1 = v1.rotate_left(13);
    *v1 ^= *v0;
    *v0 = v0.rotate_left(32);

    *v2 = v2.wrapping_add(*v3);
    *v3 = v3.rotate_left(16);
    *v3 ^= *v2;

    *v0 = v0.wrapping_add(*v3);
    *v3 = v3.rotate_left(21);
    *v3 ^= *v0;

    *v2 = v2.wrapping_add(*v1);
    *v1 = v1.rotate_left(17);
    *v1 ^= *v2;
    *v2 = v2.rotate_left(32);
}

#[derive(Clone, Debug)]
pub struct DefaultHasher {
    k0: u64,
    k1: u64,
    length: usize,
    v0: u64,
    v1: u64,
    v2: u64,
    v3: u64,
    tail: u64,
    ntail: usize,
}

impl DefaultHasher {
    #[inline]
    pub fn new() -> Self {
        Self::new_with_keys(0, 0)
    }

    #[inline]
    fn new_with_keys(k0: u64, k1: u64) -> Self {
        Self {
            k0,
            k1,
            length: 0,
            v0: k0 ^ DEFAULT_K0,
            v1: k1 ^ DEFAULT_K1,
            v2: k0 ^ 0x6c7967656e657261,
            v3: k1 ^ 0x7465646279746573,
            tail: 0,
            ntail: 0,
        }
    }

    /// Hashes the `size` bytes of `bytes`, the first one lowest. `size` is 1 to 8.
    #[inline]
    fn feed(&mut self, bytes: u64, size: usize) {
        self.length = self.length.wrapping_add(size);
        self.tail |= bytes << (8 * self.ntail);
        let held = self.ntail + size;
        if held < 8 {
            self.ntail = held;
            return;
        }
        self.compress_block(self.tail);
        // What did not fit is in the highest bytes.
        self.tail = if self.ntail == 0 { 0 } else { bytes >> (8 * (8 - self.ntail)) };
        self.ntail = held - 8;
    }

    #[inline]
    fn compress_block(&mut self, m: u64) {
        self.v3 ^= m;
        sipround(&mut self.v0, &mut self.v1, &mut self.v2, &mut self.v3);
        self.v0 ^= m;
    }
}

impl Default for DefaultHasher {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl Hasher for DefaultHasher {
    fn write(&mut self, msg: &[u8]) {
        let mut blocks = msg.chunks_exact(8);
        for block in &mut blocks {
            self.feed(u64::from_le(unsafe { ptr::read_unaligned(block.as_ptr() as *const u64) }), 8);
        }
        let rest = blocks.remainder();
        if !rest.is_empty() {
            let mut last = 0;
            for (i, b) in rest.iter().enumerate() {
                last |= (*b as u64) << (8 * i);
            }
            self.feed(last, rest.len());
        }
    }

    #[inline]
    fn write_u8(&mut self, i: u8) {
        self.feed(i as u64, 1);
    }

    #[inline]
    fn write_u16(&mut self, i: u16) {
        self.feed(i.to_le() as u64, 2);
    }

    #[inline]
    fn write_u32(&mut self, i: u32) {
        self.feed(i.to_le() as u64, 4);
    }

    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.feed(i.to_le(), 8);
    }

    #[inline]
    fn write_usize(&mut self, i: usize) {
        self.feed(i.to_le() as u64, mem::size_of::<usize>());
    }

    fn finish(&self) -> u64 {
        let mut v0 = self.v0;
        let mut v1 = self.v1;
        let mut v2 = self.v2;
        let mut v3 = self.v3;
        let b = ((self.length as u64) << 56) | self.tail;

        v3 ^= b;
        sipround(&mut v0, &mut v1, &mut v2, &mut v3);
        v0 ^= b;

        v2 ^= 0xff;
        sipround(&mut v0, &mut v1, &mut v2, &mut v3);
        sipround(&mut v0, &mut v1, &mut v2, &mut v3);
        sipround(&mut v0, &mut v1, &mut v2, &mut v3);

        let _ = (self.k0, self.k1);
        v0 ^ v1 ^ v2 ^ v3
    }
}

static SEED_COUNTER: AtomicU64 = AtomicU64::new(0x9e3779b97f4a7c15);

#[inline]
fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e3779b97f4a7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}

#[derive(Clone)]
pub struct RandomState {
    k0: u64,
    k1: u64,
}

impl RandomState {
    #[inline]
    pub fn new() -> Self {
        let cnt = SEED_COUNTER.fetch_add(1, AtomicOrdering::Relaxed);
        let mut ts = Timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        unsafe {
            let _ = clock_gettime(CLOCK_MONOTONIC, &mut ts);
        }
        let stack_addr = &ts as *const Timespec as usize as u64;
        let mix = cnt
            ^ (ts.tv_nsec as u64).wrapping_mul(0x517cc1b727220a95)
            ^ (ts.tv_sec as u64)
            ^ stack_addr;
        Self {
            k0: splitmix64(mix),
            k1: splitmix64(mix ^ 0xa0761d6478bd642f),
        }
    }
}

impl fmt::Debug for RandomState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RandomState").finish_non_exhaustive()
    }
}

impl Default for RandomState {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl BuildHasher for RandomState {
    type Hasher = DefaultHasher;

    #[inline]
    fn build_hasher(&self) -> DefaultHasher {
        DefaultHasher::new_with_keys(self.k0, self.k1)
    }
}

// ============================================================================
// Flat Control-Byte Open-Addressed Hash Table (`HashMap`)
// ============================================================================

const CTRL_EMPTY: u8 = 0xFF;
const CTRL_DELETED: u8 = 0x80;

#[inline]
fn h2(hash: u64) -> u8 {
    ((hash >> 57) as u8) & 0x7F
}

#[inline]
fn is_full(tag: u8) -> bool {
    tag < 0x80
}

/// The control bytes that are looked at together. The order of the entries depends on it, so it is
/// the one that the vector instructions of the target give.
#[cfg(target_arch = "x86_64")]
const GROUP: usize = 16;
#[cfg(not(target_arch = "x86_64"))]
const GROUP: usize = 8;

const HIGH_BITS: u64 = 0x8080_8080_8080_8080;

#[repr(packed)]
struct Unaligned(u64);

/// Eight control bytes, the first one lowest: all targets are little-endian. Written without
/// calls, as they cost much where nothing is inlined.
macro_rules! ctrl_word {
    ($ctrl:expr, $at:expr) => {
        unsafe { (*(($ctrl as usize + $at) as *const Unaligned)).0 }
    };
}

/// Sets a control byte, and its copy behind the last one, which a group that wraps around reads.
#[inline]
unsafe fn set_ctrl(ctrl: *mut u8, cap: usize, idx: usize, value: u8) {
    unsafe {
        *ctrl.add(idx) = value;
        *ctrl.add((idx.wrapping_sub(GROUP) & (cap - 1)) + GROUP) = value;
    }
}

/// The first free slot of the group at `pos`, which may lie behind the last one.
#[inline]
unsafe fn free_in_group(ctrl: *const u8, pos: usize) -> Option<usize> {
    let mut at = pos;
    while at < pos + GROUP {
        let free = ctrl_word!(ctrl, at) & HIGH_BITS;
        if free != 0 {
            return Some(at + free.trailing_zeros() as usize / 8);
        }
        at += 8;
    }
    None
}

/// The first free slot for `hash` in a table that has one.
#[inline]
unsafe fn free_slot(ctrl: *const u8, cap: usize, hash: u64) -> usize {
    let mask = cap - 1;
    let mut pos = hash as usize & mask;
    if !is_full(unsafe { *ctrl.add(pos) }) {
        return pos;
    }
    let mut stride = 0;
    loop {
        if let Some(free) = unsafe { free_in_group(ctrl, pos) } {
            let idx = free & mask;
            // A table smaller than a group has empty bytes that stand for no slot.
            if is_full(unsafe { *ctrl.add(idx) }) {
                return unsafe { free_in_group(ctrl, 0) }.unwrap_or(0);
            }
            return idx;
        }
        stride += GROUP;
        pos = (pos + stride) & mask;
    }
}

/// Marks a slot as free again, and tells whether searches may end there.
#[inline]
pub(super) unsafe fn erase(ctrl: *mut u8, cap: usize, idx: usize) -> bool {
    let is_empty = |slot: usize| unsafe { *ctrl.add(slot) == CTRL_EMPTY };
    // Whether some group around the slot has no empty byte.
    let before = idx.wrapping_sub(GROUP) & (cap - 1);
    let mut run = 0;
    while run < GROUP && !is_empty(idx + run) {
        run += 1;
    }
    let mut back = 0;
    while run < GROUP && back < GROUP && !is_empty(before + GROUP - 1 - back) {
        run += 1;
        back += 1;
    }
    let empty = run < GROUP;
    unsafe { set_ctrl(ctrl, cap, idx, if empty { CTRL_EMPTY } else { CTRL_DELETED }) };
    empty
}

#[inline]
fn max_load_for_cap(cap: usize) -> usize {
    if cap <= 8 { cap.saturating_sub(1) } else { cap / 8 * 7 }
}

/// How many slots a table needs for `items` entries of `size` bytes.
fn slots_for(items: usize, size: usize) -> Option<usize> {
    if items < 15 {
        let least = match (GROUP, size) {
            (16, 0..=1) => 14,
            (16, 2..=3) | (8, 0..=1) => 7,
            _ => 3,
        };
        return Some(match items.max(least) {
            0..=3 => 4,
            4..=7 => 8,
            _ => 16,
        });
    }
    (items.checked_mul(8)? / 7).checked_next_power_of_two()
}

#[inline]
fn make_hash<Q: ?Sized + Hash, S: BuildHasher>(builder: &S, val: &Q) -> u64 {
    let mut h = builder.build_hasher();
    val.hash(&mut h);
    h.finish()
}

pub struct HashMap<K, V, S = RandomState> {
    ptr: NonNull<u8>,
    cap: usize,
    len: usize,
    growth_left: usize,
    hash_builder: S,
    _marker: PhantomData<(K, V)>,
}

unsafe impl<K: Send, V: Send, S: Send> Send for HashMap<K, V, S> {}
unsafe impl<K: Sync, V: Sync, S: Sync> Sync for HashMap<K, V, S> {}

#[inline]
fn table_layout<K, V>(cap: usize) -> Result<(Layout, usize), TryReserveError> {
    let buckets_bytes = cap
        .checked_mul(mem::size_of::<(K, V)>())
        .ok_or(TryReserveError::CapacityOverflow)?;
    let total_bytes = buckets_bytes
        .checked_add(cap + GROUP)
        .ok_or(TryReserveError::CapacityOverflow)?;
    let align = mem::align_of::<(K, V)>().max(1);
    let layout = Layout::from_size_align(total_bytes, align)
        .map_err(|_| TryReserveError::CapacityOverflow)?;
    Ok((layout, buckets_bytes))
}

impl<K, V> HashMap<K, V, RandomState> {
    #[inline]
    pub fn new() -> Self {
        Self::with_hasher(RandomState::new())
    }

    #[inline]
    pub fn with_capacity(capacity: usize) -> Self {
        Self::with_capacity_and_hasher(capacity, RandomState::new())
    }
}

impl<K, V, S> HashMap<K, V, S> {
    #[inline]
    pub const fn with_hasher(hash_builder: S) -> Self {
        Self {
            ptr: NonNull::dangling(),
            cap: 0,
            len: 0,
            growth_left: 0,
            hash_builder,
            _marker: PhantomData,
        }
    }

    pub fn with_capacity_and_hasher(capacity: usize, hash_builder: S) -> Self {
        let mut map = Self::with_hasher(hash_builder);
        if capacity > 0 {
            let new_cap = slots_for(capacity, mem::size_of::<(K, V)>()).expect("Hash table capacity overflow");
            let (layout, ctrl_off) = match table_layout::<K, V>(new_cap) {
                Ok(v) => v,
                Err(_) => panic!("Hash table capacity overflow"),
            };
            let raw = unsafe { alloc(layout) };
            let ptr = NonNull::new(raw).unwrap_or_else(|| handle_alloc_error(layout));
            unsafe {
                ptr::write_bytes(ptr.as_ptr().add(ctrl_off), CTRL_EMPTY, new_cap + GROUP);
            }
            map.ptr = ptr;
            map.cap = new_cap;
            map.growth_left = max_load_for_cap(new_cap);
        }
        map
    }

    #[inline]
    pub fn hasher(&self) -> &S {
        &self.hash_builder
    }

    #[inline]
    pub fn capacity(&self) -> usize {
        self.len + self.growth_left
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
    unsafe fn ctrl_ptr(&self) -> *mut u8 {
        unsafe { self.ptr.as_ptr().add(self.cap * mem::size_of::<(K, V)>()) }
    }

    #[inline]
    unsafe fn bucket_ptr(&self, idx: usize) -> *mut (K, V) {
        unsafe { (self.ptr.as_ptr() as *mut (K, V)).add(idx) }
    }

    /// Counts the entry in slot `idx` out, whose value has a new owner.
    #[inline]
    unsafe fn forget_slot(&mut self, idx: usize) {
        self.len -= 1;
        if unsafe { erase(self.ctrl_ptr(), self.cap, idx) } {
            self.growth_left += 1;
        }
    }

    pub fn clear(&mut self) {
        if self.len == 0 {
            return;
        }
        for i in 0..self.cap {
            unsafe {
                let ctrl = self.ctrl_ptr();
                if is_full(*ctrl.add(i)) {
                    set_ctrl(ctrl, self.cap, i, CTRL_EMPTY);
                    self.len -= 1;
                    ptr::drop_in_place(self.bucket_ptr(i));
                }
            }
        }
        unsafe { ptr::write_bytes(self.ctrl_ptr(), CTRL_EMPTY, self.cap + GROUP) };
        self.growth_left = max_load_for_cap(self.cap);
    }

    #[inline]
    pub fn iter(&self) -> Iter<'_, K, V> {
        Iter {
            ptr: self.ptr,
            cap: self.cap,
            idx: 0,
            rem: self.len,
            _marker: PhantomData,
        }
    }

    #[inline]
    pub fn iter_mut(&mut self) -> IterMut<'_, K, V> {
        IterMut {
            ptr: self.ptr,
            cap: self.cap,
            idx: 0,
            rem: self.len,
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

    pub fn drain(&mut self) -> Drain<'_, K, V> {
        Drain {
            ptr: self.ptr,
            cap: self.cap,
            idx: 0,
            len: &mut self.len,
            growth_left: &mut self.growth_left,
            _marker: PhantomData,
        }
    }

    pub fn retain<F>(&mut self, mut f: F)
    where
        F: FnMut(&K, &mut V) -> bool,
    {
        if self.len == 0 {
            return;
        }
        for i in 0..self.cap {
            unsafe {
                if is_full(*self.ctrl_ptr().add(i)) {
                    let b = &mut *self.bucket_ptr(i);
                    if !f(&b.0, &mut b.1) {
                        let b = b as *mut (K, V);
                        self.forget_slot(i);
                        ptr::drop_in_place(b);
                    }
                }
            }
        }
    }
}

impl<K, V, S> HashMap<K, V, S>
where
    K: Eq + Hash,
    S: BuildHasher,
{
    fn try_rehash(&mut self, new_cap: usize) -> Result<(), TryReserveError> {
        if new_cap == 0 {
            return Ok(());
        }
        let (layout, ctrl_off) = table_layout::<K, V>(new_cap)?;
        let raw = unsafe { alloc(layout) };
        let new_ptr = NonNull::new(raw).ok_or(TryReserveError::AllocError { layout })?;
        unsafe {
            ptr::write_bytes(new_ptr.as_ptr().add(ctrl_off), CTRL_EMPTY, new_cap + GROUP);
        }

        let old_ptr = self.ptr;
        let old_cap = self.cap;

        self.ptr = new_ptr;
        self.cap = new_cap;
        self.growth_left = max_load_for_cap(new_cap);

        if old_cap > 0 {
            let old_ctrl = unsafe { old_ptr.as_ptr().add(old_cap * mem::size_of::<(K, V)>()) };
            let old_buckets = old_ptr.as_ptr() as *mut (K, V);
            for i in 0..old_cap {
                unsafe {
                    if is_full(*old_ctrl.add(i)) {
                        let kv = ptr::read(old_buckets.add(i));
                        let hash = make_hash(&self.hash_builder, &kv.0);
                        let ctrl = self.ctrl_ptr();
                        let pos = free_slot(ctrl, new_cap, hash);
                        set_ctrl(ctrl, new_cap, pos, h2(hash));
                        ptr::write(self.bucket_ptr(pos), kv);
                        self.growth_left -= 1;
                    }
                }
            }
            if let Ok((old_layout, _)) = table_layout::<K, V>(old_cap) {
                unsafe {
                    dealloc(old_ptr.as_ptr(), old_layout);
                }
            }
        }
        Ok(())
    }

    /// Makes deleted slots empty again without a new allocation.
    fn rehash_in_place(&mut self) {
        let cap = self.cap;
        let mask = cap - 1;
        let ctrl = unsafe { self.ctrl_ptr() };
        unsafe {
            // From here on, deleted marks an entry that is still to be moved.
            for i in 0..cap {
                let c = *ctrl.add(i);
                set_ctrl(ctrl, cap, i, if is_full(c) { CTRL_DELETED } else { CTRL_EMPTY });
            }
            for i in 0..cap {
                if *ctrl.add(i) != CTRL_DELETED {
                    continue;
                }
                loop {
                    let hash = make_hash(&self.hash_builder, &(*self.bucket_ptr(i)).0);
                    let start = hash as usize & mask;
                    let to = free_slot(ctrl, cap, hash);
                    let group_of = |slot: usize| (slot.wrapping_sub(start) & mask) / GROUP;
                    if group_of(i) == group_of(to) {
                        set_ctrl(ctrl, cap, i, h2(hash));
                        break;
                    }
                    let old = *ctrl.add(to);
                    set_ctrl(ctrl, cap, to, h2(hash));
                    if old == CTRL_EMPTY {
                        set_ctrl(ctrl, cap, i, CTRL_EMPTY);
                        ptr::copy_nonoverlapping(self.bucket_ptr(i), self.bucket_ptr(to), 1);
                        break;
                    }
                    ptr::swap(self.bucket_ptr(i), self.bucket_ptr(to));
                }
            }
        }
        self.growth_left = max_load_for_cap(cap) - self.len;
    }

    pub fn reserve(&mut self, additional: usize) {
        if let Err(e) = self.try_reserve(additional) {
            match e {
                TryReserveError::CapacityOverflow => panic!("Hash table capacity overflow"),
                TryReserveError::AllocError { layout } => handle_alloc_error(layout),
            }
        }
    }

    pub fn try_reserve(&mut self, additional: usize) -> Result<(), TryReserveError> {
        if additional <= self.growth_left {
            return Ok(());
        }
        let required = self.len.checked_add(additional).ok_or(TryReserveError::CapacityOverflow)?;
        let full = max_load_for_cap(self.cap);
        if required <= full / 2 {
            self.rehash_in_place();
            return Ok(());
        }
        let slots = slots_for(required.max(full + 1), mem::size_of::<(K, V)>())
            .ok_or(TryReserveError::CapacityOverflow)?;
        self.try_rehash(slots)
    }

    pub fn shrink_to_fit(&mut self) {
        self.shrink_to(0);
    }

    pub fn shrink_to(&mut self, min_capacity: usize) {
        if self.cap == 0 {
            return;
        }
        let min_items = self.len.max(min_capacity);
        if min_items == 0 {
            let old_cap = self.cap;
            let old_ptr = self.ptr;
            self.cap = 0;
            self.ptr = NonNull::dangling();
            self.growth_left = 0;
            if let Ok((old_layout, _)) = table_layout::<K, V>(old_cap) {
                unsafe {
                    dealloc(old_ptr.as_ptr(), old_layout);
                }
            }
            return;
        }
        if let Some(target) = slots_for(min_items, mem::size_of::<(K, V)>()) {
            if target < self.cap {
                let _ = self.try_rehash(target);
            }
        }
    }

    #[inline]
    fn find_slot<Q: ?Sized>(&self, key: &Q) -> Option<usize>
    where
        K: Borrow<Q>,
        Q: Hash + Eq,
    {
        if self.len == 0 {
            return None;
        }
        self.find_hashed(make_hash(&self.hash_builder, key), key)
    }

    fn find_hashed<Q: ?Sized>(&self, hash: u64, key: &Q) -> Option<usize>
    where
        K: Borrow<Q>,
        Q: Eq,
    {
        if self.cap == 0 {
            return None;
        }
        let tag = h2(hash);
        let tags = u64::from_ne_bytes([tag; 8]);
        let mask = self.cap - 1;
        let mut pos = hash as usize & mask;
        let mut stride = 0;
        let ctrl = unsafe { self.ctrl_ptr() };
        // Most entries are in the first slot of their group.
        if unsafe { *ctrl.add(pos) == tag && key == (*self.bucket_ptr(pos)).0.borrow() } {
            return Some(pos);
        }
        loop {
            let mut any_empty = 0;
            let mut at = pos;
            while at < pos + GROUP {
                let word = ctrl_word!(ctrl, at);
                let other = word ^ tags;
                let mut found = !(((other & !HIGH_BITS) + !HIGH_BITS) | other) & HIGH_BITS;
                while found != 0 {
                    let idx = (at + found.trailing_zeros() as usize / 8) & mask;
                    if key == unsafe { &*self.bucket_ptr(idx) }.0.borrow() {
                        return Some(idx);
                    }
                    found &= found - 1;
                }
                any_empty |= word & (word << 1) & HIGH_BITS;
                at += 8;
            }
            if any_empty != 0 {
                return None;
            }
            stride += GROUP;
            pos = (pos + stride) & mask;
        }
    }

    #[inline]
    pub fn get<Q: ?Sized>(&self, k: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
        Q: Hash + Eq,
    {
        let idx = self.find_slot(k)?;
        unsafe { Some(&(*self.bucket_ptr(idx)).1) }
    }

    #[inline]
    pub fn get_key_value<Q: ?Sized>(&self, k: &Q) -> Option<(&K, &V)>
    where
        K: Borrow<Q>,
        Q: Hash + Eq,
    {
        let idx = self.find_slot(k)?;
        unsafe {
            let b = &*self.bucket_ptr(idx);
            Some((&b.0, &b.1))
        }
    }

    #[inline]
    pub fn get_mut<Q: ?Sized>(&mut self, k: &Q) -> Option<&mut V>
    where
        K: Borrow<Q>,
        Q: Hash + Eq,
    {
        let idx = self.find_slot(k)?;
        unsafe { Some(&mut (*self.bucket_ptr(idx)).1) }
    }

    #[inline]
    pub fn contains_key<Q: ?Sized>(&self, k: &Q) -> bool
    where
        K: Borrow<Q>,
        Q: Hash + Eq,
    {
        self.find_slot(k).is_some()
    }

    pub fn insert(&mut self, k: K, v: V) -> Option<V> {
        if self.growth_left == 0 {
            self.reserve(1);
        }
        let hash = make_hash(&self.hash_builder, &k);
        if let Some(idx) = self.find_hashed(hash, &k) {
            return Some(mem::replace(unsafe { &mut (*self.bucket_ptr(idx)).1 }, v));
        }
        unsafe {
            let ctrl = self.ctrl_ptr();
            let idx = free_slot(ctrl, self.cap, hash);
            if *ctrl.add(idx) == CTRL_EMPTY {
                self.growth_left -= 1;
            }
            set_ctrl(ctrl, self.cap, idx, h2(hash));
            ptr::write(self.bucket_ptr(idx), (k, v));
        }
        self.len += 1;
        None
    }

    #[inline]
    pub fn remove<Q: ?Sized>(&mut self, k: &Q) -> Option<V>
    where
        K: Borrow<Q>,
        Q: Hash + Eq,
    {
        self.remove_entry(k).map(|(_, v)| v)
    }

    pub fn remove_entry<Q: ?Sized>(&mut self, k: &Q) -> Option<(K, V)>
    where
        K: Borrow<Q>,
        Q: Hash + Eq,
    {
        let idx = self.find_slot(k)?;
        unsafe {
            self.forget_slot(idx);
            Some(ptr::read(self.bucket_ptr(idx)))
        }
    }

    pub fn entry(&mut self, key: K) -> Entry<'_, K, V> {
        let hash = make_hash(&self.hash_builder, &key);
        if let Some(idx) = self.find_hashed(hash, &key) {
            return Entry::Occupied(OccupiedEntry {
                idx,
                ptr: self.ptr,
                cap: self.cap,
                len: &mut self.len,
                growth_left: &mut self.growth_left,
                _marker: PhantomData,
            });
        }
        if self.growth_left == 0 {
            self.reserve(1);
        }
        Entry::Vacant(VacantEntry {
            key,
            idx: unsafe { free_slot(self.ctrl_ptr(), self.cap, hash) },
            hash,
            ptr: self.ptr,
            cap: self.cap,
            len: &mut self.len,
            growth_left: &mut self.growth_left,
            _marker: PhantomData,
        })
    }
}

impl<#[cfg_attr(silk_rustc, may_dangle)] K, #[cfg_attr(silk_rustc, may_dangle)] V, #[cfg_attr(silk_rustc, may_dangle)] S> Drop for HashMap<K, V, S> {
    fn drop(&mut self) {
        self.clear();
        if self.cap > 0 {
            if let Ok((layout, _)) = table_layout::<K, V>(self.cap) {
                unsafe {
                    dealloc(self.ptr.as_ptr(), layout);
                }
            }
            self.cap = 0;
        }
    }
}

impl<K: Clone, V: Clone, S: Clone> Clone for HashMap<K, V, S> {
    fn clone(&self) -> Self {
        let mut out = Self::with_hasher(self.hash_builder.clone());
        let cap = self.cap;
        if cap == 0 {
            return out;
        }
        if let Ok((layout, ctrl_off)) = table_layout::<K, V>(cap) {
            let raw = unsafe { alloc(layout) };
            let ptr = NonNull::new(raw).unwrap_or_else(|| handle_alloc_error(layout));
            unsafe {
                ptr::write_bytes(ptr.as_ptr().add(ctrl_off), CTRL_EMPTY, cap + GROUP);
            }
            out.ptr = ptr;
            out.cap = cap;
            out.growth_left = max_load_for_cap(cap);
            for i in 0..cap {
                unsafe {
                    let tag = *self.ctrl_ptr().add(i);
                    if is_full(tag) {
                        let kv = &*self.bucket_ptr(i);
                        ptr::write(out.bucket_ptr(i), (kv.0.clone(), kv.1.clone()));
                        set_ctrl(out.ctrl_ptr(), cap, i, tag);
                        out.len += 1;
                    }
                }
            }
            unsafe { ptr::copy_nonoverlapping(self.ctrl_ptr(), out.ctrl_ptr(), cap + GROUP) };
            out.growth_left = self.growth_left;
        }
        out
    }
}

impl<K, V, S: Default> Default for HashMap<K, V, S> {
    #[inline]
    fn default() -> Self {
        Self::with_hasher(S::default())
    }
}

impl<K: fmt::Debug, V: fmt::Debug, S> fmt::Debug for HashMap<K, V, S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}

impl<K: Eq + Hash, V: PartialEq, S: BuildHasher> PartialEq for HashMap<K, V, S> {
    fn eq(&self, other: &Self) -> bool {
        if self.len() != other.len() {
            return false;
        }
        self.iter()
            .all(|(k, v)| other.get(k).map_or(false, |ov| *v == *ov))
    }
}

impl<K: Eq + Hash, V: Eq, S: BuildHasher> Eq for HashMap<K, V, S> {}

impl<K, Q: ?Sized, V, S> Index<&Q> for HashMap<K, V, S>
where
    K: Eq + Hash + Borrow<Q>,
    Q: Eq + Hash,
    S: BuildHasher,
{
    type Output = V;

    #[inline]
    fn index(&self, key: &Q) -> &V {
        self.get(key).expect("no entry found for key")
    }
}

impl<K: Eq + Hash, V, S: BuildHasher + Default> FromIterator<(K, V)> for HashMap<K, V, S> {
    fn from_iter<T: IntoIterator<Item = (K, V)>>(iter: T) -> Self {
        let mut map = Self::with_hasher(S::default());
        map.extend(iter);
        map
    }
}

impl<K: Eq + Hash, V, S: BuildHasher> Extend<(K, V)> for HashMap<K, V, S> {
    fn extend<T: IntoIterator<Item = (K, V)>>(&mut self, iter: T) {
        let iter = iter.into_iter();
        let (lower, _) = iter.size_hint();
        // Keys that are there already are likely if there are any.
        self.reserve(if self.is_empty() { lower } else { lower.div_ceil(2) });
        for (k, v) in iter {
            self.insert(k, v);
        }
    }
}

impl<'a, K: Eq + Hash + Copy, V: Copy, S: BuildHasher> Extend<(&'a K, &'a V)> for HashMap<K, V, S> {
    fn extend<T: IntoIterator<Item = (&'a K, &'a V)>>(&mut self, iter: T) {
        self.extend(iter.into_iter().map(|(k, v)| (*k, *v)));
    }
}

impl<K: Eq + Hash, V, const N: usize> From<[(K, V); N]> for HashMap<K, V, RandomState> {
    fn from(arr: [(K, V); N]) -> Self {
        Self::from_iter(arr)
    }
}

// ============================================================================
// Entry API
// ============================================================================

pub enum Entry<'a, K: 'a, V: 'a> {
    Occupied(OccupiedEntry<'a, K, V>),
    Vacant(VacantEntry<'a, K, V>),
}

pub struct OccupiedEntry<'a, K: 'a, V: 'a> {
    idx: usize,
    ptr: NonNull<u8>,
    cap: usize,
    len: &'a mut usize,
    growth_left: &'a mut usize,
    _marker: PhantomData<&'a mut (K, V)>,
}

unsafe impl<K: Send, V: Send> Send for OccupiedEntry<'_, K, V> {}
unsafe impl<K: Sync, V: Sync> Sync for OccupiedEntry<'_, K, V> {}
unsafe impl<K: Send, V: Send> Send for VacantEntry<'_, K, V> {}
unsafe impl<K: Sync, V: Sync> Sync for VacantEntry<'_, K, V> {}

pub struct VacantEntry<'a, K: 'a, V: 'a> {
    key: K,
    idx: usize,
    hash: u64,
    ptr: NonNull<u8>,
    cap: usize,
    len: &'a mut usize,
    growth_left: &'a mut usize,
    _marker: PhantomData<&'a mut (K, V)>,
}

impl<'a, K, V> Entry<'a, K, V> {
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

impl<'a, K, V> OccupiedEntry<'a, K, V> {
    #[inline]
    unsafe fn bucket(&self) -> *mut (K, V) {
        unsafe { (self.ptr.as_ptr() as *mut (K, V)).add(self.idx) }
    }

    #[inline]
    pub fn key(&self) -> &K {
        unsafe { &(*self.bucket()).0 }
    }

    pub fn remove_entry(self) -> (K, V) {
        unsafe {
            let ctrl = self.ptr.as_ptr().add(self.cap * mem::size_of::<(K, V)>());
            if erase(ctrl, self.cap, self.idx) {
                *self.growth_left += 1;
            }
            *self.len -= 1;
            ptr::read(self.bucket())
        }
    }

    #[inline]
    pub fn get(&self) -> &V {
        unsafe { &(*self.bucket()).1 }
    }

    #[inline]
    pub fn get_mut(&mut self) -> &mut V {
        unsafe { &mut (*self.bucket()).1 }
    }

    #[inline]
    pub fn into_mut(self) -> &'a mut V {
        unsafe { &mut (*self.bucket()).1 }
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

impl<'a, K, V> VacantEntry<'a, K, V> {
    #[inline]
    pub fn key(&self) -> &K {
        &self.key
    }

    #[inline]
    pub fn into_key(self) -> K {
        self.key
    }

    #[inline]
    pub fn insert(self, value: V) -> &'a mut V {
        self.insert_entry(value).into_mut()
    }

    /// Puts `value` into the entry, and gives the entry.
    pub fn insert_entry(self, value: V) -> OccupiedEntry<'a, K, V> {
        unsafe {
            let ctrl = self.ptr.as_ptr().add(self.cap * mem::size_of::<(K, V)>());
            if *ctrl.add(self.idx) == CTRL_EMPTY {
                *self.growth_left -= 1;
            }
            set_ctrl(ctrl, self.cap, self.idx, h2(self.hash));
            let bucket = (self.ptr.as_ptr() as *mut (K, V)).add(self.idx);
            ptr::write(bucket, (self.key, value));
        }
        *self.len += 1;
        OccupiedEntry {
            idx: self.idx,
            ptr: self.ptr,
            cap: self.cap,
            len: self.len,
            growth_left: self.growth_left,
            _marker: PhantomData,
        }
    }
}

impl<K: fmt::Debug, V: fmt::Debug> fmt::Debug for Entry<'_, K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Entry::Vacant(ref v) => f.debug_tuple("Entry").field(v).finish(),
            Entry::Occupied(ref o) => f.debug_tuple("Entry").field(o).finish(),
        }
    }
}

impl<K: fmt::Debug, V> fmt::Debug for VacantEntry<'_, K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("VacantEntry").field(self.key()).finish()
    }
}

impl<K: fmt::Debug, V: fmt::Debug> fmt::Debug for OccupiedEntry<'_, K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OccupiedEntry")
            .field("key", self.key())
            .field("value", self.get())
            .finish_non_exhaustive()
    }
}

// ============================================================================
// Iterators
// ============================================================================

pub struct Iter<'a, K: 'a, V: 'a> {
    ptr: NonNull<u8>,
    cap: usize,
    idx: usize,
    rem: usize,
    _marker: PhantomData<&'a (K, V)>,
}

unsafe impl<K: Sync, V: Sync> Send for Iter<'_, K, V> {}
unsafe impl<K: Sync, V: Sync> Sync for Iter<'_, K, V> {}

impl<'a, K, V> Iterator for Iter<'a, K, V> {
    type Item = (&'a K, &'a V);

    fn next(&mut self) -> Option<Self::Item> {
        if self.rem == 0 {
            return None;
        }
        unsafe {
            let ctrl = self.ptr.as_ptr().add(self.cap * mem::size_of::<(K, V)>());
            while self.idx < self.cap {
                let i = self.idx;
                self.idx += 1;
                if is_full(*ctrl.add(i)) {
                    self.rem -= 1;
                    let b = &*(self.ptr.as_ptr() as *const (K, V)).add(i);
                    return Some((&b.0, &b.1));
                }
            }
        }
        None
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.rem, Some(self.rem))
    }
}

impl<K, V> ExactSizeIterator for Iter<'_, K, V> {
    #[inline]
    fn len(&self) -> usize {
        self.rem
    }
}

impl<K, V> FusedIterator for Iter<'_, K, V> {}

impl<K, V> Clone for Iter<'_, K, V> {
    fn clone(&self) -> Self {
        Self {
            ptr: self.ptr,
            cap: self.cap,
            idx: self.idx,
            rem: self.rem,
            _marker: PhantomData,
        }
    }
}

pub struct IterMut<'a, K: 'a, V: 'a> {
    ptr: NonNull<u8>,
    cap: usize,
    idx: usize,
    rem: usize,
    _marker: PhantomData<&'a mut (K, V)>,
}

unsafe impl<K: Send, V: Send> Send for IterMut<'_, K, V> {}
unsafe impl<K: Sync, V: Sync> Sync for IterMut<'_, K, V> {}

impl<'a, K, V> Iterator for IterMut<'a, K, V> {
    type Item = (&'a K, &'a mut V);

    fn next(&mut self) -> Option<Self::Item> {
        if self.rem == 0 {
            return None;
        }
        unsafe {
            let ctrl = self.ptr.as_ptr().add(self.cap * mem::size_of::<(K, V)>());
            while self.idx < self.cap {
                let i = self.idx;
                self.idx += 1;
                if is_full(*ctrl.add(i)) {
                    self.rem -= 1;
                    let b = &mut *(self.ptr.as_ptr() as *mut (K, V)).add(i);
                    return Some((&b.0, &mut b.1));
                }
            }
        }
        None
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.rem, Some(self.rem))
    }
}

impl<K, V> ExactSizeIterator for IterMut<'_, K, V> {
    #[inline]
    fn len(&self) -> usize {
        self.rem
    }
}

impl<K, V> FusedIterator for IterMut<'_, K, V> {}

pub struct IntoIter<K, V> {
    ptr: NonNull<u8>,
    cap: usize,
    idx: usize,
    rem: usize,
    _marker: PhantomData<(K, V)>,
}

unsafe impl<K: Send, V: Send> Send for IntoIter<K, V> {}
unsafe impl<K: Sync, V: Sync> Sync for IntoIter<K, V> {}

impl<K, V> Iterator for IntoIter<K, V> {
    type Item = (K, V);

    fn next(&mut self) -> Option<Self::Item> {
        if self.rem == 0 {
            return None;
        }
        unsafe {
            let ctrl = self.ptr.as_ptr().add(self.cap * mem::size_of::<(K, V)>());
            while self.idx < self.cap {
                let i = self.idx;
                self.idx += 1;
                if is_full(*ctrl.add(i)) {
                    *ctrl.add(i) = CTRL_EMPTY;
                    self.rem -= 1;
                    return Some(ptr::read((self.ptr.as_ptr() as *const (K, V)).add(i)));
                }
            }
        }
        None
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.rem, Some(self.rem))
    }
}

impl<K, V> ExactSizeIterator for IntoIter<K, V> {
    #[inline]
    fn len(&self) -> usize {
        self.rem
    }
}

impl<K, V> FusedIterator for IntoIter<K, V> {}

impl<#[cfg_attr(silk_rustc, may_dangle)] K, #[cfg_attr(silk_rustc, may_dangle)] V> Drop for IntoIter<K, V> {
    fn drop(&mut self) {
        if self.rem > 0 && self.cap > 0 {
            unsafe {
                let ctrl = self.ptr.as_ptr().add(self.cap * mem::size_of::<(K, V)>());
                let buckets = self.ptr.as_ptr() as *mut (K, V);
                while self.idx < self.cap {
                    let i = self.idx;
                    self.idx += 1;
                    if is_full(*ctrl.add(i)) {
                        self.rem -= 1;
                        ptr::drop_in_place(buckets.add(i));
                    }
                }
            }
        }
        if self.cap > 0 {
            if let Ok((layout, _)) = table_layout::<K, V>(self.cap) {
                unsafe {
                    dealloc(self.ptr.as_ptr(), layout);
                }
            }
            self.cap = 0;
        }
    }
}

impl<K, V, S> IntoIterator for HashMap<K, V, S> {
    type Item = (K, V);
    type IntoIter = IntoIter<K, V>;

    fn into_iter(mut self) -> IntoIter<K, V> {
        let ptr = self.ptr;
        let cap = self.cap;
        let rem = self.len;
        self.cap = 0;
        self.len = 0;
        self.growth_left = 0;
        self.ptr = NonNull::dangling();
        IntoIter {
            ptr,
            cap,
            idx: 0,
            rem,
            _marker: PhantomData,
        }
    }
}

impl<'a, K, V, S> IntoIterator for &'a HashMap<K, V, S> {
    type Item = (&'a K, &'a V);
    type IntoIter = Iter<'a, K, V>;

    #[inline]
    fn into_iter(self) -> Iter<'a, K, V> {
        self.iter()
    }
}

impl<'a, K, V, S> IntoIterator for &'a mut HashMap<K, V, S> {
    type Item = (&'a K, &'a mut V);
    type IntoIter = IterMut<'a, K, V>;

    #[inline]
    fn into_iter(self) -> IterMut<'a, K, V> {
        self.iter_mut()
    }
}

pub struct Drain<'a, K: 'a, V: 'a> {
    ptr: NonNull<u8>,
    cap: usize,
    idx: usize,
    len: &'a mut usize,
    growth_left: &'a mut usize,
    _marker: PhantomData<&'a mut (K, V)>,
}

unsafe impl<K: Send, V: Send> Send for Drain<'_, K, V> {}
unsafe impl<K: Sync, V: Sync> Sync for Drain<'_, K, V> {}

impl<K, V> Iterator for Drain<'_, K, V> {
    type Item = (K, V);

    fn next(&mut self) -> Option<Self::Item> {
        if *self.len == 0 {
            return None;
        }
        unsafe {
            let ctrl = self.ptr.as_ptr().add(self.cap * mem::size_of::<(K, V)>());
            while self.idx < self.cap {
                let i = self.idx;
                self.idx += 1;
                if is_full(*ctrl.add(i)) {
                    set_ctrl(ctrl, self.cap, i, CTRL_EMPTY);
                    *self.len -= 1;
                    return Some(ptr::read((self.ptr.as_ptr() as *const (K, V)).add(i)));
                }
            }
        }
        None
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        (*self.len, Some(*self.len))
    }
}

impl<K, V> ExactSizeIterator for Drain<'_, K, V> {
    #[inline]
    fn len(&self) -> usize {
        *self.len
    }
}

impl<K, V> FusedIterator for Drain<'_, K, V> {}

impl<K, V> Drop for Drain<'_, K, V> {
    fn drop(&mut self) {
        if self.cap == 0 {
            return;
        }
        unsafe {
            let ctrl = self.ptr.as_ptr().add(self.cap * mem::size_of::<(K, V)>());
            let buckets = self.ptr.as_ptr() as *mut (K, V);
            for i in 0..self.cap {
                let c = *ctrl.add(i);
                set_ctrl(ctrl, self.cap, i, CTRL_EMPTY);
                if is_full(c) {
                    *self.len -= 1;
                    ptr::drop_in_place(buckets.add(i));
                }
            }
        }
        unsafe {
            ptr::write_bytes(self.ptr.as_ptr().add(self.cap * mem::size_of::<(K, V)>()), CTRL_EMPTY, self.cap + GROUP);
        }
        *self.len = 0;
        *self.growth_left = max_load_for_cap(self.cap);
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

impl<K, V> ExactSizeIterator for IntoValues<K, V> {
    #[inline]
    fn len(&self) -> usize {
        self.inner.len()
    }
}

impl<K, V> FusedIterator for IntoValues<K, V> {}

// Silence unused import if MaybeUninit or Box unused
const _: () = {
    let _ = mem::size_of::<MaybeUninit<u8>>();
    let _ = mem::size_of::<Box<u8>>();
};

impl<'a, K, V> IterMut<'a, K, V> {
    /// What is left, for reading.
    fn as_iter(&self) -> Iter<'_, K, V> {
        Iter {
            ptr: self.ptr,
            cap: self.cap,
            idx: self.idx,
            rem: self.rem,
            _marker: PhantomData,
        }
    }
}

impl<K, V> IntoIter<K, V> {
    /// What is left, for reading.
    fn as_iter(&self) -> Iter<'_, K, V> {
        Iter {
            ptr: self.ptr,
            cap: self.cap,
            idx: self.idx,
            rem: self.rem,
            _marker: PhantomData,
        }
    }
}
