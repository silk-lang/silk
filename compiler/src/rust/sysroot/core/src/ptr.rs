//! Manually managed pointers and `NonNull<T>`.

use crate::clone::Clone;
use crate::cmp::{Eq, Ord, Ordering, PartialEq, PartialOrd};
use crate::convert::From;
use crate::fmt;
use crate::hash::{Hash, Hasher};
use crate::intrinsics;
use crate::marker::{Copy, PhantomData, Sized, Unsize};
use crate::mem::{self, MaybeUninit};
use crate::ops::{CoerceUnsized, DispatchFromDyn};
use crate::option::Option::{self, None, Some};

/// Creates a null raw pointer.
#[inline(always)]
#[rustc_promotable]
pub const fn null<T>() -> *const T {
    0usize as *const T
}

/// Creates a null mutable raw pointer.
#[inline(always)]
#[rustc_promotable]
pub const fn null_mut<T>() -> *mut T {
    0usize as *mut T
}

/// Creates a new pointer that is dangling, but non-null and well-aligned for `T`.
#[inline(always)]
pub const fn dangling<T>() -> *const T {
    mem::align_of::<T>() as *const T
}

/// Creates a new mutable pointer that is dangling, but non-null and well-aligned for `T`.
#[inline(always)]
pub const fn dangling_mut<T>() -> *mut T {
    mem::align_of::<T>() as *mut T
}

/// Converts a shared reference to a raw pointer.
#[inline(always)]
pub const fn from_ref<T: ?Sized>(r: &T) -> *const T {
    r as *const T
}

/// Converts a mutable reference to a mutable raw pointer.
#[inline(always)]
pub const fn from_mut<T: ?Sized>(r: &mut T) -> *mut T {
    r as *mut T
}

/// Creates a `*const` raw pointer to a place without creating an intermediate reference.
#[macro_export]
macro_rules! addr_of {
    ($place:expr) => {
        &raw const $place
    };
}

/// Creates a `*mut` raw pointer to a place without creating an intermediate reference.
#[macro_export]
macro_rules! addr_of_mut {
    ($place:expr) => {
        &raw mut $place
    };
}

pub use crate::addr_of;
pub use crate::addr_of_mut;

/// Creates a pointer with the given address and no provenance.
#[inline(always)]
pub const fn without_provenance<T>(addr: usize) -> *const T {
    addr as *const T
}

/// Creates a mutable pointer with the given address and no provenance.
#[inline(always)]
pub const fn without_provenance_mut<T>(addr: usize) -> *mut T {
    addr as *mut T
}

/// Converts an address back to a pointer, with some previously exposed provenance.
#[inline(always)]
pub const fn with_exposed_provenance<T>(addr: usize) -> *const T {
    addr as *const T
}

/// Converts an address back to a mutable pointer, with some previously exposed provenance.
#[inline(always)]
pub const fn with_exposed_provenance_mut<T>(addr: usize) -> *mut T {
    addr as *mut T
}

/// Hashes the address (and metadata) of a pointer, not the value it points to.
#[inline]
pub fn hash<T: ?Sized, S: Hasher>(hashee: *const T, into: &mut S) {
    hashee.hash(into);
}

/// `p` pointing to `data` instead, with the metadata of `p`.
#[inline(always)]
pub(crate) const fn set_data<T: ?Sized>(p: *const T, data: *const u8) -> *const T {
    let mut raw = p;
    // The data pointer is the first word of a wide pointer.
    unsafe { *((&mut raw as *mut *const T) as *mut *const u8) = data };
    raw
}

/// The same for mutable pointers.
#[inline(always)]
pub(crate) const fn set_data_mut<T: ?Sized>(p: *mut T, data: *mut u8) -> *mut T {
    set_data(p as *const T, data as *const u8) as *mut T
}

/// The number of elements of `size` bytes to add to `addr` until it is a multiple of `align`, a power
/// of two, or `usize::MAX` when no number is enough.
pub(crate) fn align_offset(addr: usize, size: usize, align: usize) -> usize {
    let off = addr & (align - 1);
    if off == 0 {
        return 0;
    }
    if size == 1 {
        return align - off;
    }
    let shift = if size == 0 { align.trailing_zeros() } else { size.trailing_zeros().min(align.trailing_zeros()) };
    let gcd = 1usize << shift;
    if off & (gcd - 1) != 0 {
        return usize::MAX;
    }
    let modulus = align >> shift;
    let stride = (size >> shift) & (modulus - 1);
    // The inverse of an odd number modulo a power of two; every step doubles the number of right bits.
    let mut inv = stride;
    let mut bits = 3;
    while bits < usize::BITS {
        inv = inv.wrapping_mul(2usize.wrapping_sub(stride.wrapping_mul(inv)));
        bits *= 2;
    }
    ((align - off) >> shift).wrapping_mul(inv) & (modulus - 1)
}

/// Copies `count * size_of::<T>()` bytes from `src` to `dst`. The source and destination may overlap.
#[inline(always)]
pub const unsafe fn copy<T>(src: *const T, dst: *mut T, count: usize) {
    intrinsics::copy(src, dst, count);
}

/// Copies `count * size_of::<T>()` bytes from `src` to `dst`. The source and destination must not overlap.
#[inline(always)]
pub const unsafe fn copy_nonoverlapping<T>(src: *const T, dst: *mut T, count: usize) {
    intrinsics::copy_nonoverlapping(src, dst, count);
}

/// Invokes the `memset` equivalent to write `count * size_of::<T>()` bytes with `val`.
#[inline(always)]
pub const unsafe fn write_bytes<T>(dst: *mut T, val: u8, count: usize) {
    intrinsics::write_bytes(dst, val, count);
}

/// Reads the value from `src` without moving it.
#[inline(always)]
pub const unsafe fn read<T>(src: *const T) -> T {
    #[cfg(silk_rustc)]
    {
        intrinsics::read_via_copy(src)
    }
    #[cfg(not(silk_rustc))]
    {
        let mut tmp = MaybeUninit::<T>::uninit();
        copy_nonoverlapping(src, tmp.as_mut_ptr(), 1);
        tmp.assume_init()
    }
}

/// Reads the value from `src` without moving it, using a volatile load.
#[inline(always)]
pub unsafe fn read_volatile<T>(src: *const T) -> T {
    intrinsics::volatile_load(src)
}

/// Reads the value from `src` without moving it, without assuming `src` is aligned.
#[inline(always)]
pub const unsafe fn read_unaligned<T>(src: *const T) -> T {
    let mut tmp = MaybeUninit::<T>::uninit();
    copy_nonoverlapping(src as *const u8, tmp.as_mut_ptr() as *mut u8, mem::size_of::<T>());
    tmp.assume_init()
}

/// Overwrites a memory location with the given value without reading or dropping the old value.
#[inline(always)]
pub const unsafe fn write<T>(dst: *mut T, src: T) {
    #[cfg(silk_rustc)]
    {
        intrinsics::write_via_move(dst, src);
    }
    #[cfg(not(silk_rustc))]
    {
        ::core::ptr::write(dst, src);
    }
}

/// Performs a volatile write of a memory location with the given value.
#[inline(always)]
pub unsafe fn write_volatile<T>(dst: *mut T, src: T) {
    intrinsics::volatile_store(dst, src);
}

/// Overwrites a memory location with `src` without assuming `dst` is properly aligned.
#[inline(always)]
pub const unsafe fn write_unaligned<T>(dst: *mut T, src: T) {
    let tmp = mem::ManuallyDrop::new(src);
    copy_nonoverlapping(
        (&tmp as *const mem::ManuallyDrop<T>) as *const u8,
        dst as *mut u8,
        mem::size_of::<T>(),
    );
}

/// Moves `src` into the pointed `dst`, returning the previous `dst` value.
#[inline]
pub const unsafe fn replace<T>(dst: *mut T, src: T) -> T {
    let old = read(dst);
    write(dst, src);
    old
}

/// Swaps the values at two mutable locations of the same type, without deinitializing either.
/// The regions may overlap.
#[inline]
pub const unsafe fn swap<T>(x: *mut T, y: *mut T) {
    let mut tmp = MaybeUninit::<T>::uninit();
    copy_nonoverlapping(x, tmp.as_mut_ptr(), 1);
    copy(y, x, 1);
    copy_nonoverlapping(tmp.as_ptr(), y, 1);
}

/// Swaps `count * size_of::<T>()` bytes between two non-overlapping regions `x` and `y`.
#[inline]
pub const unsafe fn swap_nonoverlapping<T>(x: *mut T, y: *mut T, count: usize) {
    let mut a = x as *mut u8;
    let mut b = y as *mut u8;
    let total = count * mem::size_of::<T>();
    let mut i = 0usize;
    // The bytes may be padding, or parts of pointers.
    while i + 8 <= total {
        let pa = a.add(i) as *mut MaybeUninit<u64>;
        let pb = b.add(i) as *mut MaybeUninit<u64>;
        let va = read_unaligned(pa);
        let vb = read_unaligned(pb);
        write_unaligned(pa, vb);
        write_unaligned(pb, va);
        i += 8;
    }
    while i < total {
        let pa = a.add(i) as *mut MaybeUninit<u8>;
        let pb = b.add(i) as *mut MaybeUninit<u8>;
        let va = *pa;
        *pa = *pb;
        *pb = va;
        i += 1;
    }
}

/// Executes the destructor (if any) of the pointed-to value.
#[inline(always)]
pub unsafe fn drop_in_place<T: ?Sized>(to_drop: *mut T) {
    intrinsics::drop_in_place(to_drop);
}

/// Forms a raw slice from a pointer and a length.
#[inline(always)]
pub const fn slice_from_raw_parts<T>(data: *const T, len: usize) -> *const [T] {
    #[cfg(silk_rustc)]
    {
        #[repr(C)]
        struct FatPtr<T> {
            ptr: *const T,
            len: usize,
        }
        unsafe { mem::transmute(FatPtr { ptr: data, len }) }
    }
    #[cfg(not(silk_rustc))]
    {
        ::core::ptr::slice_from_raw_parts(data, len)
    }
}

/// Forms a mutable raw slice from a mutable pointer and a length.
#[inline(always)]
pub const fn slice_from_raw_parts_mut<T>(data: *mut T, len: usize) -> *mut [T] {
    #[cfg(silk_rustc)]
    {
        #[repr(C)]
        struct FatPtrMut<T> {
            ptr: *mut T,
            len: usize,
        }
        unsafe { mem::transmute(FatPtrMut { ptr: data, len }) }
    }
    #[cfg(not(silk_rustc))]
    {
        ::core::ptr::slice_from_raw_parts_mut(data, len)
    }
}

/// Compares raw pointers for equality (including fat pointer metadata).
#[inline(always)]
#[allow(ambiguous_wide_pointer_comparisons)]
pub fn eq<T: ?Sized>(a: *const T, b: *const T) -> bool {
    a == b
}

/// Compares the address portion of two raw pointers for equality, ignoring metadata.
#[inline(always)]
pub fn addr_eq<T: ?Sized, U: ?Sized>(p: *const T, q: *const U) -> bool {
    (p as *const u8 as usize) == (q as *const u8 as usize)
}

/// Compares two function pointers for address equality.
#[inline(always)]
pub fn fn_addr_eq<T: Copy, U: Copy>(f: T, g: U) -> bool {
    unsafe {
        let a: usize = mem::transmute_copy(&f);
        let b: usize = mem::transmute_copy(&g);
        a == b
    }
}

/// `*mut T` but non-zero and covariant.
#[cfg_attr(silk_rustc, lang = "non_null")]
#[repr(transparent)]
pub struct NonNull<T: ?Sized> {
    pub(crate) pointer: *const T,
}

impl<T: ?Sized> Clone for NonNull<T> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: ?Sized> Copy for NonNull<T> {}

impl<T: ?Sized> PartialEq for NonNull<T> {
    #[inline(always)]
    #[allow(ambiguous_wide_pointer_comparisons)]
    fn eq(&self, other: &Self) -> bool {
        self.pointer == other.pointer
    }
}

impl<T: ?Sized> Eq for NonNull<T> {}

impl<T: ?Sized> PartialOrd for NonNull<T> {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> crate::cmp::CmpOption<Ordering> {
        crate::cmp::to_cmp_opt(Some(self.cmp(other)))
    }
}

impl<T: ?Sized> Ord for NonNull<T> {
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering {
        let a = self.pointer as *const u8 as usize;
        let b = other.pointer as *const u8 as usize;
        if a < b {
            Ordering::Less
        } else if a > b {
            Ordering::Greater
        } else {
            Ordering::Equal
        }
    }
}

impl<T: ?Sized> Hash for NonNull<T> {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        (self.pointer as *const u8 as usize).hash(state);
    }
}

impl<T: ?Sized> fmt::Debug for NonNull<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Pointer::fmt(&self.pointer, f)
    }
}

impl<T: ?Sized> fmt::Pointer for NonNull<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Pointer::fmt(&self.pointer, f)
    }
}

impl<T: ?Sized> From<&mut T> for NonNull<T> {
    #[inline(always)]
    fn from(reference: &mut T) -> Self {
        NonNull {
            pointer: reference as *mut T as *const T,
        }
    }
}

impl<T: ?Sized> From<&T> for NonNull<T> {
    #[inline(always)]
    fn from(reference: &T) -> Self {
        NonNull {
            pointer: reference as *const T,
        }
    }
}

#[cfg(silk_rustc)]
impl<T: ?Sized + Unsize<U>, U: ?Sized> CoerceUnsized<NonNull<U>> for NonNull<T> {}
#[cfg(silk_rustc)]
impl<T: ?Sized + Unsize<U>, U: ?Sized> DispatchFromDyn<NonNull<U>> for NonNull<T> {}

impl<T> NonNull<T> {
    /// Creates a pointer with the given address and no provenance.
    #[inline(always)]
    pub const fn without_provenance(addr: crate::num::NonZeroUsize) -> Self {
        NonNull {
            pointer: addr.get() as *const T,
        }
    }

    /// Converts an address back to a pointer, with some previously exposed provenance.
    #[inline(always)]
    pub fn with_exposed_provenance(addr: crate::num::NonZeroUsize) -> Self {
        NonNull {
            pointer: addr.get() as *const T,
        }
    }

    /// The number of elements to add until the pointer is aligned to `align`.
    #[inline]
    pub fn align_offset(self, align: usize) -> usize {
        self.as_ptr().align_offset(align)
    }

    /// Whether the pointer is aligned for `T`.
    #[inline]
    pub fn is_aligned(self) -> bool {
        self.as_ptr().is_aligned()
    }

    /// The distance to `origin`, which must not be larger than `self`, in units of `T`.
    #[inline(always)]
    pub const unsafe fn offset_from_unsigned(self, origin: NonNull<T>) -> usize {
        self.offset_from(origin) as usize
    }

    /// Creates a new `NonNull` that is dangling, but well-aligned.
    #[inline(always)]
    pub const fn dangling() -> Self {
        unsafe { NonNull::new_unchecked(dangling_mut::<T>()) }
    }

    /// Creates a `NonNull` from a raw pointer if it is non-null.
    #[inline(always)]
    pub const fn new(ptr: *mut T) -> Option<Self> {
        if !ptr.is_null() {
            Some(unsafe { Self::new_unchecked(ptr) })
        } else {
            None
        }
    }

    /// Converts a non-null `NonNull` slice from pointer + length.
    #[inline(always)]
    pub const fn slice_from_raw_parts(data: NonNull<T>, len: usize) -> NonNull<[T]> {
        unsafe { NonNull::new_unchecked(slice_from_raw_parts_mut(data.as_ptr(), len)) }
    }

    /// Reads the value from `self` without moving it.
    #[inline(always)]
    pub const unsafe fn read(self) -> T {
        read(self.as_ptr())
    }

    /// Volatile read.
    #[inline(always)]
    pub unsafe fn read_volatile(self) -> T {
        read_volatile(self.as_ptr())
    }

    /// Unaligned read.
    #[inline(always)]
    pub const unsafe fn read_unaligned(self) -> T {
        read_unaligned(self.as_ptr())
    }

    /// Copies `count` elements from `src` to `self`.
    #[inline(always)]
    pub const unsafe fn copy_from(self, src: NonNull<T>, count: usize) {
        copy(src.as_ptr(), self.as_ptr(), count);
    }

    /// Copies `count` non-overlapping elements from `src` to `self`.
    #[inline(always)]
    pub const unsafe fn copy_from_nonoverlapping(self, src: NonNull<T>, count: usize) {
        copy_nonoverlapping(src.as_ptr(), self.as_ptr(), count);
    }

    /// Copies `count` elements from `self` to `dest`.
    #[inline(always)]
    pub const unsafe fn copy_to(self, dest: NonNull<T>, count: usize) {
        copy(self.as_ptr(), dest.as_ptr(), count);
    }

    /// Copies `count` non-overlapping elements from `self` to `dest`.
    #[inline(always)]
    pub const unsafe fn copy_to_nonoverlapping(self, dest: NonNull<T>, count: usize) {
        copy_nonoverlapping(self.as_ptr(), dest.as_ptr(), count);
    }

    /// Writes `val` to `self`.
    #[inline(always)]
    pub const unsafe fn write(self, val: T) {
        write(self.as_ptr(), val);
    }

    /// Sets `count * size_of::<T>()` bytes to `val`.
    #[inline(always)]
    pub const unsafe fn write_bytes(self, val: u8, count: usize) {
        write_bytes(self.as_ptr(), val, count);
    }

    /// Volatile write.
    #[inline(always)]
    pub unsafe fn write_volatile(self, val: T) {
        write_volatile(self.as_ptr(), val);
    }

    /// Unaligned write.
    #[inline(always)]
    pub const unsafe fn write_unaligned(self, val: T) {
        write_unaligned(self.as_ptr(), val);
    }

    /// Replaces the value at `self` with `src`, returning the old value.
    #[inline(always)]
    pub const unsafe fn replace(self, src: T) -> T {
        replace(self.as_ptr(), src)
    }

    /// Swaps the values at `self` and `with`.
    #[inline(always)]
    pub const unsafe fn swap(self, with: NonNull<T>) {
        swap(self.as_ptr(), with.as_ptr());
    }

    /// Offsets the pointer by `count` elements.
    #[inline(always)]
    pub const unsafe fn offset(self, count: isize) -> Self {
        NonNull::new_unchecked(self.as_ptr().offset(count))
    }

    /// Adds `count` elements to the pointer.
    #[inline(always)]
    pub const unsafe fn add(self, count: usize) -> Self {
        NonNull::new_unchecked(self.as_ptr().add(count))
    }

    /// Subtracts `count` elements from the pointer.
    #[inline(always)]
    pub const unsafe fn sub(self, count: usize) -> Self {
        NonNull::new_unchecked(self.as_ptr().sub(count))
    }

    /// Signed offset in units of `T` between `self` and `origin`.
    #[inline(always)]
    pub const unsafe fn offset_from(self, origin: NonNull<T>) -> isize {
        intrinsics::ptr_offset_from(self.as_ptr(), origin.as_ptr())
    }

    /// Returns a shared reference to `MaybeUninit<T>`.
    #[inline(always)]
    pub const unsafe fn as_uninit_ref<'a>(self) -> &'a MaybeUninit<T> {
        &*(self.as_ptr() as *const MaybeUninit<T>)
    }

    /// Returns a mutable reference to `MaybeUninit<T>`.
    #[inline(always)]
    pub const unsafe fn as_uninit_mut<'a>(self) -> &'a mut MaybeUninit<T> {
        &mut *(self.as_ptr() as *mut MaybeUninit<T>)
    }
}

impl<T: ?Sized> NonNull<T> {
    /// Converts a reference to a `NonNull` pointer.
    #[inline(always)]
    pub const fn from_ref(r: &T) -> Self {
        NonNull { pointer: r as *const T }
    }

    /// Converts a mutable reference to a `NonNull` pointer.
    #[inline(always)]
    pub const fn from_mut(r: &mut T) -> Self {
        NonNull {
            pointer: r as *mut T as *const T,
        }
    }

    /// Exposes the provenance of the pointer and returns its address.
    #[inline(always)]
    pub fn expose_provenance(self) -> crate::num::NonZeroUsize {
        self.addr()
    }

    /// The pointer with the address that `f` makes of the present one.
    #[inline(always)]
    pub fn map_addr<F: crate::ops::FnOnce(crate::num::NonZeroUsize) -> crate::num::NonZeroUsize>(self, f: F) -> Self {
        self.with_addr(f(self.addr()))
    }

    /// The distance between two pointers in bytes.
    #[inline(always)]
    pub const unsafe fn byte_offset_from<U: ?Sized>(self, origin: NonNull<U>) -> isize {
        self.pointer.byte_offset_from(origin.pointer)
    }

    /// The distance to `origin`, which must not be larger than `self`, in bytes.
    #[inline(always)]
    pub const unsafe fn byte_offset_from_unsigned<U: ?Sized>(self, origin: NonNull<U>) -> usize {
        self.pointer.byte_offset_from_unsigned(origin.pointer)
    }

    /// Creates a new `NonNull` without checking for null.
    #[inline(always)]
    pub const unsafe fn new_unchecked(ptr: *mut T) -> Self {
        NonNull { pointer: ptr }
    }

    /// Acquires the underlying `*mut` pointer.
    #[inline(always)]
    pub const fn as_ptr(self) -> *mut T {
        self.pointer as *mut T
    }

    /// Casts to a pointer of another type.
    #[inline(always)]
    pub const fn cast<U>(self) -> NonNull<U> {
        NonNull {
            pointer: self.pointer as *const U,
        }
    }

    /// Returns a shared reference to the value.
    #[inline(always)]
    pub const unsafe fn as_ref<'a>(&self) -> &'a T {
        &*self.as_ptr()
    }

    /// Returns a unique reference to the value.
    #[inline(always)]
    pub const unsafe fn as_mut<'a>(&mut self) -> &'a mut T {
        &mut *self.as_ptr()
    }

    /// Drops the pointed-to value in place.
    #[inline(always)]
    pub unsafe fn drop_in_place(self) {
        drop_in_place(self.as_ptr());
    }

    /// Gets the address portion of the pointer as a `crate::num::NonZeroUsize`.
    #[inline(always)]
    pub fn addr(self) -> crate::num::NonZeroUsize {
        unsafe { crate::num::NonZeroUsize::new_unchecked(self.pointer as *const u8 as usize) }
    }

    /// Creates a new pointer with the given address and the provenance of `self`.
    #[inline(always)]
    pub fn with_addr(self, addr: crate::num::NonZeroUsize) -> Self {
        let cur = self.pointer as *const u8 as usize;
        let diff = (addr.get() as isize).wrapping_sub(cur as isize);
        unsafe { self.byte_offset(diff) }
    }

    /// Offsets the pointer by `count` bytes.
    #[inline(always)]
    pub const unsafe fn byte_offset(self, count: isize) -> Self {
        NonNull {
            pointer: set_data(self.pointer, (self.pointer as *const u8).offset(count)),
        }
    }

    /// Adds `count` bytes to the pointer.
    #[inline(always)]
    pub const unsafe fn byte_add(self, count: usize) -> Self {
        self.byte_offset(count as isize)
    }

    /// Subtracts `count` bytes from the pointer.
    #[inline(always)]
    pub const unsafe fn byte_sub(self, count: usize) -> Self {
        self.byte_offset((count as isize).wrapping_neg())
    }
}

impl<T> NonNull<[T]> {
    /// Returns the length of a non-null slice pointer.
    #[inline(always)]
    pub const fn len(self) -> usize {
        unsafe { (&*self.as_ptr()).len() }
    }

    /// Returns `true` if the non-null slice pointer has length 0.
    #[inline(always)]
    pub const fn is_empty(self) -> bool {
        self.len() == 0
    }

    /// Returns a non-null pointer to the slice's buffer.
    #[inline(always)]
    pub const fn as_non_null_ptr(self) -> NonNull<T> {
        self.cast()
    }

    /// Returns a raw mutable pointer to the slice's buffer.
    #[inline(always)]
    pub const fn as_mut_ptr(self) -> *mut T {
        self.as_ptr() as *mut T
    }

    /// Returns a shared reference to a slice of `MaybeUninit<T>`.
    #[inline(always)]
    pub const unsafe fn as_uninit_slice<'a>(self) -> &'a [MaybeUninit<T>] {
        crate::slice::from_raw_parts(self.as_ptr() as *const MaybeUninit<T>, self.len())
    }

    /// Returns a mutable reference to a slice of `MaybeUninit<T>`.
    #[inline(always)]
    pub const unsafe fn as_uninit_slice_mut<'a>(self) -> &'a mut [MaybeUninit<T>] {
        crate::slice::from_raw_parts_mut(self.as_mut_ptr() as *mut MaybeUninit<T>, self.len())
    }
}

impl<T> crate::default::Default for *const T {
    fn default() -> Self {
        null()
    }
}

impl<T> crate::default::Default for *mut T {
    fn default() -> Self {
        null_mut()
    }
}
