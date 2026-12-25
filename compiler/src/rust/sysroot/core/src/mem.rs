//! Basic functions for dealing with memory.

use crate::clone::Clone;
use crate::cmp::{Eq, PartialEq};
use crate::default::Default;
use crate::fmt;
use crate::hash::{Hash, Hasher};
use crate::intrinsics;
#[cfg(silk_rustc)]
use crate::marker::DiscriminantKind;
use crate::marker::{Copy, Sized};
use crate::ops::{Deref, DerefMut};
use crate::ptr;

/// Returns the size of a type in bytes.
#[inline(always)]
#[rustc_promotable]
pub const fn size_of<T>() -> usize {
    intrinsics::size_of::<T>()
}

/// Returns the ABI-required minimum alignment of a type in bytes.
#[inline(always)]
#[rustc_promotable]
pub const fn align_of<T>() -> usize {
    intrinsics::min_align_of::<T>()
}

/// Returns the size of the pointed-to value in bytes.
#[inline(always)]
pub const fn size_of_val<T: ?Sized>(val: &T) -> usize {
    unsafe { intrinsics::size_of_val(val) }
}

/// Returns the ABI-required minimum alignment of the pointed-to value in bytes.
#[inline(always)]
pub const fn align_of_val<T: ?Sized>(val: &T) -> usize {
    unsafe { intrinsics::min_align_of_val(val) }
}

/// Returns the size of the value that a raw pointer points to.
#[inline(always)]
pub const unsafe fn size_of_val_raw<T: ?Sized>(val: *const T) -> usize {
    intrinsics::size_of_val(val)
}

/// Returns the alignment of the value that a raw pointer points to.
#[inline(always)]
pub const unsafe fn align_of_val_raw<T: ?Sized>(val: *const T) -> usize {
    intrinsics::min_align_of_val(val)
}

/// Creates a value of a type without size, which may not be otherwise constructible.
#[inline]
#[cfg_attr(silk_rustc, track_caller)]
pub const unsafe fn conjure_zst<T>() -> T {
    if size_of::<T>() != 0 {
        crate::panicking::panic("mem::conjure_zst invoked on a non-zero-sized type");
    }
    MaybeUninit::<T>::uninit().assume_init()
}

/// Pretends to have a value of `T`. Use `MaybeUninit` instead.
#[inline]
#[deprecated(since = "1.39.0", note = "use `mem::MaybeUninit` instead")]
pub unsafe fn uninitialized<T>() -> T {
    // rustc fills the value, so that wrong uses fail in the same way each time.
    let mut val = MaybeUninit::<T>::uninit();
    ptr::write_bytes(val.as_mut_ptr() as *mut u8, 0x01, size_of::<T>());
    val.assume_init()
}

/// Returns `true` if dropping values of type `T` matters.
#[inline(always)]
pub const fn needs_drop<T: ?Sized>() -> bool {
    intrinsics::needs_drop::<T>()
}

/// Takes ownership and "forgets" about the value without running its destructor.
#[inline(always)]
pub const fn forget<T>(t: T) {
    let _ = ManuallyDrop::new(t);
}

/// Disposes of a value.
#[inline(always)]
pub fn drop<T>(_x: T) {}

/// Moves `src` into the referenced `dest`, returning the previous `dest` value.
#[inline]
pub const fn replace<T>(dest: &mut T, src: T) -> T {
    unsafe {
        let result = intrinsics::read_via_copy(dest);
        intrinsics::write_via_move(dest, src);
        result
    }
}

/// Swaps the values at two mutable locations, without deinitializing either one.
#[inline]
pub const fn swap<T>(x: &mut T, y: &mut T) {
    unsafe {
        let a = ptr::read(x);
        let b = ptr::read(y);
        ptr::write(x, b);
        ptr::write(y, a);
    }
}

/// Replaces `dest` with the default value of `T`, returning the previous `dest` value.
#[inline]
pub fn take<T: Default>(dest: &mut T) -> T {
    replace(dest, T::default())
}

/// Reinterprets the bits of a value of one type as another type.
pub use crate::intrinsics::transmute;

/// Interprets `src` as having type `&Dst` and reads a copy of it.
#[inline(always)]
pub const unsafe fn transmute_copy<Src: ?Sized, Dst>(src: &Src) -> Dst {
    if align_of::<Dst>() > align_of_val(src) {
        ptr::read_unaligned(src as *const Src as *const Dst)
    } else {
        ptr::read(src as *const Src as *const Dst)
    }
}

/// Returns the value of type `T` represented by the all-zero byte-pattern.
#[inline]
pub const unsafe fn zeroed<T>() -> T {
    MaybeUninit::<T>::zeroed().assume_init()
}

/// Opaque type representing the discriminant of an enum.
#[cfg(silk_rustc)]
pub struct Discriminant<T>(<T as DiscriminantKind>::Discriminant);

#[cfg(not(silk_rustc))]
pub struct Discriminant<T>(::core::mem::Discriminant<T>);

impl<T> Clone for Discriminant<T> {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Discriminant<T> {}

impl<T> PartialEq for Discriminant<T> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl<T> Eq for Discriminant<T> {}

impl<T> Hash for Discriminant<T> {
    #[cfg(silk_rustc)]
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }

    #[cfg(not(silk_rustc))]
    fn hash<H: Hasher>(&self, state: &mut H) {
        unsafe {
            let sz = ::core::mem::size_of::<::core::mem::Discriminant<T>>();
            let p = (&self.0 as *const ::core::mem::Discriminant<T>) as *const u8;
            state.write(crate::slice::from_raw_parts(p, sz));
        }
    }
}

impl<T> fmt::Debug for Discriminant<T> {
    #[cfg(silk_rustc)]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Discriminant").field(&self.0).finish()
    }

    #[cfg(not(silk_rustc))]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Discriminant(...)")
    }
}

/// Returns a value uniquely identifying the enum variant in `v`.
#[cfg(silk_rustc)]
#[inline]
pub const fn discriminant<T>(v: &T) -> Discriminant<T> {
    Discriminant(intrinsics::discriminant_value(v))
}

/// Returns a value uniquely identifying the enum variant in `v`.
#[cfg(not(silk_rustc))]
#[inline]
pub const fn discriminant<T>(v: &T) -> Discriminant<T> {
    Discriminant(::core::mem::discriminant(v))
}

/// A wrapper to inhibit the compiler from automatically calling `T`'s destructor.
#[cfg(silk_rustc)]
mod manually_drop_imp {
    use crate::clone::Clone;
    use crate::cmp::{Eq, PartialEq};
    use crate::default::Default;
    use crate::fmt;
    use crate::hash::{Hash, Hasher};
    use crate::marker::Copy;
    use crate::ops::{Deref, DerefMut};
    use crate::ptr;

    #[derive(PartialOrd, Ord)]
    #[lang = "manually_drop"]
    #[repr(transparent)]
    pub struct ManuallyDrop<T: ?Sized> {
        value: T,
    }

    impl<T: Copy + ?Sized> Copy for ManuallyDrop<T> {}

    impl<T: Clone + ?Sized> Clone for ManuallyDrop<T> {
        #[inline]
        fn clone(&self) -> Self {
            ManuallyDrop::new((**self).clone())
        }

        #[inline]
        fn clone_from(&mut self, source: &Self) {
            (**self).clone_from(&**source);
        }
    }

    impl<T: Default> Default for ManuallyDrop<T> {
        #[inline]
        fn default() -> Self {
            ManuallyDrop::new(T::default())
        }
    }

    #[automatically_derived]
    impl<T: PartialEq + ?Sized> PartialEq for ManuallyDrop<T> {
        #[inline]
        fn eq(&self, other: &Self) -> bool {
            (**self).eq(&**other)
        }
    }

    impl<T: Eq + ?Sized> Eq for ManuallyDrop<T> {}

    impl<T: fmt::Debug + ?Sized> fmt::Debug for ManuallyDrop<T> {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.debug_struct("ManuallyDrop").field("value", &&**self).finish()
        }
    }

    impl<T: Hash + ?Sized> Hash for ManuallyDrop<T> {
        #[inline]
        fn hash<H: Hasher>(&self, state: &mut H) {
            (**self).hash(state);
        }
    }

    impl<T> ManuallyDrop<T> {
        #[inline(always)]
        pub const fn new(value: T) -> ManuallyDrop<T> {
            ManuallyDrop { value }
        }

        #[inline(always)]
        pub const fn into_inner(slot: ManuallyDrop<T>) -> T {
            slot.value
        }

        #[inline]
        pub unsafe fn take(slot: &mut ManuallyDrop<T>) -> T {
            ptr::read(&slot.value)
        }
    }

    impl<T: ?Sized> ManuallyDrop<T> {
        #[inline(always)]
        pub unsafe fn drop(slot: &mut ManuallyDrop<T>) {
            ptr::drop_in_place(&mut slot.value);
        }
    }

    impl<T: ?Sized> Deref for ManuallyDrop<T> {
        type Target = T;
        #[inline(always)]
        fn deref(&self) -> &T {
            &self.value
        }
    }

    impl<T: ?Sized> DerefMut for ManuallyDrop<T> {
        #[inline(always)]
        fn deref_mut(&mut self) -> &mut T {
            &mut self.value
        }
    }
}

#[cfg(silk_rustc)]
pub use manually_drop_imp::ManuallyDrop;

#[cfg(not(silk_rustc))]
pub use ::core::mem::ManuallyDrop;

/// A wrapper type to construct uninitialized instances of `T`.
#[cfg_attr(silk_rustc, lang = "maybe_uninit")]
#[repr(C)]
pub union MaybeUninit<T> {
    uninit: (),
    value: ManuallyDrop<T>,
}

impl<T: Copy> Copy for MaybeUninit<T> {}

impl<T: Copy> Clone for MaybeUninit<T> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> fmt::Debug for MaybeUninit<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        try_res!(f.write_str("MaybeUninit<"));
        try_res!(f.write_str(intrinsics::type_name::<T>()));
        f.write_str(">")
    }
}

impl<T> MaybeUninit<T> {
    /// Creates a new `MaybeUninit<T>` initialized with `val`.
    #[inline(always)]
    pub const fn new(val: T) -> MaybeUninit<T> {
        MaybeUninit {
            value: ManuallyDrop::new(val),
        }
    }

    /// Creates a new `MaybeUninit<T>` in an uninitialized state.
    #[inline(always)]
    pub const fn uninit() -> MaybeUninit<T> {
        MaybeUninit { uninit: () }
    }

    /// Creates a new array of uninitialized `MaybeUninit<T>`s.
    #[inline]
    pub const fn uninit_array<const N: usize>() -> [Self; N] {
        unsafe { MaybeUninit::<[MaybeUninit<T>; N]>::uninit().assume_init() }
    }

    /// Creates a new `MaybeUninit<T>` in a zero-initialized state.
    #[inline]
    pub const fn zeroed() -> MaybeUninit<T> {
        let mut u = MaybeUninit::<T>::uninit();
        unsafe {
            ptr::write_bytes(u.as_mut_ptr() as *mut u8, 0, size_of::<T>());
        }
        u
    }

    /// Sets the value of the `MaybeUninit<T>` and returns a mutable reference to it.
    #[inline(always)]
    pub const fn write(&mut self, val: T) -> &mut T {
        *self = MaybeUninit::new(val);
        unsafe { self.assume_init_mut() }
    }

    /// Gets a pointer to the contained value.
    #[inline(always)]
    pub const fn as_ptr(&self) -> *const T {
        self as *const MaybeUninit<T> as *const T
    }

    /// Gets a mutable pointer to the contained value.
    #[inline(always)]
    pub const fn as_mut_ptr(&mut self) -> *mut T {
        self as *mut MaybeUninit<T> as *mut T
    }

    /// Extracts the value from the `MaybeUninit<T>` container.
    #[inline(always)]
    pub const unsafe fn assume_init(self) -> T {
        ManuallyDrop::into_inner(self.value)
    }

    /// Reads the value from the `MaybeUninit<T>` container without moving or dropping `self`.
    #[inline(always)]
    pub const unsafe fn assume_init_read(&self) -> T {
        ptr::read(self.as_ptr())
    }

    /// Drops the contained value in place.
    #[inline(always)]
    pub unsafe fn assume_init_drop(&mut self) {
        ptr::drop_in_place(self.as_mut_ptr());
    }

    /// Gets a shared reference to the contained value.
    #[inline(always)]
    pub const unsafe fn assume_init_ref(&self) -> &T {
        &*self.as_ptr()
    }

    /// Gets a mutable reference to the contained value.
    #[inline(always)]
    pub const unsafe fn assume_init_mut(&mut self) -> &mut T {
        &mut *self.as_mut_ptr()
    }

    /// Extracts the values from an array of `MaybeUninit<T>`.
    #[inline]
    pub const unsafe fn array_assume_init<const N: usize>(array: [Self; N]) -> [T; N] {
        let ptr = (&array as *const [Self; N]) as *const [T; N];
        let res = ptr::read(ptr);
        forget(array);
        res
    }

    /// Gets a shared reference to a slice of initialized values.
    #[inline(always)]
    pub const unsafe fn slice_assume_init_ref(slice: &[Self]) -> &[T] {
        &*(slice as *const [Self] as *const [T])
    }

    /// Gets a mutable reference to a slice of initialized values.
    #[inline(always)]
    pub unsafe fn slice_assume_init_mut(slice: &mut [Self]) -> &mut [T] {
        &mut *(slice as *mut [Self] as *mut [T])
    }

    /// Copies the elements from `src` to `this`, returning a mutable reference to the initialized slice.
    #[inline]
    pub fn copy_from_slice<'a>(this: &'a mut [MaybeUninit<T>], src: &[T]) -> &'a mut [T]
    where
        T: Copy,
    {
        if this.len() != src.len() {
            crate::panicking::panic("copy_from_slice: source and destination lengths differ");
        }
        unsafe {
            ptr::copy_nonoverlapping(src.as_ptr(), this.as_mut_ptr() as *mut T, src.len());
            Self::slice_assume_init_mut(this)
        }
    }

    /// Clones the elements from `src` to `this`, returning a mutable reference to the initialized slice.
    #[inline]
    pub fn clone_from_slice<'a>(this: &'a mut [MaybeUninit<T>], src: &[T]) -> &'a mut [T]
    where
        T: Clone,
    {
        if this.len() != src.len() {
            crate::panicking::panic("clone_from_slice: source and destination lengths differ");
        }
        let mut i = 0usize;
        while i < src.len() {
            this[i].write(src[i].clone());
            i += 1;
        }
        unsafe { Self::slice_assume_init_mut(this) }
    }
}

/// The offset of a field from the start of its type, in bytes.
#[cfg(silk_rustc)]
/// A pointer to a `T` that is nowhere, for `offset_of!`. What an unsized `T` has beside the address
/// is not used, since only fields with a known size have a known place.
#[doc(hidden)]
#[inline]
pub const fn __unread_pointer<T: ?Sized>() -> *const T {
    union Parts<T: ?Sized> {
        words: [usize; 2],
        pointer: *const T,
    }
    unsafe { Parts { words: [1 << 28, 1] }.pointer }
}

#[doc(hidden)]
#[inline]
pub const fn __field_address<T>(field: *const T) -> *const u8 {
    field as *const u8
}

pub macro offset_of {
    ($Container:ty, $($field:tt).+ $(,)?) => {
        {
            let base = $crate::mem::__unread_pointer::<$Container>();
            #[allow(unused_unsafe)]
            unsafe {
                $crate::mem::__field_address(&raw const (*base).$($field).+).offset_from(base as *const u8) as usize
            }
        }
    },
    // Fields such as `0. 1`, which the lexer cuts differently.
    ($Container:ty, $($field:tt)+) => {
        {
            let base = $crate::mem::__unread_pointer::<$Container>();
            #[allow(unused_unsafe)]
            unsafe {
                $crate::mem::__field_address(&raw const (*base).$($field)+).offset_from(base as *const u8) as usize
            }
        }
    },
}

impl<T> [MaybeUninit<T>] {
    /// Copies the elements of `src` and returns the initialized slice.
    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    pub const fn write_copy_of_slice(&mut self, src: &[T]) -> &mut [T]
    where
        T: Copy,
    {
        unsafe {
            let uninit_src: &[MaybeUninit<T>] = &*(src as *const [T] as *const [MaybeUninit<T>]);
            self.copy_from_slice(uninit_src);
            self.assume_init_mut()
        }
    }

    /// Clones the elements of `src` and returns the initialized slice.
    #[cfg_attr(silk_rustc, track_caller)]
    pub fn write_clone_of_slice(&mut self, src: &[T]) -> &mut [T]
    where
        T: Clone,
    {
        /// Drops the elements written so far when a clone panics.
        struct Guard<'a, T> {
            slice: &'a mut [MaybeUninit<T>],
            initialized: usize,
        }
        impl<'a, T> crate::ops::Drop for Guard<'a, T> {
            fn drop(&mut self) {
                unsafe { self.slice[..self.initialized].assume_init_drop() }
            }
        }
        if self.len() != src.len() {
            crate::panicking::panic("destination and source slices have different lengths");
        }
        let len = self.len();
        let mut guard = Guard { slice: self, initialized: 0 };
        while guard.initialized < len {
            guard.slice[guard.initialized].write(src[guard.initialized].clone());
            guard.initialized += 1;
        }
        let whole = unsafe { ptr::read(&guard.slice) };
        forget(guard);
        unsafe { whole.assume_init_mut() }
    }

    /// Drops the contained values in place.
    #[inline(always)]
    pub unsafe fn assume_init_drop(&mut self) {
        ptr::drop_in_place(self as *mut [MaybeUninit<T>] as *mut [T]);
    }

    /// Gets a shared reference to the contained values.
    #[inline(always)]
    pub const unsafe fn assume_init_ref(&self) -> &[T] {
        &*(self as *const [MaybeUninit<T>] as *const [T])
    }

    /// Gets a mutable reference to the contained values.
    #[inline(always)]
    pub const unsafe fn assume_init_mut(&mut self) -> &mut [T] {
        &mut *(self as *mut [MaybeUninit<T>] as *mut [T])
    }
}

/// Runs a closure with the wrapped value when dropped.
pub struct DropGuard<T, F: crate::ops::FnOnce(T)> {
    inner: ManuallyDrop<T>,
    f: ManuallyDrop<F>,
}

impl<T, F: crate::ops::FnOnce(T)> DropGuard<T, F> {
    /// Creates a guard that calls `f` with `inner` when it is dropped.
    #[inline]
    pub const fn new(inner: T, f: F) -> Self {
        DropGuard {
            inner: ManuallyDrop::new(inner),
            f: ManuallyDrop::new(f),
        }
    }

    /// Returns the wrapped value without calling the closure.
    #[inline]
    pub fn dismiss(guard: Self) -> T {
        let mut guard = ManuallyDrop::new(guard);
        unsafe {
            let value = ptr::read(&*guard.inner);
            ManuallyDrop::drop(&mut guard.f);
            value
        }
    }
}

impl<T, F: crate::ops::FnOnce(T)> Deref for DropGuard<T, F> {
    type Target = T;
    #[inline]
    fn deref(&self) -> &T {
        &*self.inner
    }
}

impl<T, F: crate::ops::FnOnce(T)> DerefMut for DropGuard<T, F> {
    #[inline]
    fn deref_mut(&mut self) -> &mut T {
        &mut *self.inner
    }
}

impl<T, F: crate::ops::FnOnce(T)> crate::ops::Drop for DropGuard<T, F> {
    #[inline]
    fn drop(&mut self) {
        unsafe {
            let inner = ManuallyDrop::take(&mut self.inner);
            let f = ManuallyDrop::take(&mut self.f);
            f(inner)
        }
    }
}

impl<T: fmt::Debug, F: crate::ops::FnOnce(T)> fmt::Debug for DropGuard<T, F> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, f)
    }
}

macro_rules! uninit_array_refs {
    ($($target:ty)*) => {$(
        impl<T, const N: usize> crate::convert::AsRef<$target> for MaybeUninit<[T; N]> {
            #[inline]
            fn as_ref(&self) -> &$target {
                unsafe { &*(self as *const Self as *const [MaybeUninit<T>; N]) }
            }
        }

        impl<T, const N: usize> crate::convert::AsMut<$target> for MaybeUninit<[T; N]> {
            #[inline]
            fn as_mut(&mut self) -> &mut $target {
                unsafe { &mut *(self as *mut Self as *mut [MaybeUninit<T>; N]) }
            }
        }
    )*};
}

uninit_array_refs! { [MaybeUninit<T>] [MaybeUninit<T>; N] }

impl<T, const N: usize> crate::convert::From<[MaybeUninit<T>; N]> for MaybeUninit<[T; N]> {
    #[inline]
    fn from(array: [MaybeUninit<T>; N]) -> Self {
        unsafe { transmute_copy(&array) }
    }
}

impl<T, const N: usize> crate::convert::From<MaybeUninit<[T; N]>> for [MaybeUninit<T>; N] {
    #[inline]
    fn from(array: MaybeUninit<[T; N]>) -> Self {
        unsafe { transmute_copy(&array) }
    }
}

#[deprecated(since = "1.2.0", note = "use `align_of` instead")]
#[inline]
pub fn min_align_of<T>() -> usize {
    align_of::<T>()
}

#[deprecated(since = "1.2.0", note = "use `align_of_val` instead")]
#[inline]
pub fn min_align_of_val<T: ?Sized>(val: &T) -> usize {
    align_of_val(val)
}
