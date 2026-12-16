//! The `Default` trait for giving a type a useful default value.

#[cfg(vel_rustc)]
mod imp {
    use crate::marker::Sized;

    /// A trait for giving a type a useful default value.
    #[lang = "default"]
    pub trait Default: Sized {
        /// Returns the "default value" for a type.
        fn default() -> Self;
    }

    impl Default for () {
        #[inline]
        fn default() {}
    }
}

#[cfg(vel_rustc)]
pub use imp::Default;

#[cfg(not(vel_rustc))]
pub use ::core::default::Default;
