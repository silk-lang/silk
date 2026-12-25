//! Numeric types, `NonZero*`, `Wrapping<T>`, `Saturating<T>`, and parsing/error types.

#[doc(hidden)]
pub mod niche_types;
mod nonzero;
pub mod parse_float;
pub mod parse_int;

pub use nonzero::{
    NonZero, NonZeroI128, NonZeroI16, NonZeroI32, NonZeroI64, NonZeroI8, NonZeroIsize, NonZeroU128,
    NonZeroU16, NonZeroU32, NonZeroU64, NonZeroU8, NonZeroUsize, ZeroablePrimitive,
};
pub use parse_float::ParseFloatError;
pub use parse_int::{IntErrorKind, ParseIntError};

use crate::clone::Clone;
use crate::cmp::{Eq, Ord, Ordering, PartialEq, PartialOrd};
use crate::convert::{From, TryFrom};
use crate::default::Default;
use crate::fmt;
use crate::hash::{Hash, Hasher};
use crate::marker::Copy;
use crate::ops::{
    Add, AddAssign, BitAnd, BitAndAssign, BitOr, BitOrAssign, BitXor, BitXorAssign, Div,
    DivAssign, Mul, MulAssign, Neg, Not, Rem, RemAssign, Shl, ShlAssign, Shr, ShrAssign, Sub,
    SubAssign,
};
use crate::option::Option::{self, None, Some};
use crate::result::Result::{self, Err, Ok};
use crate::str::FromStr;

#[inline(always)]
pub(crate) const fn checked_add_usize(a: usize, b: usize) -> Option<usize> {
    if a > usize::MAX - b {
        None
    } else {
        Some(a + b)
    }
}

#[inline(always)]
pub(crate) const fn checked_mul_usize(a: usize, b: usize) -> Option<usize> {
    if b != 0 && a > usize::MAX / b {
        None
    } else {
        Some(a * b)
    }
}

/// A classification of floating point numbers.
pub enum FpCategory {
    Nan,
    Infinite,
    Zero,
    Subnormal,
    Normal,
}

impl Clone for FpCategory {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}
impl Copy for FpCategory {}
#[automatically_derived]
impl PartialEq for FpCategory {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        (*self as u8) == (*other as u8)
    }
}
impl Eq for FpCategory {}
impl fmt::Debug for FpCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            FpCategory::Nan => f.write_str("Nan"),
            FpCategory::Infinite => f.write_str("Infinite"),
            FpCategory::Zero => f.write_str("Zero"),
            FpCategory::Subnormal => f.write_str("Subnormal"),
            FpCategory::Normal => f.write_str("Normal"),
        }
    }
}

/// The error type returned when a checked integral type conversion fails.
pub struct TryFromIntError(pub(crate) IntErrorKind);

impl Clone for TryFromIntError {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}
impl Copy for TryFromIntError {}
#[automatically_derived]
impl PartialEq for TryFromIntError {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}
impl Eq for TryFromIntError {}
impl fmt::Debug for TryFromIntError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("TryFromIntError").field(&self.0).finish()
    }
}
impl fmt::Display for TryFromIntError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.0 {
            IntErrorKind::Empty => "cannot parse integer from empty string",
            IntErrorKind::InvalidDigit => "invalid digit found in string",
            IntErrorKind::PosOverflow => "number too large to fit in target type",
            IntErrorKind::NegOverflow => "number too small to fit in target type",
            IntErrorKind::Zero => "number would be zero for non-zero type",
        })
    }
}
impl crate::error::Error for TryFromIntError {}

// --- Wrapping<T> & Saturating<T> ---

macro_rules! wrapper_fmt {
    ($w:ident) => {
        wrapper_fmt! { $w Binary Octal LowerHex UpperHex }
    };
    ($w:ident $($tr:ident)+) => {
        $(
            impl<T: fmt::$tr> fmt::$tr for $w<T> {
                fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                    fmt::$tr::fmt(&self.0, f)
                }
            }
        )+
    };
}

/// Provides intentionally-wrapped arithmetic on `T`.
#[repr(transparent)]
pub struct Wrapping<T>(pub T);

impl<T: Clone> Clone for Wrapping<T> {
    #[inline]
    fn clone(&self) -> Self {
        Wrapping(self.0.clone())
    }
}
impl<T: Copy> Copy for Wrapping<T> {}
impl<T: Default> Default for Wrapping<T> {
    #[inline]
    fn default() -> Self {
        Wrapping(T::default())
    }
}
#[automatically_derived]
impl<T: PartialEq> PartialEq for Wrapping<T> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}
impl<T: Eq> Eq for Wrapping<T> {}
impl<T: PartialOrd> PartialOrd for Wrapping<T> {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> crate::cmp::CmpOption<Ordering> {
        self.0.partial_cmp(&other.0)
    }
}
impl<T: Ord> Ord for Wrapping<T> {
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.cmp(&other.0)
    }
}
impl<T: Hash> Hash for Wrapping<T> {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}
impl<T: fmt::Debug> fmt::Debug for Wrapping<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.0, f)
    }
}
impl<T: fmt::Display> fmt::Display for Wrapping<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}
wrapper_fmt!(Wrapping);

/// Provides intentionally-saturating arithmetic on `T`.
#[repr(transparent)]
pub struct Saturating<T>(pub T);

impl<T: Clone> Clone for Saturating<T> {
    #[inline]
    fn clone(&self) -> Self {
        Saturating(self.0.clone())
    }
}
impl<T: Copy> Copy for Saturating<T> {}
impl<T: Default> Default for Saturating<T> {
    #[inline]
    fn default() -> Self {
        Saturating(T::default())
    }
}
#[automatically_derived]
impl<T: PartialEq> PartialEq for Saturating<T> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}
impl<T: Eq> Eq for Saturating<T> {}
impl<T: PartialOrd> PartialOrd for Saturating<T> {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> crate::cmp::CmpOption<Ordering> {
        self.0.partial_cmp(&other.0)
    }
}
impl<T: Ord> Ord for Saturating<T> {
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.cmp(&other.0)
    }
}
impl<T: Hash> Hash for Saturating<T> {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}
impl<T: fmt::Debug> fmt::Debug for Saturating<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.0, f)
    }
}
impl<T: fmt::Display> fmt::Display for Saturating<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}
wrapper_fmt!(Saturating);

macro_rules! wrapper_ops {
    ($w:ident $t:ident: $($tr:ident $m:ident $tra:ident $ma:ident |$a:ident, $b:ident| $e:expr;)*) => {
        $(
            impl $tr for $w<$t> {
                type Output = Self;
                #[inline]
                fn $m(self, rhs: Self) -> Self {
                    let ($a, $b) = (self.0, rhs.0);
                    $w($e)
                }
            }
            impl $tr<&$w<$t>> for $w<$t> {
                type Output = $w<$t>;
                #[inline]
                fn $m(self, rhs: &$w<$t>) -> $w<$t> {
                    $tr::$m(self, *rhs)
                }
            }
            impl $tr<$w<$t>> for &$w<$t> {
                type Output = $w<$t>;
                #[inline]
                fn $m(self, rhs: $w<$t>) -> $w<$t> {
                    $tr::$m(*self, rhs)
                }
            }
            impl $tr<&$w<$t>> for &$w<$t> {
                type Output = $w<$t>;
                #[inline]
                fn $m(self, rhs: &$w<$t>) -> $w<$t> {
                    $tr::$m(*self, *rhs)
                }
            }
            impl $tra for $w<$t> {
                #[inline]
                fn $ma(&mut self, rhs: Self) {
                    *self = $tr::$m(*self, rhs);
                }
            }
            impl $tra<&$w<$t>> for $w<$t> {
                #[inline]
                fn $ma(&mut self, rhs: &$w<$t>) {
                    *self = $tr::$m(*self, *rhs);
                }
            }
            impl $tra<$t> for $w<$t> {
                #[inline]
                fn $ma(&mut self, rhs: $t) {
                    *self = $tr::$m(*self, $w(rhs));
                }
            }
            impl $tra<&$t> for $w<$t> {
                #[inline]
                fn $ma(&mut self, rhs: &$t) {
                    *self = $tr::$m(*self, $w(*rhs));
                }
            }
        )*
    };
}

macro_rules! wrapper_common {
    ($w:ident: $($t:ident)*) => {
        $(
            wrapper_ops! { $w $t:
                BitAnd bitand BitAndAssign bitand_assign |a, b| a & b;
                BitOr bitor BitOrAssign bitor_assign |a, b| a | b;
                BitXor bitxor BitXorAssign bitxor_assign |a, b| a ^ b;
            }
            impl Not for $w<$t> {
                type Output = Self;
                #[inline]
                fn not(self) -> Self { $w(!self.0) }
            }
            impl Not for &$w<$t> {
                type Output = $w<$t>;
                #[inline]
                fn not(self) -> $w<$t> { $w(!self.0) }
            }
        )*
    };
}
wrapper_common!(Wrapping: u8 u16 u32 u64 u128 usize i8 i16 i32 i64 i128 isize);
wrapper_common!(Saturating: u8 u16 u32 u64 u128 usize i8 i16 i32 i64 i128 isize);

macro_rules! wrapping_ops {
    ($($t:ident)*) => {
        $(
            wrapper_ops! { Wrapping $t:
                Add add AddAssign add_assign |a, b| a.wrapping_add(b);
                Sub sub SubAssign sub_assign |a, b| a.wrapping_sub(b);
                Mul mul MulAssign mul_assign |a, b| a.wrapping_mul(b);
                Div div DivAssign div_assign |a, b| a.wrapping_div(b);
                Rem rem RemAssign rem_assign |a, b| a.wrapping_rem(b);
            }
            impl Neg for Wrapping<$t> {
                type Output = Self;
                #[inline]
                fn neg(self) -> Self { Wrapping(self.0.wrapping_neg()) }
            }
            impl Neg for &Wrapping<$t> {
                type Output = Wrapping<$t>;
                #[inline]
                fn neg(self) -> Wrapping<$t> { Wrapping(self.0.wrapping_neg()) }
            }
            impl Shl<usize> for Wrapping<$t> {
                type Output = Self;
                #[inline]
                fn shl(self, rhs: usize) -> Self { Wrapping(self.0.wrapping_shl(rhs as u32)) }
            }
            impl Shr<usize> for Wrapping<$t> {
                type Output = Self;
                #[inline]
                fn shr(self, rhs: usize) -> Self { Wrapping(self.0.wrapping_shr(rhs as u32)) }
            }
            impl ShlAssign<usize> for Wrapping<$t> {
                #[inline]
                fn shl_assign(&mut self, rhs: usize) { *self = *self << rhs; }
            }
            impl ShrAssign<usize> for Wrapping<$t> {
                #[inline]
                fn shr_assign(&mut self, rhs: usize) { *self = *self >> rhs; }
            }
            // The other inherent methods of `Wrapping` are unstable.
            impl Wrapping<$t> {
                #[inline]
                pub const fn reverse_bits(self) -> Self { Wrapping(self.0.reverse_bits()) }
            }
        )*
    };
}
wrapping_ops!(u8 u16 u32 u64 u128 usize i8 i16 i32 i64 i128 isize);

macro_rules! saturating_ops {
    ($($t:ident)*) => {
        $(
            wrapper_ops! { Saturating $t:
                Add add AddAssign add_assign |a, b| a.saturating_add(b);
                Sub sub SubAssign sub_assign |a, b| a.saturating_sub(b);
                Mul mul MulAssign mul_assign |a, b| a.saturating_mul(b);
                Div div DivAssign div_assign |a, b| a.saturating_div(b);
                Rem rem RemAssign rem_assign |a, b| a % b;
            }
            impl Saturating<$t> {
                pub const MIN: Self = Saturating($t::MIN);
                pub const MAX: Self = Saturating($t::MAX);
                pub const BITS: u32 = $t::BITS;

                #[inline]
                pub const fn count_ones(self) -> u32 { self.0.count_ones() }
                #[inline]
                pub const fn count_zeros(self) -> u32 { self.0.count_zeros() }
                #[inline]
                pub const fn leading_zeros(self) -> u32 { self.0.leading_zeros() }
                #[inline]
                pub const fn trailing_zeros(self) -> u32 { self.0.trailing_zeros() }
                #[inline]
                pub const fn rotate_left(self, n: u32) -> Self { Saturating(self.0.rotate_left(n)) }
                #[inline]
                pub const fn rotate_right(self, n: u32) -> Self { Saturating(self.0.rotate_right(n)) }
                #[inline]
                pub const fn swap_bytes(self) -> Self { Saturating(self.0.swap_bytes()) }
                #[inline]
                pub const fn reverse_bits(self) -> Self { Saturating(self.0.reverse_bits()) }
                #[inline]
                pub const fn from_be(x: Self) -> Self { Saturating($t::from_be(x.0)) }
                #[inline]
                pub const fn from_le(x: Self) -> Self { Saturating($t::from_le(x.0)) }
                #[inline]
                pub const fn to_be(self) -> Self { Saturating(self.0.to_be()) }
                #[inline]
                pub const fn to_le(self) -> Self { Saturating(self.0.to_le()) }
                #[inline]
                pub const fn pow(self, exp: u32) -> Self { Saturating(self.0.saturating_pow(exp)) }
            }
        )*
    };
}
saturating_ops!(u8 u16 u32 u64 u128 usize i8 i16 i32 i64 i128 isize);

macro_rules! saturating_signed {
    ($($t:ident)*) => {
        $(
            impl Saturating<$t> {
                #[inline]
                pub const fn abs(self) -> Self { Saturating(self.0.saturating_abs()) }
                #[inline]
                pub const fn signum(self) -> Self { Saturating(self.0.signum()) }
                #[inline]
                pub const fn is_positive(self) -> bool { self.0 > 0 }
                #[inline]
                pub const fn is_negative(self) -> bool { self.0 < 0 }
            }
            impl Neg for Saturating<$t> {
                type Output = Self;
                #[inline]
                fn neg(self) -> Self { Saturating(self.0.saturating_neg()) }
            }
            impl Neg for &Saturating<$t> {
                type Output = Saturating<$t>;
                #[inline]
                fn neg(self) -> Saturating<$t> { Saturating(self.0.saturating_neg()) }
            }
        )*
    };
}
saturating_signed!(i8 i16 i32 i64 i128 isize);

macro_rules! saturating_unsigned {
    ($($t:ident)*) => {
        $(
            impl Saturating<$t> {
                #[inline]
                pub const fn is_power_of_two(self) -> bool { self.0.is_power_of_two() }
            }
        )*
    };
}
saturating_unsigned!(u8 u16 u32 u64 u128 usize);

// Every pair of integer types that has no lossless `From`.
macro_rules! impl_try_from_int {
    ($($src:ident: $($dst:ident)*;)*) => {
        $($(
            impl crate::convert::TryFrom<$src> for $dst {
                type Error = TryFromIntError;
                #[inline]
                fn try_from(value: $src) -> Result<Self, TryFromIntError> {
                    let v = value as $dst;
                    // A lossless cast keeps the value and its sign.
                    #[allow(unused_comparisons)]
                    if v as $src == value && (v < 0) == (value < 0) {
                        Ok(v)
                    } else if value > 0 {
                        Err(TryFromIntError(IntErrorKind::PosOverflow))
                    } else {
                        Err(TryFromIntError(IntErrorKind::NegOverflow))
                    }
                }
            }
        )*)*
    };
}

impl_try_from_int! {
    u8: i8;
    u16: u8 i8 i16 isize;
    u32: u8 u16 usize i8 i16 i32 isize;
    u64: u8 u16 u32 usize i8 i16 i32 i64 isize;
    u128: u8 u16 u32 u64 usize i8 i16 i32 i64 i128 isize;
    usize: u8 u16 u32 u64 u128 i8 i16 i32 i64 i128 isize;
    i8: u8 u16 u32 u64 u128 usize;
    i16: u8 u16 u32 u64 u128 usize i8;
    i32: u8 u16 u32 u64 u128 usize i8 i16 isize;
    i64: u8 u16 u32 u64 u128 usize i8 i16 i32 isize;
    i128: u8 u16 u32 u64 u128 usize i8 i16 i32 i64 isize;
    isize: u8 u16 u32 u64 u128 usize i8 i16 i32 i64 i128;
}

macro_rules! impl_from_prim_cast {
    ($(($src:ty, $dst:ty)),* $(,)?) => {
        $(
            impl crate::convert::From<$src> for $dst {
                #[inline]
                fn from(value: $src) -> Self {
                    value as $dst
                }
            }
        )*
    };
}

macro_rules! impl_from_prim_via {
    ($(($src:ty, $via:ty, $dst:ty)),* $(,)?) => {
        $(
            impl crate::convert::From<$src> for $dst {
                #[inline]
                fn from(value: $src) -> Self {
                    (value as $via) as $dst
                }
            }
        )*
    };
}

impl_from_prim_cast!(
    (u8, u16), (u8, u32), (u8, u64), (u8, u128), (u8, usize),
    (u8, i16), (u8, i32), (u8, i64), (u8, i128), (u8, isize),
    (u8, f32), (u8, f64), (u8, char),
    (u16, u32), (u16, u64), (u16, u128), (u16, usize),
    (u16, i32), (u16, i64), (u16, i128),
    (u16, f32), (u16, f64),
    (u32, u64), (u32, u128), (u32, i64), (u32, i128), (u32, f64),
    (u64, u128), (u64, i128),
    (i8, i16), (i8, i32), (i8, i64), (i8, i128), (i8, isize),
    (i8, f32), (i8, f64),
    (i16, i32), (i16, i64), (i16, i128), (i16, isize),
    (i16, f32), (i16, f64),
    (i32, i64), (i32, i128), (i32, f64),
    (i64, i128),
    (f32, f64),
    (bool, u8), (bool, u16), (bool, u32), (bool, u64), (bool, u128), (bool, usize),
    (bool, i8), (bool, i16), (bool, i32), (bool, i64), (bool, i128), (bool, isize),
    (char, u32),
);

impl_from_prim_via!(
    (bool, u8, f32),
    (bool, u8, f64),
    (char, u32, u64),
    (char, u32, u128),
);

impl crate::convert::From<crate::convert::Infallible> for TryFromIntError {
    fn from(never: crate::convert::Infallible) -> Self {
        match never {}
    }
}

macro_rules! bool_from_int {
    ($($int:ty)*) => {$(
        impl crate::convert::TryFrom<$int> for bool {
            type Error = TryFromIntError;
            #[inline]
            fn try_from(i: $int) -> Result<bool, TryFromIntError> {
                match i {
                    0 => Ok(false),
                    1 => Ok(true),
                    _ if <$int>::MIN == 0 || i > 0 => Err(TryFromIntError(IntErrorKind::PosOverflow)),
                    _ => Err(TryFromIntError(IntErrorKind::NegOverflow)),
                }
            }
        }
    )*};
}

bool_from_int! { u8 u16 u32 u64 u128 usize i8 i16 i32 i64 i128 isize }
