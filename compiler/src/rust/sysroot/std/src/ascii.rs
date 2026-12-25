//! Operations on ASCII text.

pub use core::ascii::{escape_default, EscapeDefault};

use crate::string::String;
use crate::vec::Vec;

/// The ASCII operations as a trait, from before the types had them as methods.
#[deprecated(since = "1.26.0", note = "use inherent methods instead")]
pub trait AsciiExt {
    type Owned;

    fn is_ascii(&self) -> bool;
    fn to_ascii_uppercase(&self) -> Self::Owned;
    fn to_ascii_lowercase(&self) -> Self::Owned;
    fn eq_ignore_ascii_case(&self, other: &Self) -> bool;
    fn make_ascii_uppercase(&mut self);
    fn make_ascii_lowercase(&mut self);
}

macro_rules! ascii_ext {
    ($($text:ty => $owned:ty;)*) => {$(
        #[allow(deprecated)]
        impl AsciiExt for $text {
            type Owned = $owned;

            // The type's own methods come before those of the trait.
            #[inline]
            fn is_ascii(&self) -> bool {
                self.is_ascii()
            }

            #[inline]
            fn to_ascii_uppercase(&self) -> $owned {
                self.to_ascii_uppercase()
            }

            #[inline]
            fn to_ascii_lowercase(&self) -> $owned {
                self.to_ascii_lowercase()
            }

            #[inline]
            fn eq_ignore_ascii_case(&self, other: &Self) -> bool {
                self.eq_ignore_ascii_case(other)
            }

            #[inline]
            fn make_ascii_uppercase(&mut self) {
                self.make_ascii_uppercase()
            }

            #[inline]
            fn make_ascii_lowercase(&mut self) {
                self.make_ascii_lowercase()
            }
        }
    )*};
}

ascii_ext! {
    u8 => u8;
    char => char;
    [u8] => Vec<u8>;
    str => String;
}
