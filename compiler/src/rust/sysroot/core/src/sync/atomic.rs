//! Atomic types and memory ordering primitives.

use crate::cell::UnsafeCell;
use crate::clone::Clone;
use crate::cmp::{Eq, PartialEq};
use crate::convert::From;
use crate::default::Default;
use crate::fmt;
use crate::marker::{Copy, Send, Sync};
use crate::ops::FnMut;
use crate::option::Option::{self, None, Some};
use crate::ptr;
use crate::result::Result::{self, Err, Ok};

/// Atomic memory orderings.
#[derive(Hash)]
pub enum Ordering {
    Relaxed,
    Release,
    Acquire,
    AcqRel,
    SeqCst,
}

impl Clone for Ordering {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}
impl Copy for Ordering {}

#[automatically_derived]
impl PartialEq for Ordering {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        (*self as u8) == (*other as u8)
    }
}
impl Eq for Ordering {}

impl fmt::Debug for Ordering {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Ordering::Relaxed => f.write_str("Relaxed"),
            Ordering::Release => f.write_str("Release"),
            Ordering::Acquire => f.write_str("Acquire"),
            Ordering::AcqRel => f.write_str("AcqRel"),
            Ordering::SeqCst => f.write_str("SeqCst"),
        }
    }
}

#[cfg(not(silk_rustc))]
#[inline(always)]
fn to_std_order(order: Ordering) -> ::core::sync::atomic::Ordering {
    match order {
        Ordering::Relaxed => ::core::sync::atomic::Ordering::Relaxed,
        Ordering::Release => ::core::sync::atomic::Ordering::Release,
        Ordering::Acquire => ::core::sync::atomic::Ordering::Acquire,
        Ordering::AcqRel => ::core::sync::atomic::Ordering::AcqRel,
        Ordering::SeqCst => ::core::sync::atomic::Ordering::SeqCst,
    }
}

/// An atomic fence.
#[inline]
pub fn fence(order: Ordering) {
    #[cfg(silk_rustc)]
    unsafe {
        match order {
            Ordering::Relaxed => crate::panicking::panic("there is no such thing as a relaxed fence"),
            Ordering::Acquire => crate::intrinsics::atomic_fence_acquire(),
            Ordering::Release => crate::intrinsics::atomic_fence_release(),
            Ordering::AcqRel => crate::intrinsics::atomic_fence_acqrel(),
            Ordering::SeqCst => crate::intrinsics::atomic_fence_seqcst(),
        }
    }
    #[cfg(not(silk_rustc))]
    {
        ::core::sync::atomic::fence(to_std_order(order));
    }
}

/// A compiler memory fence, which prevents compiler reordering without emitting hardware barriers.
#[inline]
pub fn compiler_fence(order: Ordering) {
    #[cfg(silk_rustc)]
    unsafe {
        match order {
            Ordering::Relaxed => crate::panicking::panic("there is no such thing as a relaxed fence"),
            Ordering::Acquire => crate::intrinsics::atomic_singlethreadfence_acquire(),
            Ordering::Release => crate::intrinsics::atomic_singlethreadfence_release(),
            Ordering::AcqRel => crate::intrinsics::atomic_singlethreadfence_acqrel(),
            Ordering::SeqCst => crate::intrinsics::atomic_singlethreadfence_seqcst(),
        }
    }
    #[cfg(not(silk_rustc))]
    {
        ::core::sync::atomic::compiler_fence(to_std_order(order));
    }
}

#[cfg(silk_rustc)]
#[inline]
unsafe fn atomic_load<T: Copy>(dst: *mut T, order: Ordering) -> T {
    match order {
        Ordering::Acquire => crate::intrinsics::atomic_load_acquire(dst),
        Ordering::Relaxed => crate::intrinsics::atomic_load_relaxed(dst),
        Ordering::SeqCst => crate::intrinsics::atomic_load_seqcst(dst),
        Ordering::Release | Ordering::AcqRel => {
            crate::panicking::panic("there is no such thing as a release/acqrel load")
        }
    }
}

#[cfg(silk_rustc)]
#[inline]
unsafe fn atomic_store<T: Copy>(dst: *mut T, val: T, order: Ordering) {
    match order {
        Ordering::Release => crate::intrinsics::atomic_store_release(dst, val),
        Ordering::Relaxed => crate::intrinsics::atomic_store_relaxed(dst, val),
        Ordering::SeqCst => crate::intrinsics::atomic_store_seqcst(dst, val),
        Ordering::Acquire | Ordering::AcqRel => {
            crate::panicking::panic("there is no such thing as an acquire/acqrel store")
        }
    }
}

#[cfg(silk_rustc)]
#[inline]
unsafe fn atomic_swap<T: Copy>(dst: *mut T, val: T, order: Ordering) -> T {
    match order {
        Ordering::Acquire => crate::intrinsics::atomic_xchg_acquire(dst, val),
        Ordering::Release => crate::intrinsics::atomic_xchg_release(dst, val),
        Ordering::AcqRel => crate::intrinsics::atomic_xchg_acqrel(dst, val),
        Ordering::Relaxed => crate::intrinsics::atomic_xchg_relaxed(dst, val),
        Ordering::SeqCst => crate::intrinsics::atomic_xchg_seqcst(dst, val),
    }
}

#[cfg(silk_rustc)]
#[inline]
unsafe fn atomic_compare_exchange<T: Copy>(
    dst: *mut T,
    old: T,
    new: T,
    success: Ordering,
    failure: Ordering,
) -> Result<T, T> {
    let (val, ok) = match (success, failure) {
        (Ordering::Relaxed, Ordering::Relaxed) => {
            crate::intrinsics::atomic_cxchg_relaxed_relaxed(dst, old, new)
        }
        (Ordering::Relaxed, Ordering::Acquire) => {
            crate::intrinsics::atomic_cxchg_relaxed_acquire(dst, old, new)
        }
        (Ordering::Relaxed, Ordering::SeqCst) => {
            crate::intrinsics::atomic_cxchg_relaxed_seqcst(dst, old, new)
        }
        (Ordering::Acquire, Ordering::Relaxed) => {
            crate::intrinsics::atomic_cxchg_acquire_relaxed(dst, old, new)
        }
        (Ordering::Acquire, Ordering::Acquire) => {
            crate::intrinsics::atomic_cxchg_acquire_acquire(dst, old, new)
        }
        (Ordering::Acquire, Ordering::SeqCst) => {
            crate::intrinsics::atomic_cxchg_acquire_seqcst(dst, old, new)
        }
        (Ordering::Release, Ordering::Relaxed) => {
            crate::intrinsics::atomic_cxchg_release_relaxed(dst, old, new)
        }
        (Ordering::Release, Ordering::Acquire) => {
            crate::intrinsics::atomic_cxchg_release_acquire(dst, old, new)
        }
        (Ordering::Release, Ordering::SeqCst) => {
            crate::intrinsics::atomic_cxchg_release_seqcst(dst, old, new)
        }
        (Ordering::AcqRel, Ordering::Relaxed) => {
            crate::intrinsics::atomic_cxchg_acqrel_relaxed(dst, old, new)
        }
        (Ordering::AcqRel, Ordering::Acquire) => {
            crate::intrinsics::atomic_cxchg_acqrel_acquire(dst, old, new)
        }
        (Ordering::AcqRel, Ordering::SeqCst) => {
            crate::intrinsics::atomic_cxchg_acqrel_seqcst(dst, old, new)
        }
        (Ordering::SeqCst, Ordering::Relaxed) => {
            crate::intrinsics::atomic_cxchg_seqcst_relaxed(dst, old, new)
        }
        (Ordering::SeqCst, Ordering::Acquire) => {
            crate::intrinsics::atomic_cxchg_seqcst_acquire(dst, old, new)
        }
        (Ordering::SeqCst, Ordering::SeqCst) => {
            crate::intrinsics::atomic_cxchg_seqcst_seqcst(dst, old, new)
        }
        (_, Ordering::Release | Ordering::AcqRel) => {
            crate::panicking::panic("there is no such thing as a release/acqrel failure ordering")
        }
    };
    if ok {
        Ok(val)
    } else {
        Err(val)
    }
}

#[cfg(silk_rustc)]
#[inline]
unsafe fn atomic_compare_exchange_weak<T: Copy>(
    dst: *mut T,
    old: T,
    new: T,
    success: Ordering,
    failure: Ordering,
) -> Result<T, T> {
    let (val, ok) = match (success, failure) {
        (Ordering::Relaxed, Ordering::Relaxed) => {
            crate::intrinsics::atomic_cxchgweak_relaxed_relaxed(dst, old, new)
        }
        (Ordering::Relaxed, Ordering::Acquire) => {
            crate::intrinsics::atomic_cxchgweak_relaxed_acquire(dst, old, new)
        }
        (Ordering::Relaxed, Ordering::SeqCst) => {
            crate::intrinsics::atomic_cxchgweak_relaxed_seqcst(dst, old, new)
        }
        (Ordering::Acquire, Ordering::Relaxed) => {
            crate::intrinsics::atomic_cxchgweak_acquire_relaxed(dst, old, new)
        }
        (Ordering::Acquire, Ordering::Acquire) => {
            crate::intrinsics::atomic_cxchgweak_acquire_acquire(dst, old, new)
        }
        (Ordering::Acquire, Ordering::SeqCst) => {
            crate::intrinsics::atomic_cxchgweak_acquire_seqcst(dst, old, new)
        }
        (Ordering::Release, Ordering::Relaxed) => {
            crate::intrinsics::atomic_cxchgweak_release_relaxed(dst, old, new)
        }
        (Ordering::Release, Ordering::Acquire) => {
            crate::intrinsics::atomic_cxchgweak_release_acquire(dst, old, new)
        }
        (Ordering::Release, Ordering::SeqCst) => {
            crate::intrinsics::atomic_cxchgweak_release_seqcst(dst, old, new)
        }
        (Ordering::AcqRel, Ordering::Relaxed) => {
            crate::intrinsics::atomic_cxchgweak_acqrel_relaxed(dst, old, new)
        }
        (Ordering::AcqRel, Ordering::Acquire) => {
            crate::intrinsics::atomic_cxchgweak_acqrel_acquire(dst, old, new)
        }
        (Ordering::AcqRel, Ordering::SeqCst) => {
            crate::intrinsics::atomic_cxchgweak_acqrel_seqcst(dst, old, new)
        }
        (Ordering::SeqCst, Ordering::Relaxed) => {
            crate::intrinsics::atomic_cxchgweak_seqcst_relaxed(dst, old, new)
        }
        (Ordering::SeqCst, Ordering::Acquire) => {
            crate::intrinsics::atomic_cxchgweak_seqcst_acquire(dst, old, new)
        }
        (Ordering::SeqCst, Ordering::SeqCst) => {
            crate::intrinsics::atomic_cxchgweak_seqcst_seqcst(dst, old, new)
        }
        (_, Ordering::Release | Ordering::AcqRel) => {
            crate::panicking::panic("there is no such thing as a release/acqrel failure ordering")
        }
    };
    if ok {
        Ok(val)
    } else {
        Err(val)
    }
}

/// A boolean type which can be safely shared between threads.
#[repr(C, align(1))]
pub struct AtomicBool {
    v: UnsafeCell<u8>,
}

unsafe impl Send for AtomicBool {}
unsafe impl Sync for AtomicBool {}

impl Default for AtomicBool {
    #[inline]
    fn default() -> Self {
        Self::new(false)
    }
}

impl From<bool> for AtomicBool {
    #[inline]
    fn from(b: bool) -> Self {
        Self::new(b)
    }
}

impl fmt::Debug for AtomicBool {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.load(Ordering::Relaxed), f)
    }
}

impl AtomicBool {
    #[inline]
    pub const fn new(v: bool) -> Self {
        AtomicBool {
            v: UnsafeCell::new(v as u8),
        }
    }

    #[inline]
    pub const unsafe fn from_ptr<'a>(ptr: *mut bool) -> &'a Self {
        &*(ptr as *const AtomicBool)
    }

    #[inline]
    pub const fn as_ptr(&self) -> *mut bool {
        self.v.get() as *mut bool
    }

    #[inline]
    pub fn get_mut(&mut self) -> &mut bool {
        unsafe { &mut *(self.v.get_mut() as *mut u8 as *mut bool) }
    }

    #[inline]
    pub fn from_mut(v: &mut bool) -> &mut Self {
        unsafe { &mut *(v as *mut bool as *mut Self) }
    }

    #[inline]
    pub const fn into_inner(self) -> bool {
        self.v.into_inner() != 0
    }

    #[cfg(not(silk_rustc))]
    #[inline(always)]
    fn inner(&self) -> &::core::sync::atomic::AtomicBool {
        unsafe { ::core::sync::atomic::AtomicBool::from_ptr(self.v.get() as *mut bool) }
    }

    #[inline]
    pub fn load(&self, order: Ordering) -> bool {
        #[cfg(silk_rustc)]
        unsafe {
            atomic_load(self.v.get(), order) != 0
        }
        #[cfg(not(silk_rustc))]
        {
            self.inner().load(to_std_order(order))
        }
    }

    #[inline]
    pub fn store(&self, val: bool, order: Ordering) {
        #[cfg(silk_rustc)]
        unsafe {
            atomic_store(self.v.get(), val as u8, order);
        }
        #[cfg(not(silk_rustc))]
        {
            self.inner().store(val, to_std_order(order));
        }
    }

    #[inline]
    pub fn swap(&self, val: bool, order: Ordering) -> bool {
        #[cfg(silk_rustc)]
        unsafe {
            atomic_swap(self.v.get(), val as u8, order) != 0
        }
        #[cfg(not(silk_rustc))]
        {
            self.inner().swap(val, to_std_order(order))
        }
    }

    #[inline]
    pub fn compare_exchange(
        &self,
        current: bool,
        new: bool,
        success: Ordering,
        failure: Ordering,
    ) -> Result<bool, bool> {
        #[cfg(silk_rustc)]
        unsafe {
            match atomic_compare_exchange(self.v.get(), current as u8, new as u8, success, failure)
            {
                Ok(v) => Ok(v != 0),
                Err(v) => Err(v != 0),
            }
        }
        #[cfg(not(silk_rustc))]
        {
            match self.inner().compare_exchange(
                current,
                new,
                to_std_order(success),
                to_std_order(failure),
            ) {
                ::core::result::Result::Ok(v) => Ok(v),
                ::core::result::Result::Err(v) => Err(v),
            }
        }
    }

    #[inline]
    pub fn compare_exchange_weak(
        &self,
        current: bool,
        new: bool,
        success: Ordering,
        failure: Ordering,
    ) -> Result<bool, bool> {
        #[cfg(silk_rustc)]
        unsafe {
            match atomic_compare_exchange_weak(
                self.v.get(),
                current as u8,
                new as u8,
                success,
                failure,
            ) {
                Ok(v) => Ok(v != 0),
                Err(v) => Err(v != 0),
            }
        }
        #[cfg(not(silk_rustc))]
        {
            match self.inner().compare_exchange_weak(
                current,
                new,
                to_std_order(success),
                to_std_order(failure),
            ) {
                ::core::result::Result::Ok(v) => Ok(v),
                ::core::result::Result::Err(v) => Err(v),
            }
        }
    }

    #[inline]
    pub fn fetch_and(&self, val: bool, order: Ordering) -> bool {
        #[cfg(silk_rustc)]
        unsafe {
            let v = val as u8;
            match order {
                Ordering::Acquire => crate::intrinsics::atomic_and_acquire(self.v.get(), v) != 0,
                Ordering::Release => crate::intrinsics::atomic_and_release(self.v.get(), v) != 0,
                Ordering::AcqRel => crate::intrinsics::atomic_and_acqrel(self.v.get(), v) != 0,
                Ordering::Relaxed => crate::intrinsics::atomic_and_relaxed(self.v.get(), v) != 0,
                Ordering::SeqCst => crate::intrinsics::atomic_and_seqcst(self.v.get(), v) != 0,
            }
        }
        #[cfg(not(silk_rustc))]
        {
            self.inner().fetch_and(val, to_std_order(order))
        }
    }

    #[inline]
    pub fn fetch_nand(&self, val: bool, order: Ordering) -> bool {
        if val {
            self.fetch_xor(true, order)
        } else {
            self.swap(true, order)
        }
    }

    #[inline]
    pub fn fetch_or(&self, val: bool, order: Ordering) -> bool {
        #[cfg(silk_rustc)]
        unsafe {
            let v = val as u8;
            match order {
                Ordering::Acquire => crate::intrinsics::atomic_or_acquire(self.v.get(), v) != 0,
                Ordering::Release => crate::intrinsics::atomic_or_release(self.v.get(), v) != 0,
                Ordering::AcqRel => crate::intrinsics::atomic_or_acqrel(self.v.get(), v) != 0,
                Ordering::Relaxed => crate::intrinsics::atomic_or_relaxed(self.v.get(), v) != 0,
                Ordering::SeqCst => crate::intrinsics::atomic_or_seqcst(self.v.get(), v) != 0,
            }
        }
        #[cfg(not(silk_rustc))]
        {
            self.inner().fetch_or(val, to_std_order(order))
        }
    }

    #[inline]
    pub fn fetch_xor(&self, val: bool, order: Ordering) -> bool {
        #[cfg(silk_rustc)]
        unsafe {
            let v = val as u8;
            match order {
                Ordering::Acquire => crate::intrinsics::atomic_xor_acquire(self.v.get(), v) != 0,
                Ordering::Release => crate::intrinsics::atomic_xor_release(self.v.get(), v) != 0,
                Ordering::AcqRel => crate::intrinsics::atomic_xor_acqrel(self.v.get(), v) != 0,
                Ordering::Relaxed => crate::intrinsics::atomic_xor_relaxed(self.v.get(), v) != 0,
                Ordering::SeqCst => crate::intrinsics::atomic_xor_seqcst(self.v.get(), v) != 0,
            }
        }
        #[cfg(not(silk_rustc))]
        {
            self.inner().fetch_xor(val, to_std_order(order))
        }
    }

    #[inline]
    pub fn fetch_not(&self, order: Ordering) -> bool {
        self.fetch_xor(true, order)
    }

    #[inline]
    pub fn fetch_update<F>(
        &self,
        set_order: Ordering,
        fetch_order: Ordering,
        mut f: F,
    ) -> Result<bool, bool>
    where
        F: FnMut(bool) -> Option<bool>,
    {
        let mut prev = self.load(fetch_order);
        while let Some(next) = f(prev) {
            match self.compare_exchange_weak(prev, next, set_order, fetch_order) {
                x @ Ok(_) => return x,
                Err(next_prev) => prev = next_prev,
            }
        }
        Err(prev)
    }
}

/// An atomic raw pointer.
#[repr(C)]
pub struct AtomicPtr<T> {
    p: UnsafeCell<*mut T>,
}

unsafe impl<T> Send for AtomicPtr<T> {}
unsafe impl<T> Sync for AtomicPtr<T> {}

impl<T> Default for AtomicPtr<T> {
    #[inline]
    fn default() -> Self {
        Self::new(ptr::null_mut())
    }
}

impl<T> From<*mut T> for AtomicPtr<T> {
    #[inline]
    fn from(p: *mut T) -> Self {
        Self::new(p)
    }
}

impl<T> fmt::Debug for AtomicPtr<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Pointer::fmt(&self.load(Ordering::Relaxed), f)
    }
}

impl<T> fmt::Pointer for AtomicPtr<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Pointer::fmt(&self.load(Ordering::Relaxed), f)
    }
}

impl<T> AtomicPtr<T> {
    #[inline]
    pub const fn new(p: *mut T) -> AtomicPtr<T> {
        AtomicPtr {
            p: UnsafeCell::new(p),
        }
    }

    #[inline]
    pub const unsafe fn from_ptr<'a>(ptr: *mut *mut T) -> &'a Self {
        &*(ptr as *const AtomicPtr<T>)
    }

    #[inline]
    pub const fn as_ptr(&self) -> *mut *mut T {
        self.p.get()
    }

    #[inline]
    pub fn get_mut(&mut self) -> &mut *mut T {
        self.p.get_mut()
    }

    #[inline]
    pub fn from_mut(v: &mut *mut T) -> &mut Self {
        unsafe { &mut *(v as *mut *mut T as *mut Self) }
    }

    #[inline]
    pub const fn into_inner(self) -> *mut T {
        self.p.into_inner()
    }

    #[cfg(not(silk_rustc))]
    #[inline(always)]
    fn inner(&self) -> &::core::sync::atomic::AtomicPtr<T> {
        unsafe { ::core::sync::atomic::AtomicPtr::from_ptr(self.p.get()) }
    }

    #[inline]
    pub fn load(&self, order: Ordering) -> *mut T {
        #[cfg(silk_rustc)]
        unsafe {
            atomic_load(self.p.get() as *mut usize, order) as *mut T
        }
        #[cfg(not(silk_rustc))]
        {
            self.inner().load(to_std_order(order))
        }
    }

    #[inline]
    pub fn store(&self, ptr: *mut T, order: Ordering) {
        #[cfg(silk_rustc)]
        unsafe {
            atomic_store(self.p.get() as *mut usize, ptr as usize, order);
        }
        #[cfg(not(silk_rustc))]
        {
            self.inner().store(ptr, to_std_order(order));
        }
    }

    #[inline]
    pub fn swap(&self, ptr: *mut T, order: Ordering) -> *mut T {
        #[cfg(silk_rustc)]
        unsafe {
            atomic_swap(self.p.get() as *mut usize, ptr as usize, order) as *mut T
        }
        #[cfg(not(silk_rustc))]
        {
            self.inner().swap(ptr, to_std_order(order))
        }
    }

    #[inline]
    pub fn compare_exchange(
        &self,
        current: *mut T,
        new: *mut T,
        success: Ordering,
        failure: Ordering,
    ) -> Result<*mut T, *mut T> {
        #[cfg(silk_rustc)]
        unsafe {
            match atomic_compare_exchange(
                self.p.get() as *mut usize,
                current as usize,
                new as usize,
                success,
                failure,
            ) {
                Ok(v) => Ok(v as *mut T),
                Err(v) => Err(v as *mut T),
            }
        }
        #[cfg(not(silk_rustc))]
        {
            match self.inner().compare_exchange(
                current,
                new,
                to_std_order(success),
                to_std_order(failure),
            ) {
                ::core::result::Result::Ok(v) => Ok(v),
                ::core::result::Result::Err(v) => Err(v),
            }
        }
    }

    #[inline]
    pub fn compare_exchange_weak(
        &self,
        current: *mut T,
        new: *mut T,
        success: Ordering,
        failure: Ordering,
    ) -> Result<*mut T, *mut T> {
        #[cfg(silk_rustc)]
        unsafe {
            match atomic_compare_exchange_weak(
                self.p.get() as *mut usize,
                current as usize,
                new as usize,
                success,
                failure,
            ) {
                Ok(v) => Ok(v as *mut T),
                Err(v) => Err(v as *mut T),
            }
        }
        #[cfg(not(silk_rustc))]
        {
            match self.inner().compare_exchange_weak(
                current,
                new,
                to_std_order(success),
                to_std_order(failure),
            ) {
                ::core::result::Result::Ok(v) => Ok(v),
                ::core::result::Result::Err(v) => Err(v),
            }
        }
    }

    #[inline]
    pub fn fetch_update<F>(
        &self,
        set_order: Ordering,
        fetch_order: Ordering,
        mut f: F,
    ) -> Result<*mut T, *mut T>
    where
        F: crate::ops::FnMut(*mut T) -> Option<*mut T>,
    {
        let mut prev = self.load(fetch_order);
        while let Some(next) = f(prev) {
            match self.compare_exchange_weak(prev, next, set_order, fetch_order) {
                x @ Ok(_) => return x,
                Err(next_prev) => prev = next_prev,
            }
        }
        Err(prev)
    }

    #[inline]
    pub fn fetch_byte_add(&self, val: usize, order: Ordering) -> *mut T {
        let mut cur = self.load(Ordering::Relaxed);
        loop {
            let next = (cur as *mut u8).wrapping_add(val) as *mut T;
            match self.compare_exchange_weak(cur, next, order, Ordering::Relaxed) {
                Ok(prev) => return prev,
                Err(actual) => cur = actual,
            }
        }
    }

    #[inline]
    pub fn fetch_byte_sub(&self, val: usize, order: Ordering) -> *mut T {
        let mut cur = self.load(Ordering::Relaxed);
        loop {
            let next = (cur as *mut u8).wrapping_sub(val) as *mut T;
            match self.compare_exchange_weak(cur, next, order, Ordering::Relaxed) {
                Ok(prev) => return prev,
                Err(actual) => cur = actual,
            }
        }
    }

    #[inline]
    pub fn fetch_ptr_add(&self, val: usize, order: Ordering) -> *mut T {
        self.fetch_byte_add(val.wrapping_mul(crate::mem::size_of::<T>()), order)
    }

    #[inline]
    pub fn fetch_ptr_sub(&self, val: usize, order: Ordering) -> *mut T {
        self.fetch_byte_sub(val.wrapping_mul(crate::mem::size_of::<T>()), order)
    }
}

macro_rules! atomic_int {
    ($name:ident, $int:ty, $std_atomic:ident, $align:literal, $signed:tt) => {
        #[repr(C, align($align))]
        pub struct $name {
            v: UnsafeCell<$int>,
        }

        unsafe impl Send for $name {}
        unsafe impl Sync for $name {}

        impl Default for $name {
            #[inline]
            fn default() -> Self {
                Self::new(0)
            }
        }

        impl From<$int> for $name {
            #[inline]
            fn from(v: $int) -> Self {
                Self::new(v)
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Debug::fmt(&self.load(Ordering::Relaxed), f)
            }
        }

        impl $name {
            #[inline]
            pub const fn new(v: $int) -> Self {
                $name {
                    v: UnsafeCell::new(v),
                }
            }

            #[inline]
            pub const unsafe fn from_ptr<'a>(ptr: *mut $int) -> &'a Self {
                &*(ptr as *const $name)
            }

            #[inline]
            pub const fn as_ptr(&self) -> *mut $int {
                self.v.get()
            }

            #[inline]
            pub fn get_mut(&mut self) -> &mut $int {
                self.v.get_mut()
            }

            #[inline]
            pub fn from_mut(v: &mut $int) -> &mut Self {
                unsafe { &mut *(v as *mut $int as *mut Self) }
            }



            #[inline]
            pub const fn into_inner(self) -> $int {
                self.v.into_inner()
            }

            #[cfg(not(silk_rustc))]
            #[inline(always)]
            fn inner(&self) -> &::core::sync::atomic::$std_atomic {
                unsafe { ::core::sync::atomic::$std_atomic::from_ptr(self.v.get()) }
            }

            #[inline]
            pub fn load(&self, order: Ordering) -> $int {
                #[cfg(silk_rustc)]
                unsafe {
                    atomic_load(self.v.get(), order)
                }
                #[cfg(not(silk_rustc))]
                {
                    self.inner().load(to_std_order(order))
                }
            }

            #[inline]
            pub fn store(&self, val: $int, order: Ordering) {
                #[cfg(silk_rustc)]
                unsafe {
                    atomic_store(self.v.get(), val, order);
                }
                #[cfg(not(silk_rustc))]
                {
                    self.inner().store(val, to_std_order(order));
                }
            }

            #[inline]
            pub fn swap(&self, val: $int, order: Ordering) -> $int {
                #[cfg(silk_rustc)]
                unsafe {
                    atomic_swap(self.v.get(), val, order)
                }
                #[cfg(not(silk_rustc))]
                {
                    self.inner().swap(val, to_std_order(order))
                }
            }

            #[inline]
            pub fn compare_exchange(
                &self,
                current: $int,
                new: $int,
                success: Ordering,
                failure: Ordering,
            ) -> Result<$int, $int> {
                #[cfg(silk_rustc)]
                unsafe {
                    atomic_compare_exchange(self.v.get(), current, new, success, failure)
                }
                #[cfg(not(silk_rustc))]
                {
                    match self.inner().compare_exchange(
                        current,
                        new,
                        to_std_order(success),
                        to_std_order(failure),
                    ) {
                        ::core::result::Result::Ok(v) => Ok(v),
                        ::core::result::Result::Err(v) => Err(v),
                    }
                }
            }

            #[inline]
            pub fn compare_exchange_weak(
                &self,
                current: $int,
                new: $int,
                success: Ordering,
                failure: Ordering,
            ) -> Result<$int, $int> {
                #[cfg(silk_rustc)]
                unsafe {
                    atomic_compare_exchange_weak(self.v.get(), current, new, success, failure)
                }
                #[cfg(not(silk_rustc))]
                {
                    match self.inner().compare_exchange_weak(
                        current,
                        new,
                        to_std_order(success),
                        to_std_order(failure),
                    ) {
                        ::core::result::Result::Ok(v) => Ok(v),
                        ::core::result::Result::Err(v) => Err(v),
                    }
                }
            }

            #[inline]
            pub fn fetch_add(&self, val: $int, order: Ordering) -> $int {
                #[cfg(silk_rustc)]
                unsafe {
                    match order {
                        Ordering::Acquire => crate::intrinsics::atomic_xadd_acquire(self.v.get(), val),
                        Ordering::Release => crate::intrinsics::atomic_xadd_release(self.v.get(), val),
                        Ordering::AcqRel => crate::intrinsics::atomic_xadd_acqrel(self.v.get(), val),
                        Ordering::Relaxed => crate::intrinsics::atomic_xadd_relaxed(self.v.get(), val),
                        Ordering::SeqCst => crate::intrinsics::atomic_xadd_seqcst(self.v.get(), val),
                    }
                }
                #[cfg(not(silk_rustc))]
                {
                    self.inner().fetch_add(val, to_std_order(order))
                }
            }

            #[inline]
            pub fn fetch_sub(&self, val: $int, order: Ordering) -> $int {
                #[cfg(silk_rustc)]
                unsafe {
                    match order {
                        Ordering::Acquire => crate::intrinsics::atomic_xsub_acquire(self.v.get(), val),
                        Ordering::Release => crate::intrinsics::atomic_xsub_release(self.v.get(), val),
                        Ordering::AcqRel => crate::intrinsics::atomic_xsub_acqrel(self.v.get(), val),
                        Ordering::Relaxed => crate::intrinsics::atomic_xsub_relaxed(self.v.get(), val),
                        Ordering::SeqCst => crate::intrinsics::atomic_xsub_seqcst(self.v.get(), val),
                    }
                }
                #[cfg(not(silk_rustc))]
                {
                    self.inner().fetch_sub(val, to_std_order(order))
                }
            }

            #[inline]
            pub fn fetch_and(&self, val: $int, order: Ordering) -> $int {
                #[cfg(silk_rustc)]
                unsafe {
                    match order {
                        Ordering::Acquire => crate::intrinsics::atomic_and_acquire(self.v.get(), val),
                        Ordering::Release => crate::intrinsics::atomic_and_release(self.v.get(), val),
                        Ordering::AcqRel => crate::intrinsics::atomic_and_acqrel(self.v.get(), val),
                        Ordering::Relaxed => crate::intrinsics::atomic_and_relaxed(self.v.get(), val),
                        Ordering::SeqCst => crate::intrinsics::atomic_and_seqcst(self.v.get(), val),
                    }
                }
                #[cfg(not(silk_rustc))]
                {
                    self.inner().fetch_and(val, to_std_order(order))
                }
            }

            #[inline]
            pub fn fetch_nand(&self, val: $int, order: Ordering) -> $int {
                #[cfg(silk_rustc)]
                unsafe {
                    match order {
                        Ordering::Acquire => crate::intrinsics::atomic_nand_acquire(self.v.get(), val),
                        Ordering::Release => crate::intrinsics::atomic_nand_release(self.v.get(), val),
                        Ordering::AcqRel => crate::intrinsics::atomic_nand_acqrel(self.v.get(), val),
                        Ordering::Relaxed => crate::intrinsics::atomic_nand_relaxed(self.v.get(), val),
                        Ordering::SeqCst => crate::intrinsics::atomic_nand_seqcst(self.v.get(), val),
                    }
                }
                #[cfg(not(silk_rustc))]
                {
                    self.inner().fetch_nand(val, to_std_order(order))
                }
            }

            #[inline]
            pub fn fetch_or(&self, val: $int, order: Ordering) -> $int {
                #[cfg(silk_rustc)]
                unsafe {
                    match order {
                        Ordering::Acquire => crate::intrinsics::atomic_or_acquire(self.v.get(), val),
                        Ordering::Release => crate::intrinsics::atomic_or_release(self.v.get(), val),
                        Ordering::AcqRel => crate::intrinsics::atomic_or_acqrel(self.v.get(), val),
                        Ordering::Relaxed => crate::intrinsics::atomic_or_relaxed(self.v.get(), val),
                        Ordering::SeqCst => crate::intrinsics::atomic_or_seqcst(self.v.get(), val),
                    }
                }
                #[cfg(not(silk_rustc))]
                {
                    self.inner().fetch_or(val, to_std_order(order))
                }
            }

            #[inline]
            pub fn fetch_xor(&self, val: $int, order: Ordering) -> $int {
                #[cfg(silk_rustc)]
                unsafe {
                    match order {
                        Ordering::Acquire => crate::intrinsics::atomic_xor_acquire(self.v.get(), val),
                        Ordering::Release => crate::intrinsics::atomic_xor_release(self.v.get(), val),
                        Ordering::AcqRel => crate::intrinsics::atomic_xor_acqrel(self.v.get(), val),
                        Ordering::Relaxed => crate::intrinsics::atomic_xor_relaxed(self.v.get(), val),
                        Ordering::SeqCst => crate::intrinsics::atomic_xor_seqcst(self.v.get(), val),
                    }
                }
                #[cfg(not(silk_rustc))]
                {
                    self.inner().fetch_xor(val, to_std_order(order))
                }
            }

            #[inline]
            pub fn fetch_max(&self, val: $int, order: Ordering) -> $int {
                #[cfg(silk_rustc)]
                {
                    atomic_int!(@minmax_silk self, val, order, max, $signed)
                }
                #[cfg(not(silk_rustc))]
                {
                    self.inner().fetch_max(val, to_std_order(order))
                }
            }

            #[inline]
            pub fn fetch_min(&self, val: $int, order: Ordering) -> $int {
                #[cfg(silk_rustc)]
                {
                    atomic_int!(@minmax_silk self, val, order, min, $signed)
                }
                #[cfg(not(silk_rustc))]
                {
                    self.inner().fetch_min(val, to_std_order(order))
                }
            }

            #[inline]
            pub fn fetch_update<F>(
                &self,
                set_order: Ordering,
                fetch_order: Ordering,
                mut f: F,
            ) -> Result<$int, $int>
            where
                F: crate::ops::FnMut($int) -> Option<$int>,
            {
                let mut prev = self.load(fetch_order);
                while let Some(next) = f(prev) {
                    match self.compare_exchange_weak(prev, next, set_order, fetch_order) {
                        x @ Ok(_) => return x,
                        Err(next_prev) => prev = next_prev,
                    }
                }
                Err(prev)
            }
        }
    };
    (@minmax_silk $self:ident, $val:ident, $order:ident, max, signed) => {
        unsafe {
            match $order {
                Ordering::Acquire => crate::intrinsics::atomic_max_acquire($self.v.get(), $val),
                Ordering::Release => crate::intrinsics::atomic_max_release($self.v.get(), $val),
                Ordering::AcqRel => crate::intrinsics::atomic_max_acqrel($self.v.get(), $val),
                Ordering::Relaxed => crate::intrinsics::atomic_max_relaxed($self.v.get(), $val),
                Ordering::SeqCst => crate::intrinsics::atomic_max_seqcst($self.v.get(), $val),
            }
        }
    };
    (@minmax_silk $self:ident, $val:ident, $order:ident, min, signed) => {
        unsafe {
            match $order {
                Ordering::Acquire => crate::intrinsics::atomic_min_acquire($self.v.get(), $val),
                Ordering::Release => crate::intrinsics::atomic_min_release($self.v.get(), $val),
                Ordering::AcqRel => crate::intrinsics::atomic_min_acqrel($self.v.get(), $val),
                Ordering::Relaxed => crate::intrinsics::atomic_min_relaxed($self.v.get(), $val),
                Ordering::SeqCst => crate::intrinsics::atomic_min_seqcst($self.v.get(), $val),
            }
        }
    };
    (@minmax_silk $self:ident, $val:ident, $order:ident, max, unsigned) => {
        unsafe {
            match $order {
                Ordering::Acquire => crate::intrinsics::atomic_umax_acquire($self.v.get(), $val),
                Ordering::Release => crate::intrinsics::atomic_umax_release($self.v.get(), $val),
                Ordering::AcqRel => crate::intrinsics::atomic_umax_acqrel($self.v.get(), $val),
                Ordering::Relaxed => crate::intrinsics::atomic_umax_relaxed($self.v.get(), $val),
                Ordering::SeqCst => crate::intrinsics::atomic_umax_seqcst($self.v.get(), $val),
            }
        }
    };
    (@minmax_silk $self:ident, $val:ident, $order:ident, min, unsigned) => {
        unsafe {
            match $order {
                Ordering::Acquire => crate::intrinsics::atomic_umin_acquire($self.v.get(), $val),
                Ordering::Release => crate::intrinsics::atomic_umin_release($self.v.get(), $val),
                Ordering::AcqRel => crate::intrinsics::atomic_umin_acqrel($self.v.get(), $val),
                Ordering::Relaxed => crate::intrinsics::atomic_umin_relaxed($self.v.get(), $val),
                Ordering::SeqCst => crate::intrinsics::atomic_umin_seqcst($self.v.get(), $val),
            }
        }
    };
}

atomic_int!(AtomicI8, i8, AtomicI8, 1, signed);
atomic_int!(AtomicU8, u8, AtomicU8, 1, unsigned);
atomic_int!(AtomicI16, i16, AtomicI16, 2, signed);
atomic_int!(AtomicU16, u16, AtomicU16, 2, unsigned);
atomic_int!(AtomicI32, i32, AtomicI32, 4, signed);
atomic_int!(AtomicU32, u32, AtomicU32, 4, unsigned);
#[cfg(target_has_atomic = "64")]
atomic_int!(AtomicI64, i64, AtomicI64, 8, signed);
#[cfg(target_has_atomic = "64")]
atomic_int!(AtomicU64, u64, AtomicU64, 8, unsigned);

#[cfg(target_pointer_width = "64")]
atomic_int!(AtomicIsize, isize, AtomicIsize, 8, signed);
#[cfg(target_pointer_width = "64")]
atomic_int!(AtomicUsize, usize, AtomicUsize, 8, unsigned);

#[cfg(target_pointer_width = "32")]
atomic_int!(AtomicIsize, isize, AtomicIsize, 4, signed);
#[cfg(target_pointer_width = "32")]
atomic_int!(AtomicUsize, usize, AtomicUsize, 4, unsigned);

/// The initial values that `const fn new` replaced.
macro_rules! init_consts {
    ($($(#[$cfg:meta])* $name:ident $t:ident $new:literal;)*) => {$(
        $(#[$cfg])*
        #[deprecated(since = "1.34.0", note = "the `new` function is now preferred")]
        pub const $name: $t = $t::new($new);
    )*};
}

init_consts! {
    ATOMIC_BOOL_INIT AtomicBool false;
    ATOMIC_ISIZE_INIT AtomicIsize 0;
    ATOMIC_USIZE_INIT AtomicUsize 0;
}

/// The orderings of a failed exchange that `compare_and_swap` stands for.
const fn failure_ordering(order: Ordering) -> Ordering {
    match order {
        Ordering::Release | Ordering::Relaxed => Ordering::Relaxed,
        Ordering::SeqCst => Ordering::SeqCst,
        Ordering::Acquire | Ordering::AcqRel => Ordering::Acquire,
    }
}

macro_rules! atomic_updates {
    ($([$($generics:tt)*] $name:ty, $value:ty;)*) => {$(
        impl $($generics)* $name {
            /// The values of atomics that nobody else can reach.
            #[inline]
            pub const fn get_mut_slice(this: &mut [Self]) -> &mut [$value] {
                unsafe { &mut *(this as *mut [Self] as *mut [$value]) }
            }

            /// Atomic access to values that nobody else can reach.
            #[inline]
            pub const fn from_mut_slice(v: &mut [$value]) -> &mut [Self] {
                unsafe { &mut *(v as *mut [$value] as *mut [Self]) }
            }

            #[inline]
            #[deprecated(since = "1.50.0", note = "Use `compare_exchange` or `compare_exchange_weak` instead")]
            pub fn compare_and_swap(&self, current: $value, new: $value, order: Ordering) -> $value {
                match self.compare_exchange(current, new, order, failure_ordering(order)) {
                    Ok(old) => old,
                    Err(old) => old,
                }
            }

            /// Replaces the value by what `f` gives until no other thread comes between, or `f`
            /// gives nothing.
            #[inline]
            pub fn try_update(
                &self,
                set_order: Ordering,
                fetch_order: Ordering,
                f: impl FnMut($value) -> Option<$value>,
            ) -> Result<$value, $value> {
                self.fetch_update(set_order, fetch_order, f)
            }

            /// Replaces the value by what `f` gives, and returns the old one.
            #[inline]
            pub fn update(
                &self,
                set_order: Ordering,
                fetch_order: Ordering,
                mut f: impl FnMut($value) -> $value,
            ) -> $value {
                let mut old = self.load(fetch_order);
                loop {
                    match self.compare_exchange_weak(old, f(old), set_order, fetch_order) {
                        Ok(old) => return old,
                        Err(changed) => old = changed,
                    }
                }
            }
        }
    )*};
}

atomic_updates! {
    [] AtomicBool, bool;
    [<T>] AtomicPtr<T>, *mut T;
    [] AtomicI8, i8;
    [] AtomicU8, u8;
    [] AtomicI16, i16;
    [] AtomicU16, u16;
    [] AtomicI32, i32;
    [] AtomicU32, u32;
    [] AtomicIsize, isize;
    [] AtomicUsize, usize;
}

#[cfg(target_has_atomic = "64")]
atomic_updates! {
    [] AtomicI64, i64;
    [] AtomicU64, u64;
}

macro_rules! address_bits {
    ($($method:ident $op:tt;)*) => {
        impl<T> AtomicPtr<T> {$(
            /// Changes the address of the pointer and returns the old pointer.
            #[inline]
            pub fn $method(&self, val: usize, order: Ordering) -> *mut T {
                let mut old = self.load(Ordering::Relaxed);
                loop {
                    let new = old.map_addr(|addr| addr $op val);
                    match self.compare_exchange_weak(old, new, order, Ordering::Relaxed) {
                        Ok(old) => return old,
                        Err(changed) => old = changed,
                    }
                }
            }
        )*}
    };
}

address_bits! {
    fetch_or |;
    fetch_and &;
    fetch_xor ^;
}

/// Tells the processor that it is in a spin loop.
#[inline]
#[deprecated(since = "1.51.0", note = "use hint::spin_loop instead")]
pub fn spin_loop_hint() {
    crate::hint::spin_loop()
}
