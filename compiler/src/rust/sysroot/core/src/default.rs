//! The `Default` trait for giving a type a useful default value.

#[cfg(silk_rustc)]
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

    macro_rules! tuple_default {
        ($($T:ident)+) => {
            impl<$($T: Default),+> Default for ($($T,)+) {
                #[inline]
                fn default() -> ($($T,)+) {
                    ($($T::default(),)+)
                }
            }
        };
    }

    tuple_default!(A);
    tuple_default!(A B);
    tuple_default!(A B C);
    tuple_default!(A B C D);
    tuple_default!(A B C D E);
    tuple_default!(A B C D E F);
    tuple_default!(A B C D E F G);
    tuple_default!(A B C D E F G H);
    tuple_default!(A B C D E F G H I);
    tuple_default!(A B C D E F G H I J);
    tuple_default!(A B C D E F G H I J K);
    tuple_default!(A B C D E F G H I J K L);
}

#[cfg(silk_rustc)]
pub use imp::Default;

#[cfg(not(silk_rustc))]
pub use ::core::default::Default;
