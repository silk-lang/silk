pub use alloc_crate::alloc::*;

use core::ffi::c_void;
use core::mem::size_of;
use core::ptr::NonNull;

extern "C" {
    fn malloc(size: usize) -> *mut c_void;
    fn calloc(count: usize, size: usize) -> *mut c_void;
    #[link_name = "realloc"]
    fn c_realloc(ptr: *mut c_void, size: usize) -> *mut c_void;
    fn free(ptr: *mut c_void);
}

/// What `malloc` aligns every block to.
const MALLOC_ALIGN: usize = 16;

/// The allocator of the operating system.
#[derive(Copy, Clone, Default, Debug)]
pub struct System;

// The blocks look like those of the default global allocator: a block with more than the
// alignment of `malloc` has the address that `malloc` gave in the word before it.
unsafe impl GlobalAlloc for System {
    #[inline]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let size = layout.size().max(1);
        if layout.align() <= MALLOC_ALIGN {
            return unsafe { malloc(size) } as *mut u8;
        }
        let Some(total) = size.checked_add(layout.align() + size_of::<usize>()) else {
            return core::ptr::null_mut();
        };
        unsafe {
            let raw = malloc(total) as *mut u8;
            if raw.is_null() {
                return raw;
            }
            let first = raw.add(size_of::<usize>());
            let block = first.add(first.align_offset(layout.align()));
            (block as *mut *mut u8).sub(1).write(raw);
            block
        }
    }

    #[inline]
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if layout.align() <= MALLOC_ALIGN {
            return unsafe { calloc(layout.size().max(1), 1) } as *mut u8;
        }
        unsafe {
            let block = self.alloc(layout);
            if !block.is_null() {
                block.write_bytes(0, layout.size());
            }
            block
        }
    }

    #[inline]
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe {
            let raw = if layout.align() <= MALLOC_ALIGN { ptr } else { (ptr as *mut *mut u8).sub(1).read() };
            free(raw as *mut c_void)
        }
    }

    #[inline]
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if layout.align() <= MALLOC_ALIGN {
            return unsafe { c_realloc(ptr as *mut c_void, new_size.max(1)) } as *mut u8;
        }
        unsafe {
            let block = self.alloc(Layout::from_size_align_unchecked(new_size, layout.align()));
            if !block.is_null() {
                core::ptr::copy_nonoverlapping(ptr, block, layout.size().min(new_size));
                self.dealloc(ptr, layout);
            }
            block
        }
    }
}

#[inline]
fn memory_block(raw: *mut u8, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
    let ptr = NonNull::new(raw).ok_or(AllocError)?;
    Ok(NonNull::slice_from_raw_parts(ptr, layout.size()))
}

unsafe impl Allocator for System {
    #[inline]
    fn allocate(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
        if layout.size() == 0 {
            return Ok(NonNull::slice_from_raw_parts(layout.dangling_ptr(), 0));
        }
        memory_block(unsafe { GlobalAlloc::alloc(self, layout) }, layout)
    }

    #[inline]
    fn allocate_zeroed(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
        if layout.size() == 0 {
            return Ok(NonNull::slice_from_raw_parts(layout.dangling_ptr(), 0));
        }
        memory_block(unsafe { GlobalAlloc::alloc_zeroed(self, layout) }, layout)
    }

    #[inline]
    unsafe fn deallocate(&self, ptr: NonNull<u8>, layout: Layout) {
        if layout.size() != 0 {
            unsafe { GlobalAlloc::dealloc(self, ptr.as_ptr(), layout) }
        }
    }
}

#[cfg(silk_rustc)]
#[alloc_error_handler]
fn rust_oom(layout: Layout) -> ! {
    handle_alloc_error(layout)
}
