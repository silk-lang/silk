use core::marker::PhantomData;
use core::mem;
use core::num::niche_types::UsizeNoHighBit;
use core::ptr::NonNull;

use crate::alloc::{alloc, alloc_zeroed, dealloc, handle_alloc_error, realloc, Layout};
use crate::collections::TryReserveError;

#[inline]
pub(crate) fn min_non_zero_cap(elem_size: usize) -> usize {
    if elem_size == 1 {
        8
    } else if elem_size <= 1024 {
        4
    } else {
        1
    }
}

#[inline]
fn capacity_overflow() -> ! {
    panic!("capacity overflow");
}

#[inline]
fn alloc_guard(alloc_size: usize) -> Result<(), TryReserveError> {
    if usize::BITS < 64 && alloc_size > isize::MAX as usize {
        Err(TryReserveError::CapacityOverflow)
    } else if alloc_size > isize::MAX as usize {
        Err(TryReserveError::CapacityOverflow)
    } else {
        Ok(())
    }
}

#[inline]
fn next_grow_cap(old_cap: usize, min_cap: usize, elem_size: usize) -> Result<usize, TryReserveError> {
    let doubled = old_cap.saturating_mul(2);
    let mut new_cap = if doubled > min_cap { doubled } else { min_cap };
    let min_cap_floor = min_non_zero_cap(elem_size);
    if new_cap < min_cap_floor {
        new_cap = min_cap_floor;
    }
    let bytes = new_cap
        .checked_mul(elem_size)
        .ok_or(TryReserveError::CapacityOverflow)?;
    alloc_guard(bytes)?;
    Ok(new_cap)
}

pub(crate) fn raw_alloc_buf(
    ptr: NonNull<u8>,
    old_cap: usize,
    new_cap: usize,
    elem_size: usize,
    elem_align: usize,
    zeroed: bool,
) -> Result<NonNull<u8>, TryReserveError> {
    if elem_size == 0 || new_cap == 0 {
        return Ok(ptr);
    }
    let new_bytes = new_cap
        .checked_mul(elem_size)
        .ok_or(TryReserveError::CapacityOverflow)?;
    alloc_guard(new_bytes)?;
    let new_layout = Layout::from_size_align(new_bytes, elem_align)
        .map_err(|_| TryReserveError::CapacityOverflow)?;
    let raw = if old_cap == 0 {
        unsafe {
            if zeroed {
                alloc_zeroed(new_layout)
            } else {
                alloc(new_layout)
            }
        }
    } else {
        let old_layout = unsafe { Layout::from_size_align_unchecked(old_cap * elem_size, elem_align) };
        unsafe { realloc(ptr.as_ptr(), old_layout, new_bytes) }
    };
    NonNull::new(raw).ok_or(TryReserveError::AllocError { layout: new_layout })
}

pub(crate) fn raw_dealloc_buf(ptr: NonNull<u8>, cap: usize, elem_size: usize, elem_align: usize) {
    if cap != 0 && elem_size != 0 {
        unsafe {
            let layout = Layout::from_size_align_unchecked(cap * elem_size, elem_align);
            dealloc(ptr.as_ptr(), layout);
        }
    }
}

pub(crate) fn unwrap_try_reserve(res: Result<(), TryReserveError>) {
    if let Err(err) = res {
        match err {
            TryReserveError::CapacityOverflow => capacity_overflow(),
            TryReserveError::AllocError { layout } => handle_alloc_error(layout),
        }
    }
}

pub(crate) struct RawVec<T> {
    ptr: NonNull<u8>,
    cap: UsizeNoHighBit,
    _marker: PhantomData<T>,
}

unsafe impl<T: Send> Send for RawVec<T> {}
unsafe impl<T: Sync> Sync for RawVec<T> {}

impl<T> RawVec<T> {
    pub(crate) const NEW: Self = Self {
        ptr: NonNull::<T>::dangling().cast::<u8>(),
        cap: UsizeNoHighBit(0),
        _marker: PhantomData,
    };

    #[inline]
    pub(crate) const fn new() -> Self {
        Self::NEW
    }

    #[inline]
    pub(crate) fn with_capacity(capacity: usize) -> Self {
        let mut rv = Self::NEW;
        unwrap_try_reserve(rv.try_reserve_exact(0, capacity));
        rv
    }

    #[allow(dead_code)]
    #[inline]
    pub(crate) fn with_capacity_zeroed(capacity: usize) -> Self {
        if mem::size_of::<T>() == 0 || capacity == 0 {
            return Self::NEW;
        }
        match raw_alloc_buf(
            NonNull::dangling(),
            0,
            capacity,
            mem::size_of::<T>(),
            mem::align_of::<T>(),
            true,
        ) {
            Ok(ptr) => Self {
                ptr,
                cap: UsizeNoHighBit(capacity),
                _marker: PhantomData,
            },
            Err(TryReserveError::CapacityOverflow) => capacity_overflow(),
            Err(TryReserveError::AllocError { layout }) => handle_alloc_error(layout),
        }
    }

    #[inline]
    pub(crate) unsafe fn from_raw_parts(ptr: *mut T, capacity: usize) -> Self {
        Self {
            ptr: unsafe { NonNull::new_unchecked(ptr as *mut u8) },
            cap: UsizeNoHighBit(if mem::size_of::<T>() == 0 { 0 } else { capacity }),
            _marker: PhantomData,
        }
    }

    #[inline]
    pub(crate) const fn ptr(&self) -> *mut T {
        self.ptr.as_ptr() as *mut T
    }

    #[inline]
    pub(crate) const fn non_null(&self) -> NonNull<T> {
        self.ptr.cast()
    }

    #[inline]
    pub(crate) const fn capacity(&self, current_len: usize) -> usize {
        if mem::size_of::<T>() == 0 {
            let _ = current_len;
            usize::MAX
        } else {
            self.cap.0
        }
    }

    #[inline]
    pub(crate) fn reserve(&mut self, len: usize, additional: usize) {
        if self.needs_to_grow(len, additional) {
            unwrap_try_reserve(self.grow_amortized(len, additional));
        }
    }

    #[inline]
    pub(crate) fn try_reserve(&mut self, len: usize, additional: usize) -> Result<(), TryReserveError> {
        if self.needs_to_grow(len, additional) {
            self.grow_amortized(len, additional)
        } else {
            Ok(())
        }
    }

    #[inline]
    pub(crate) fn reserve_exact(&mut self, len: usize, additional: usize) {
        if self.needs_to_grow(len, additional) {
            unwrap_try_reserve(self.grow_exact(len, additional));
        }
    }

    #[inline]
    pub(crate) fn try_reserve_exact(
        &mut self,
        len: usize,
        additional: usize,
    ) -> Result<(), TryReserveError> {
        if self.needs_to_grow(len, additional) {
            self.grow_exact(len, additional)
        } else {
            Ok(())
        }
    }

    #[inline]
    fn needs_to_grow(&self, len: usize, additional: usize) -> bool {
        additional > self.capacity(len).wrapping_sub(len)
    }

    #[cold]
    fn grow_amortized(&mut self, len: usize, additional: usize) -> Result<(), TryReserveError> {
        if mem::size_of::<T>() == 0 {
            return Err(TryReserveError::CapacityOverflow);
        }
        let required_cap = len
            .checked_add(additional)
            .ok_or(TryReserveError::CapacityOverflow)?;
        let new_cap = next_grow_cap(self.cap.0, required_cap, mem::size_of::<T>())?;
        let new_ptr = raw_alloc_buf(
            self.ptr,
            self.cap.0,
            new_cap,
            mem::size_of::<T>(),
            mem::align_of::<T>(),
            false,
        )?;
        self.ptr = new_ptr;
        self.cap = UsizeNoHighBit(new_cap);
        Ok(())
    }

    #[cold]
    fn grow_exact(&mut self, len: usize, additional: usize) -> Result<(), TryReserveError> {
        if mem::size_of::<T>() == 0 {
            return Err(TryReserveError::CapacityOverflow);
        }
        let new_cap = len
            .checked_add(additional)
            .ok_or(TryReserveError::CapacityOverflow)?;
        let new_ptr = raw_alloc_buf(
            self.ptr,
            self.cap.0,
            new_cap,
            mem::size_of::<T>(),
            mem::align_of::<T>(),
            false,
        )?;
        self.ptr = new_ptr;
        self.cap = UsizeNoHighBit(new_cap);
        Ok(())
    }

    pub(crate) fn shrink_to_fit(&mut self, cap: usize) {
        if mem::size_of::<T>() == 0 || cap >= self.cap.0 {
            return;
        }
        if cap == 0 {
            raw_dealloc_buf(self.ptr, self.cap.0, mem::size_of::<T>(), mem::align_of::<T>());
            self.ptr = NonNull::<T>::dangling().cast::<u8>();
            self.cap = UsizeNoHighBit(0);
            return;
        }
        match raw_alloc_buf(
            self.ptr,
            self.cap.0,
            cap,
            mem::size_of::<T>(),
            mem::align_of::<T>(),
            false,
        ) {
            Ok(ptr) => {
                self.ptr = ptr;
                self.cap = UsizeNoHighBit(cap);
            }
            Err(TryReserveError::CapacityOverflow) => capacity_overflow(),
            Err(TryReserveError::AllocError { layout }) => handle_alloc_error(layout),
        }
    }
}

impl<#[cfg_attr(silk_rustc, may_dangle)] T> Drop for RawVec<T> {
    #[inline]
    fn drop(&mut self) {
        raw_dealloc_buf(self.ptr, self.cap.0, mem::size_of::<T>(), mem::align_of::<T>());
    }
}
