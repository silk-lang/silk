#[allow(deprecated)]
pub use core::alloc::{GlobalAlloc, Layout, LayoutErr, LayoutError};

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
pub struct Global;

unsafe impl GlobalAlloc for Global {
    #[inline]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        unsafe { alloc(layout) }
    }

    #[inline]
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        unsafe { alloc_zeroed(layout) }
    }

    #[inline]
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { dealloc(ptr, layout) }
    }

    #[inline]
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        unsafe { realloc(ptr, layout, new_size) }
    }
}

#[inline]
pub(crate) fn dangling_for(layout: Layout) -> NonNull<u8> {
    // SAFETY: `layout.align()` is always a power of two >= 1, so non-null.
    unsafe { NonNull::new_unchecked(layout.align() as *mut u8) }
}
