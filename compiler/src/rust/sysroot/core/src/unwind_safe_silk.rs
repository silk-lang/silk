//! Auto-trait `UnwindSafe` and `RefUnwindSafe` definitions for `silk_rustc`.

pub auto trait UnwindSafe {}
pub auto trait RefUnwindSafe {}

impl<T: ?Sized> !UnwindSafe for &mut T {}
impl<T: ?Sized> !RefUnwindSafe for crate::cell::UnsafeCell<T> {}
impl<T: RefUnwindSafe + ?Sized> UnwindSafe for &T {}
impl<T: RefUnwindSafe + ?Sized> RefUnwindSafe for &T {}
impl<T: ?Sized> UnwindSafe for *const T {}
impl<T: ?Sized> UnwindSafe for *mut T {}
impl<T: ?Sized> RefUnwindSafe for *const T {}
impl<T: ?Sized> RefUnwindSafe for *mut T {}

// As in rustc's core, atomics are shared across an unwind without breaking their invariants.
impl RefUnwindSafe for crate::sync::atomic::AtomicBool {}
impl<T> RefUnwindSafe for crate::sync::atomic::AtomicPtr<T> {}
impl RefUnwindSafe for crate::sync::atomic::AtomicI8 {}
impl RefUnwindSafe for crate::sync::atomic::AtomicU8 {}
impl RefUnwindSafe for crate::sync::atomic::AtomicI16 {}
impl RefUnwindSafe for crate::sync::atomic::AtomicU16 {}
impl RefUnwindSafe for crate::sync::atomic::AtomicI32 {}
impl RefUnwindSafe for crate::sync::atomic::AtomicU32 {}
#[cfg(target_has_atomic = "64")]
impl RefUnwindSafe for crate::sync::atomic::AtomicI64 {}
#[cfg(target_has_atomic = "64")]
impl RefUnwindSafe for crate::sync::atomic::AtomicU64 {}
impl RefUnwindSafe for crate::sync::atomic::AtomicIsize {}
impl RefUnwindSafe for crate::sync::atomic::AtomicUsize {}
