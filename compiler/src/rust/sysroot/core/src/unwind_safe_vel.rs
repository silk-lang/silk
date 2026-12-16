//! Auto-trait `UnwindSafe` and `RefUnwindSafe` definitions for `vel_rustc`.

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
