//! Memory allocation APIs (`Layout`, `GlobalAlloc`, `Allocator`, `AllocError`).

use crate::clone::Clone;
use crate::cmp::{Eq, PartialEq};
use crate::fmt;
use crate::marker::Copy;
use crate::mem;
use crate::num::NonZeroUsize;
use crate::ptr::{self, NonNull};
use crate::result::Result::{self, Err, Ok};

/// Error returned when constructing a `Layout` with invalid parameters.
pub struct LayoutError;

impl Clone for LayoutError {
    #[inline]
    fn clone(&self) -> Self {
        LayoutError
    }
}
#[automatically_derived]
impl PartialEq for LayoutError {
    #[inline]
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}
impl Eq for LayoutError {}

impl fmt::Debug for LayoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LayoutError").finish()
    }
}

impl fmt::Display for LayoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("invalid parameters to Layout::from_size_align")
    }
}

impl crate::error::Error for LayoutError {}

/// Deprecated alias for [`LayoutError`].
#[deprecated(
    since = "1.52.0",
    note = "Name does not follow standard naming conventions, use `LayoutError` instead"
)]
pub type LayoutErr = LayoutError;

/// Error returned when an `Allocator` fails to allocate.
pub struct AllocError;

impl Clone for AllocError {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}
impl Copy for AllocError {}
#[automatically_derived]
impl PartialEq for AllocError {
    #[inline]
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}
impl Eq for AllocError {}

impl fmt::Debug for AllocError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AllocError")
    }
}

impl fmt::Display for AllocError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("memory allocation failed")
    }
}

impl crate::error::Error for AllocError {}

/// Layout of a block of memory.
#[derive(Hash)]
pub struct Layout {
    size: usize,
    align: NonZeroUsize,
}

impl Clone for Layout {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}

impl Copy for Layout {}

#[automatically_derived]
impl PartialEq for Layout {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.size == other.size && self.align == other.align
    }
}

impl Eq for Layout {}

impl fmt::Debug for Layout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Layout")
            .field("size", &self.size)
            .field("align", &format_args!("{} (1 << {})", self.align, self.align.trailing_zeros()))
            .finish()
    }
}

impl Layout {
    /// Constructs a `Layout` from a given `size` and `align`, or returns `LayoutError`.
    #[inline]
    pub const fn from_size_align(size: usize, align: usize) -> Result<Self, LayoutError> {
        if !align.is_power_of_two() {
            return Err(LayoutError);
        }
        // `size` rounded up to `align` must not overflow `isize::MAX`.
        let max_size = (isize::MAX as usize) - (align - 1);
        if size > max_size {
            return Err(LayoutError);
        }
        Ok(unsafe { Layout::from_size_align_unchecked(size, align) })
    }

    /// Creates a `Layout` without validating preconditions.
    #[inline(always)]
    pub const unsafe fn from_size_align_unchecked(size: usize, align: usize) -> Self {
        Layout {
            size,
            align: NonZeroUsize::new_unchecked(align),
        }
    }

    /// Returns the minimum size in bytes for a memory block of this layout.
    #[inline(always)]
    pub const fn size(&self) -> usize {
        self.size
    }

    /// Returns the minimum byte alignment for a memory block of this layout.
    #[inline(always)]
    pub const fn align(&self) -> usize {
        self.align.get()
    }

    /// Constructs a `Layout` suitable for holding a value of type `T`.
    #[inline(always)]
    pub const fn new<T>() -> Self {
        let size = mem::size_of::<T>();
        let align = mem::align_of::<T>();
        unsafe { Layout::from_size_align_unchecked(size, align) }
    }

    /// Produces layout describing a record that could be used to allocate backing structure behind `T`.
    #[inline]
    pub const fn for_value<T: ?Sized>(t: &T) -> Self {
        let size = mem::size_of_val(t);
        let align = mem::align_of_val(t);
        unsafe { Layout::from_size_align_unchecked(size, align) }
    }

    /// Produces layout describing the pointed-to value.
    #[inline]
    pub const unsafe fn for_value_raw<T: ?Sized>(t: *const T) -> Self {
        let size = crate::intrinsics::size_of_val(t);
        let align = crate::intrinsics::min_align_of_val(t);
        Layout::from_size_align_unchecked(size, align)
    }

    /// Creates a dangling pointer that satisfies the alignment.
    #[inline(always)]
    pub const fn dangling_ptr(&self) -> NonNull<u8> {
        self.dangling()
    }

    /// Creates a dangling `NonNull<u8>` aligned to `self.align()`.
    #[inline(always)]
    pub const fn dangling(&self) -> NonNull<u8> {
        unsafe { NonNull::new_unchecked(self.align() as *mut u8) }
    }

    /// Returns the amount of padding needed after `self` to satisfy `align`.
    #[inline]
    pub const fn padding_needed_for(&self, align: usize) -> usize {
        let len = self.size();
        let len_rounded_up = len.wrapping_add(align).wrapping_sub(1) & !align.wrapping_sub(1);
        len_rounded_up.wrapping_sub(len)
    }

    /// Creates a layout by rounding the size of this layout up to a multiple of the layout's alignment.
    #[inline]
    pub const fn pad_to_align(&self) -> Layout {
        let pad = self.padding_needed_for(self.align());
        let new_size = self.size() + pad;
        unsafe { Layout::from_size_align_unchecked(new_size, self.align()) }
    }

    /// Creates a layout describing the record for `self` with alignment at least `align`.
    #[inline]
    pub const fn align_to(&self, align: usize) -> Result<Self, LayoutError> {
        if !align.is_power_of_two() {
            return Err(LayoutError);
        }
        let max_align = if self.align() >= align {
            self.align()
        } else {
            align
        };
        Layout::from_size_align(self.size(), max_align)
    }

    /// Creates a layout describing `n` instances of `self`, with padding between each instance.
    #[inline]
    pub const fn repeat(&self, n: usize) -> Result<(Self, usize), LayoutError> {
        let padded_size = self.size() + self.padding_needed_for(self.align());
        // No padding follows the last instance.
        let (before_last, last) = if n == 0 { (0, 0) } else { (n - 1, self.size()) };
        let alloc_size = match crate::num::checked_mul_usize(padded_size, before_last) {
            crate::option::Option::Some(v) => match crate::num::checked_add_usize(v, last) {
                crate::option::Option::Some(v) => v,
                crate::option::Option::None => return Err(LayoutError),
            },
            crate::option::Option::None => return Err(LayoutError),
        };
        match Layout::from_size_align(alloc_size, self.align()) {
            Ok(layout) => Ok((layout, padded_size)),
            Err(e) => Err(e),
        }
    }

    /// Creates a layout describing `n` packed instances of `self`.
    #[inline]
    pub const fn repeat_packed(&self, n: usize) -> Result<Self, LayoutError> {
        let alloc_size = match crate::num::checked_mul_usize(self.size(), n) {
            crate::option::Option::Some(v) => v,
            crate::option::Option::None => return Err(LayoutError),
        };
        Layout::from_size_align(alloc_size, self.align())
    }

    /// Creates a layout describing the record for `self` followed by `next`, including padding.
    #[inline]
    pub const fn extend(&self, next: Self) -> Result<(Self, usize), LayoutError> {
        let new_align = if self.align() >= next.align() {
            self.align()
        } else {
            next.align()
        };
        let pad = self.padding_needed_for(next.align());
        let offset = match crate::num::checked_add_usize(self.size(), pad) {
            crate::option::Option::Some(v) => v,
            crate::option::Option::None => return Err(LayoutError),
        };
        let new_size = match crate::num::checked_add_usize(offset, next.size()) {
            crate::option::Option::Some(v) => v,
            crate::option::Option::None => return Err(LayoutError),
        };
        match Layout::from_size_align(new_size, new_align) {
            Ok(layout) => Ok((layout, offset)),
            Err(e) => Err(e),
        }
    }

    /// Creates a layout describing `self` followed by `next` without padding.
    #[inline]
    pub const fn extend_packed(&self, next: Self) -> Result<Self, LayoutError> {
        let new_size = match crate::num::checked_add_usize(self.size(), next.size()) {
            crate::option::Option::Some(v) => v,
            crate::option::Option::None => return Err(LayoutError),
        };
        Layout::from_size_align(new_size, self.align())
    }

    /// Creates a layout describing the record for `[T; n]`.
    #[inline]
    pub const fn array<T>(n: usize) -> Result<Self, LayoutError> {
        let elem_size = mem::size_of::<T>();
        let elem_align = mem::align_of::<T>();
        let total = match crate::num::checked_mul_usize(elem_size, n) {
            crate::option::Option::Some(v) => v,
            crate::option::Option::None => return Err(LayoutError),
        };
        Layout::from_size_align(total, elem_align)
    }
}

/// A memory allocator that can be registered as the standard library's default
/// through the `#[global_allocator]` attribute.
pub unsafe trait GlobalAlloc {
    /// Allocate memory as described by the given `layout`.
    unsafe fn alloc(&self, layout: Layout) -> *mut u8;

    /// Deallocate the block of memory at the given `ptr` pointer with the given `layout`.
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout);

    /// Behaves like `alloc`, but also ensures that the contents are set to zero before being returned.
    #[inline]
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let size = layout.size();
        let ptr = self.alloc(layout);
        if !ptr.is_null() {
            ptr::write_bytes(ptr, 0, size);
        }
        ptr
    }

    /// Shrink or grow a block of memory to the given `new_size`.
    #[inline]
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let new_layout = Layout::from_size_align_unchecked(new_size, layout.align());
        let new_ptr = self.alloc(new_layout);
        if !new_ptr.is_null() {
            let copy_len = if layout.size() < new_size {
                layout.size()
            } else {
                new_size
            };
            ptr::copy_nonoverlapping(ptr, new_ptr, copy_len);
            self.dealloc(ptr, layout);
        }
        new_ptr
    }
}

/// An implementation of `Allocator` can allocate, grow, shrink, and deallocate arbitrary blocks of data.
pub unsafe trait Allocator {
    fn allocate(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError>;

    unsafe fn deallocate(&self, ptr: NonNull<u8>, layout: Layout);

    #[inline]
    fn allocate_zeroed(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
        match self.allocate(layout) {
            Ok(ptr) => {
                unsafe {
                    ptr::write_bytes(ptr.as_mut_ptr(), 0, ptr.len());
                }
                Ok(ptr)
            }
            Err(e) => Err(e),
        }
    }

    #[inline]
    unsafe fn grow(
        &self,
        ptr: NonNull<u8>,
        old_layout: Layout,
        new_layout: Layout,
    ) -> Result<NonNull<[u8]>, AllocError> {
        let new_ptr = match self.allocate(new_layout) {
            Ok(p) => p,
            Err(e) => return Err(e),
        };
        ptr::copy_nonoverlapping(ptr.as_ptr(), new_ptr.as_mut_ptr(), old_layout.size());
        self.deallocate(ptr, old_layout);
        Ok(new_ptr)
    }

    #[inline]
    unsafe fn grow_zeroed(
        &self,
        ptr: NonNull<u8>,
        old_layout: Layout,
        new_layout: Layout,
    ) -> Result<NonNull<[u8]>, AllocError> {
        let new_ptr = match self.allocate_zeroed(new_layout) {
            Ok(p) => p,
            Err(e) => return Err(e),
        };
        ptr::copy_nonoverlapping(ptr.as_ptr(), new_ptr.as_mut_ptr(), old_layout.size());
        self.deallocate(ptr, old_layout);
        Ok(new_ptr)
    }

    #[inline]
    unsafe fn shrink(
        &self,
        ptr: NonNull<u8>,
        old_layout: Layout,
        new_layout: Layout,
    ) -> Result<NonNull<[u8]>, AllocError> {
        let new_ptr = match self.allocate(new_layout) {
            Ok(p) => p,
            Err(e) => return Err(e),
        };
        ptr::copy_nonoverlapping(ptr.as_ptr(), new_ptr.as_mut_ptr(), new_layout.size());
        self.deallocate(ptr, old_layout);
        Ok(new_ptr)
    }

    #[inline]
    fn by_ref(&self) -> &Self
    where
        Self: Sized,
    {
        self
    }
}

unsafe impl<A: Allocator + ?Sized> Allocator for &A {
    #[inline]
    fn allocate(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
        (**self).allocate(layout)
    }

    #[inline]
    unsafe fn deallocate(&self, ptr: NonNull<u8>, layout: Layout) {
        (**self).deallocate(ptr, layout);
    }

    #[inline]
    fn allocate_zeroed(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
        (**self).allocate_zeroed(layout)
    }

    #[inline]
    unsafe fn grow(
        &self,
        ptr: NonNull<u8>,
        old_layout: Layout,
        new_layout: Layout,
    ) -> Result<NonNull<[u8]>, AllocError> {
        (**self).grow(ptr, old_layout, new_layout)
    }

    #[inline]
    unsafe fn grow_zeroed(
        &self,
        ptr: NonNull<u8>,
        old_layout: Layout,
        new_layout: Layout,
    ) -> Result<NonNull<[u8]>, AllocError> {
        (**self).grow_zeroed(ptr, old_layout, new_layout)
    }

    #[inline]
    unsafe fn shrink(
        &self,
        ptr: NonNull<u8>,
        old_layout: Layout,
        new_layout: Layout,
    ) -> Result<NonNull<[u8]>, AllocError> {
        (**self).shrink(ptr, old_layout, new_layout)
    }
}

/// Sends the allocations of the program to the static that has `#[global_allocator]`.
#[macro_export]
#[doc(hidden)]
macro_rules! __silk_global_alloc {
    ($global:ident) => {
        const _: () = {
            #[unsafe(export_name = "__rust_alloc")]
            unsafe extern "C" fn alloc(size: usize, align: usize) -> *mut u8 {
                unsafe {
                    let layout = $crate::alloc::Layout::from_size_align_unchecked(size, align);
                    $crate::alloc::GlobalAlloc::alloc(&$global, layout)
                }
            }

            #[unsafe(export_name = "__rust_alloc_zeroed")]
            unsafe extern "C" fn alloc_zeroed(size: usize, align: usize) -> *mut u8 {
                unsafe {
                    let layout = $crate::alloc::Layout::from_size_align_unchecked(size, align);
                    $crate::alloc::GlobalAlloc::alloc_zeroed(&$global, layout)
                }
            }

            #[unsafe(export_name = "__rust_dealloc")]
            unsafe extern "C" fn dealloc(ptr: *mut u8, size: usize, align: usize) {
                unsafe {
                    let layout = $crate::alloc::Layout::from_size_align_unchecked(size, align);
                    $crate::alloc::GlobalAlloc::dealloc(&$global, ptr, layout)
                }
            }

            #[unsafe(export_name = "__rust_realloc")]
            unsafe extern "C" fn realloc(ptr: *mut u8, size: usize, align: usize, new_size: usize) -> *mut u8 {
                unsafe {
                    let layout = $crate::alloc::Layout::from_size_align_unchecked(size, align);
                    $crate::alloc::GlobalAlloc::realloc(&$global, ptr, layout, new_size)
                }
            }
        };
    };
}
