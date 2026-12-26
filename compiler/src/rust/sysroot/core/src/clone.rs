//! The `Clone` trait for types that cannot be implicitly copied.

#[cfg(silk_rustc)]
mod imp {
    use crate::marker::Sized;

    /// A common trait for the ability to explicitly duplicate an object.
    #[lang = "clone"]
    pub trait Clone: Sized {
        /// Returns a duplicate of the value.
        fn clone(&self) -> Self;

        /// Performs copy-assignment from `source`.
        #[inline]
        fn clone_from(&mut self, source: &Self) {
            *self = source.clone();
        }
    }

    impl Clone for () {
        #[inline]
        fn clone(&self) {}
    }
}

#[cfg(silk_rustc)]
pub use imp::Clone;

#[cfg(not(silk_rustc))]
pub use ::core::clone::Clone;

/// Copies a value that need not be `Sized` to memory that holds none yet.
pub unsafe trait CloneToUninit {
    /// Writes a copy of `self` to `dest`, which has the size and alignment for it.
    unsafe fn clone_to_uninit(&self, dest: *mut u8);
}

unsafe impl<T: Clone> CloneToUninit for T {
    #[inline]
    unsafe fn clone_to_uninit(&self, dest: *mut u8) {
        crate::ptr::write(dest as *mut T, self.clone())
    }
}

unsafe impl<T: Clone> CloneToUninit for [T] {
    unsafe fn clone_to_uninit(&self, dest: *mut u8) {
        let dest = dest as *mut T;
        let mut i = 0;
        while i < self.len() {
            crate::ptr::write(dest.add(i), self[i].clone());
            i += 1;
        }
    }
}

unsafe impl CloneToUninit for str {
    #[inline]
    unsafe fn clone_to_uninit(&self, dest: *mut u8) {
        crate::ptr::copy_nonoverlapping(self.as_ptr(), dest, self.len())
    }
}

unsafe impl CloneToUninit for crate::ffi::CStr {
    #[inline]
    unsafe fn clone_to_uninit(&self, dest: *mut u8) {
        self.to_bytes_with_nul().clone_to_uninit(dest)
    }
}
