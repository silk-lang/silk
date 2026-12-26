//! `NonZero<T>`, an integer known not to be zero, and the `NonZeroU8`.. aliases.

use super::{parse_int, IntErrorKind, ParseIntError, TryFromIntError};
use crate::clone::Clone;
use crate::cmp::{Eq, Ord, Ordering, PartialEq, PartialOrd};
use crate::convert::{From, TryFrom};
use crate::fmt;
use crate::hash::{Hash, Hasher};
use crate::marker::{Copy, Sized};
use crate::ops::{
    BitOr, BitOrAssign, Div, DivAssign, Neg, Rem, RemAssign,
};
use crate::option::Option::{self, None, Some};
use crate::result::Result::{self, Err, Ok};
use crate::str::FromStr;

mod private {
    pub trait Sealed {}
}

/// The integer types that `NonZero` accepts.
#[cfg_attr(
    silk_rustc,
    diagnostic::on_unimplemented(
        message = "`{Self}` is not allowed as the type argument of `NonZero`"
    )
)]
pub unsafe trait ZeroablePrimitive: Sized + Copy + private::Sealed {}

/// A value that is known not to equal zero. `Option<NonZero<T>>` has the size of `T`.
#[repr(transparent)]
pub struct NonZero<T: ZeroablePrimitive>(T);

impl<T: ZeroablePrimitive> NonZero<T> {
    /// Creates a non-zero if the given value is not zero.
    #[inline(always)]
    pub const fn new(n: T) -> Option<Self> {
        // Zero is the bit pattern of `None`.
        unsafe { crate::intrinsics::transmute_unchecked::<T, Option<Self>>(n) }
    }

    /// Creates a non-zero without checking whether the value is non-zero.
    #[inline(always)]
    pub const unsafe fn new_unchecked(n: T) -> Self {
        NonZero(n)
    }

    /// Returns the contained value as a primitive type.
    #[inline(always)]
    pub const fn get(self) -> T {
        self.0
    }
}

impl<T: ZeroablePrimitive> Clone for NonZero<T> {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}
impl<T: ZeroablePrimitive> Copy for NonZero<T> {}
#[automatically_derived]
impl<T: ZeroablePrimitive + PartialEq> PartialEq for NonZero<T> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}
impl<T: ZeroablePrimitive + Eq> Eq for NonZero<T> {}
impl<T: ZeroablePrimitive + PartialOrd> PartialOrd for NonZero<T> {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> crate::cmp::CmpOption<Ordering> {
        self.0.partial_cmp(&other.0)
    }
}
impl<T: ZeroablePrimitive + Ord> Ord for NonZero<T> {
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.cmp(&other.0)
    }
}
impl<T: ZeroablePrimitive + Hash> Hash for NonZero<T> {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}

macro_rules! nonzero_fmt {
    ($($tr:ident)*) => {
        $(
            impl<T: ZeroablePrimitive + fmt::$tr> fmt::$tr for NonZero<T> {
                #[inline]
                fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                    fmt::$tr::fmt(&self.0, f)
                }
            }
        )*
    };
}
nonzero_fmt!(Debug Display Binary Octal LowerHex UpperHex LowerExp UpperExp);

impl<T: ZeroablePrimitive + BitOr<Output = T>> BitOr for NonZero<T> {
    type Output = Self;
    #[inline]
    fn bitor(self, rhs: Self) -> Self {
        NonZero(self.0 | rhs.0)
    }
}
impl<T: ZeroablePrimitive + BitOr<Output = T>> BitOr<T> for NonZero<T> {
    type Output = Self;
    #[inline]
    fn bitor(self, rhs: T) -> Self {
        NonZero(self.0 | rhs)
    }
}
impl<T: ZeroablePrimitive> BitOrAssign for NonZero<T>
where
    Self: BitOr<Output = Self>,
{
    #[inline]
    fn bitor_assign(&mut self, rhs: Self) {
        *self = *self | rhs;
    }
}
impl<T: ZeroablePrimitive> BitOrAssign<T> for NonZero<T>
where
    Self: BitOr<T, Output = Self>,
{
    #[inline]
    fn bitor_assign(&mut self, rhs: T) {
        *self = *self | rhs;
    }
}

macro_rules! nonzero_common {
    ($name:ident, $int:ident) => {
        pub type $name = NonZero<$int>;

        impl private::Sealed for $int {}
        unsafe impl ZeroablePrimitive for $int {}

        impl From<NonZero<$int>> for $int {
            #[inline(always)]
            fn from(nz: NonZero<$int>) -> Self {
                nz.0
            }
        }

        impl TryFrom<$int> for NonZero<$int> {
            type Error = TryFromIntError;
            #[inline]
            fn try_from(value: $int) -> Result<Self, TryFromIntError> {
                match Self::new(value) {
                    Some(v) => Ok(v),
                    None => Err(TryFromIntError(IntErrorKind::Zero)),
                }
            }
        }

        impl FromStr for NonZero<$int> {
            type Err = ParseIntError;
            #[inline]
            fn from_str(src: &str) -> Result<Self, ParseIntError> {
                Self::from_str_radix(src, 10)
            }
        }

        impl BitOr<NonZero<$int>> for $int {
            type Output = NonZero<$int>;
            #[inline]
            fn bitor(self, rhs: NonZero<$int>) -> NonZero<$int> {
                NonZero(self | rhs.0)
            }
        }

        impl NonZero<$int> {
            /// The size of this non-zero integer type in bits.
            pub const BITS: u32 = $int::BITS;

            #[inline]
            pub const fn from_str_radix(src: &str, radix: u32) -> Result<Self, ParseIntError> {
                match $int::from_str_radix(src, radix) {
                    Ok(0) => Err(ParseIntError { kind: IntErrorKind::Zero }),
                    Ok(v) => Ok(NonZero(v)),
                    Err(e) => Err(e),
                }
            }

            #[inline(always)]
            pub const fn leading_zeros(self) -> u32 {
                self.0.leading_zeros()
            }
            #[inline(always)]
            pub const fn trailing_zeros(self) -> u32 {
                self.0.trailing_zeros()
            }
            #[inline(always)]
            pub const fn count_ones(self) -> NonZero<u32> {
                NonZero(self.0.count_ones())
            }
            #[inline]
            pub const fn isolate_highest_one(self) -> Self {
                NonZero((1 as $int) << self.highest_one())
            }
            #[inline]
            pub const fn isolate_lowest_one(self) -> Self {
                NonZero(self.0 & self.0.wrapping_neg())
            }
            #[inline(always)]
            pub const fn highest_one(self) -> u32 {
                $int::BITS - 1 - self.0.leading_zeros()
            }
            #[inline(always)]
            pub const fn lowest_one(self) -> u32 {
                self.0.trailing_zeros()
            }

            #[inline]
            pub const fn checked_mul(self, other: Self) -> Option<Self> {
                match self.0.checked_mul(other.0) {
                    Some(v) => Some(NonZero(v)),
                    None => None,
                }
            }
            #[inline]
            pub const fn saturating_mul(self, other: Self) -> Self {
                NonZero(self.0.saturating_mul(other.0))
            }
            #[inline]
            pub const fn checked_pow(self, other: u32) -> Option<Self> {
                match self.0.checked_pow(other) {
                    Some(v) => Some(NonZero(v)),
                    None => None,
                }
            }
            #[inline]
            pub const fn saturating_pow(self, other: u32) -> Self {
                NonZero(self.0.saturating_pow(other))
            }
        }
    };
}

macro_rules! nonzero_unsigned {
    ($($name:ident $int:ident $sint:ident;)*) => {
        $(
            nonzero_common!($name, $int);

            // Division by a non-zero unsigned integer cannot fail.
            impl Div<NonZero<$int>> for $int {
                type Output = $int;
                #[inline]
                fn div(self, other: NonZero<$int>) -> $int {
                    self / other.0
                }
            }
            impl DivAssign<NonZero<$int>> for $int {
                #[inline]
                fn div_assign(&mut self, other: NonZero<$int>) {
                    *self = *self / other.0;
                }
            }
            impl Rem<NonZero<$int>> for $int {
                type Output = $int;
                #[inline]
                fn rem(self, other: NonZero<$int>) -> $int {
                    self % other.0
                }
            }
            impl RemAssign<NonZero<$int>> for $int {
                #[inline]
                fn rem_assign(&mut self, other: NonZero<$int>) {
                    *self = *self % other.0;
                }
            }

            impl NonZero<$int> {
                pub const MIN: Self = NonZero(1);
                pub const MAX: Self = NonZero($int::MAX);

                #[inline]
                pub const fn checked_add(self, other: $int) -> Option<Self> {
                    match self.0.checked_add(other) {
                        Some(v) => Some(NonZero(v)),
                        None => None,
                    }
                }
                #[inline]
                pub const fn saturating_add(self, other: $int) -> Self {
                    NonZero(self.0.saturating_add(other))
                }
                #[inline]
                pub const fn div_ceil(self, rhs: Self) -> Self {
                    NonZero(1 + (self.0 - 1) / rhs.0)
                }
                #[inline]
                pub const fn checked_next_power_of_two(self) -> Option<Self> {
                    match self.0.checked_next_power_of_two() {
                        Some(v) => Some(NonZero(v)),
                        None => None,
                    }
                }
                #[inline]
                pub const fn ilog2(self) -> u32 {
                    self.highest_one()
                }
                #[inline]
                pub const fn ilog10(self) -> u32 {
                    self.0.ilog10()
                }
                #[inline]
                pub const fn midpoint(self, rhs: Self) -> Self {
                    NonZero(self.0.midpoint(rhs.0))
                }
                #[inline]
                pub const fn is_power_of_two(self) -> bool {
                    self.0.is_power_of_two()
                }
                #[inline]
                pub const fn isqrt(self) -> Self {
                    NonZero(self.0.isqrt())
                }
                #[inline(always)]
                pub const fn cast_signed(self) -> NonZero<$sint> {
                    NonZero(self.0 as $sint)
                }
                #[inline(always)]
                pub const fn bit_width(self) -> NonZero<u32> {
                    NonZero($int::BITS - self.0.leading_zeros())
                }
            }
        )*
    };
}

macro_rules! nonzero_signed {
    ($($name:ident $int:ident $uint:ident;)*) => {
        $(
            nonzero_common!($name, $int);

            impl Neg for NonZero<$int> {
                type Output = Self;
                #[inline]
                #[cfg_attr(silk_rustc, rustc_inherit_overflow_checks)]
                fn neg(self) -> Self {
                    NonZero(-self.0)
                }
            }
            impl Neg for &NonZero<$int> {
                type Output = NonZero<$int>;
                #[inline]
                #[cfg_attr(silk_rustc, rustc_inherit_overflow_checks)]
                fn neg(self) -> NonZero<$int> {
                    NonZero(-self.0)
                }
            }

            impl NonZero<$int> {
                pub const MIN: Self = NonZero($int::MIN);
                pub const MAX: Self = NonZero($int::MAX);

                #[cfg_attr(silk_rustc, track_caller)]
                #[inline]
                pub const fn abs(self) -> Self {
                    NonZero(self.0.abs())
                }
                #[inline]
                pub const fn checked_abs(self) -> Option<Self> {
                    match self.0.checked_abs() {
                        Some(v) => Some(NonZero(v)),
                        None => None,
                    }
                }
                #[inline]
                pub const fn overflowing_abs(self) -> (Self, bool) {
                    let r = self.0.overflowing_abs();
                    (NonZero(r.0), r.1)
                }
                #[inline]
                pub const fn saturating_abs(self) -> Self {
                    NonZero(self.0.saturating_abs())
                }
                #[inline]
                pub const fn wrapping_abs(self) -> Self {
                    NonZero(self.0.wrapping_abs())
                }
                #[inline]
                pub const fn unsigned_abs(self) -> NonZero<$uint> {
                    NonZero(self.0.unsigned_abs())
                }
                #[inline]
                pub const fn is_positive(self) -> bool {
                    self.0 > 0
                }
                #[inline]
                pub const fn is_negative(self) -> bool {
                    self.0 < 0
                }
                #[inline]
                pub const fn checked_neg(self) -> Option<Self> {
                    match self.0.checked_neg() {
                        Some(v) => Some(NonZero(v)),
                        None => None,
                    }
                }
                #[inline]
                pub const fn overflowing_neg(self) -> (Self, bool) {
                    let r = self.0.overflowing_neg();
                    (NonZero(r.0), r.1)
                }
                #[inline]
                pub const fn saturating_neg(self) -> Self {
                    NonZero(self.0.saturating_neg())
                }
                #[inline]
                pub const fn wrapping_neg(self) -> Self {
                    NonZero(self.0.wrapping_neg())
                }
                #[inline(always)]
                pub const fn cast_unsigned(self) -> NonZero<$uint> {
                    NonZero(self.0 as $uint)
                }
            }
        )*
    };
}

nonzero_unsigned! {
    NonZeroU8 u8 i8;
    NonZeroU16 u16 i16;
    NonZeroU32 u32 i32;
    NonZeroU64 u64 i64;
    NonZeroU128 u128 i128;
    NonZeroUsize usize isize;
}
nonzero_signed! {
    NonZeroI8 i8 u8;
    NonZeroI16 i16 u16;
    NonZeroI32 i32 u32;
    NonZeroI64 i64 u64;
    NonZeroI128 i128 u128;
    NonZeroIsize isize usize;
}

impl private::Sealed for char {}
unsafe impl ZeroablePrimitive for char {}

macro_rules! nonzero_from {
    ($($src:ident => $($dst:ident)*;)*) => {
        $($(
            impl From<NonZero<$src>> for NonZero<$dst> {
                #[inline]
                fn from(small: NonZero<$src>) -> Self {
                    NonZero(small.0 as $dst)
                }
            }
        )*)*
    };
}
nonzero_from! {
    u8 => u16 u32 u64 u128 usize i16 i32 i64 i128 isize;
    u16 => u32 u64 u128 usize i32 i64 i128;
    u32 => u64 u128 i64 i128;
    u64 => u128 i128;
    i8 => i16 i32 i64 i128 isize;
    i16 => i32 i64 i128 isize;
    i32 => i64 i128;
    i64 => i128;
}

macro_rules! nonzero_try_from {
    ($($src:ident => $($dst:ident)*;)*) => {
        $($(
            impl TryFrom<NonZero<$src>> for NonZero<$dst> {
                type Error = TryFromIntError;
                #[inline]
                fn try_from(value: NonZero<$src>) -> Result<Self, TryFromIntError> {
                    match <$dst as TryFrom<$src>>::try_from(value.0) {
                        Ok(v) => Ok(NonZero(v)),
                        Err(e) => Err(e),
                    }
                }
            }
        )*)*
    };
}
nonzero_try_from! {
    u8 => i8;
    u16 => u8 i8 i16 isize;
    u32 => u8 u16 usize i8 i16 i32 isize;
    u64 => u8 u16 u32 usize i8 i16 i32 i64 isize;
    u128 => u8 u16 u32 u64 usize i8 i16 i32 i64 i128 isize;
    usize => u8 u16 u32 u64 u128 i8 i16 i32 i64 i128 isize;
    i8 => u8 u16 u32 u64 u128 usize;
    i16 => u8 u16 u32 u64 u128 usize i8;
    i32 => u8 u16 u32 u64 u128 usize i8 i16 isize;
    i64 => u8 u16 u32 u64 u128 usize i8 i16 i32 isize;
    i128 => u8 u16 u32 u64 u128 usize i8 i16 i32 i64 isize;
    isize => u8 u16 u32 u64 u128 usize i8 i16 i32 i64 i128;
}
