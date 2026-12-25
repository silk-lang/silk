#[allow(deprecated)]
pub use core::alloc::{AllocError, Allocator, GlobalAlloc, Layout, LayoutErr, LayoutError};

use core::ptr::NonNull;

extern "C" {
    fn __rust_alloc(size: usize, align: usize) -> *mut u8;
    fn __rust_dealloc(ptr: *mut u8, size: usize, align: usize);
    fn __rust_realloc(ptr: *mut u8, old_size: usize, align: usize, new_size: usize) -> *mut u8;
    fn __rust_alloc_zeroed(size: usize, align: usize) -> *mut u8;
    fn __rust_alloc_error_handler(size: usize, align: usize) -> !;
}

/// Allocates memory with the global allocator.
///
/// # Safety
/// `layout` must have non-zero size.
#[inline]
pub unsafe fn alloc(layout: Layout) -> *mut u8 {
    unsafe { __rust_alloc(layout.size(), layout.align()) }
}

/// Allocates zero-initialized memory with the global allocator.
///
/// # Safety
/// `layout` must have non-zero size.
#[inline]
pub unsafe fn alloc_zeroed(layout: Layout) -> *mut u8 {
    unsafe { __rust_alloc_zeroed(layout.size(), layout.align()) }
}

/// Deallocates a block of memory previously allocated by `alloc`/`alloc_zeroed`/`realloc`.
///
/// # Safety
/// `ptr` must denote a block currently allocated via the global allocator with the same `layout`.
#[inline]
pub unsafe fn dealloc(ptr: *mut u8, layout: Layout) {
    unsafe { __rust_dealloc(ptr, layout.size(), layout.align()) }
}

/// Shrinks or grows a block of memory to `new_size` bytes.
///
/// # Safety
/// `ptr` must denote a block currently allocated via the global allocator with `layout`, and
/// `new_size` must be greater than zero and fit `isize::MAX` when rounded up to `layout.align()`.
#[inline]
pub unsafe fn realloc(ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
    unsafe { __rust_realloc(ptr, layout.size(), layout.align(), new_size) }
}

/// Signals an allocation failure to the registered allocation error handler.
#[cold]
#[inline]
pub fn handle_alloc_error(layout: Layout) -> ! {
    unsafe { __rust_alloc_error_handler(layout.size(), layout.align()) }
}

/// Marker type representing the global allocator.
#[derive(Copy, Clone, Default, Debug)]
#[cfg_attr(silk_rustc, lang = "global_alloc_ty")]
pub struct Global;

#[inline]
fn memory_block(raw: *mut u8, size: usize) -> Result<NonNull<[u8]>, AllocError> {
    match NonNull::new(raw) {
        Some(ptr) => Ok(NonNull::slice_from_raw_parts(ptr, size)),
        None => Err(AllocError),
    }
}

unsafe impl Allocator for Global {
    #[inline]
    fn allocate(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
        if layout.size() == 0 {
            return Ok(NonNull::slice_from_raw_parts(dangling_for(layout), 0));
        }
        memory_block(unsafe { alloc(layout) }, layout.size())
    }

    #[inline]
    fn allocate_zeroed(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
        if layout.size() == 0 {
            return Ok(NonNull::slice_from_raw_parts(dangling_for(layout), 0));
        }
        memory_block(unsafe { alloc_zeroed(layout) }, layout.size())
    }

    #[inline]
    unsafe fn deallocate(&self, ptr: NonNull<u8>, layout: Layout) {
        if layout.size() != 0 {
            unsafe { dealloc(ptr.as_ptr(), layout) }
        }
    }

    #[inline]
    unsafe fn grow(
        &self,
        ptr: NonNull<u8>,
        old_layout: Layout,
        new_layout: Layout,
    ) -> Result<NonNull<[u8]>, AllocError> {
        unsafe { resize(ptr, old_layout, new_layout) }
    }

    #[inline]
    unsafe fn grow_zeroed(
        &self,
        ptr: NonNull<u8>,
        old_layout: Layout,
        new_layout: Layout,
    ) -> Result<NonNull<[u8]>, AllocError> {
        let old_size = old_layout.size();
        unsafe {
            let block = resize(ptr, old_layout, new_layout)?;
            block.cast::<u8>().as_ptr().add(old_size).write_bytes(0, new_layout.size() - old_size);
            Ok(block)
        }
    }

    #[inline]
    unsafe fn shrink(
        &self,
        ptr: NonNull<u8>,
        old_layout: Layout,
        new_layout: Layout,
    ) -> Result<NonNull<[u8]>, AllocError> {
        unsafe { resize(ptr, old_layout, new_layout) }
    }
}

/// Gives the block at `ptr` another layout.
unsafe fn resize(ptr: NonNull<u8>, old: Layout, new: Layout) -> Result<NonNull<[u8]>, AllocError> {
    if old.size() != 0 && new.size() != 0 && old.align() == new.align() {
        return memory_block(unsafe { realloc(ptr.as_ptr(), old, new.size()) }, new.size());
    }
    let block = Global.allocate(new)?;
    let size = if old.size() < new.size() { old.size() } else { new.size() };
    unsafe {
        block.cast::<u8>().as_ptr().copy_from_nonoverlapping(ptr.as_ptr(), size);
        Global.deallocate(ptr, old);
    }
    Ok(block)
}

#[inline]
pub(crate) fn dangling_for(layout: Layout) -> NonNull<u8> {
    // SAFETY: `layout.align()` is always a power of two >= 1, so non-null.
    unsafe { NonNull::new_unchecked(layout.align() as *mut u8) }
}
