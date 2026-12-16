//! The `Clone` trait for types that cannot be implicitly copied.

#[cfg(vel_rustc)]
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

#[cfg(vel_rustc)]
pub use imp::Clone;

#[cfg(not(vel_rustc))]
pub use ::core::clone::Clone;
