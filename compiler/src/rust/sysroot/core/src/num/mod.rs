//! Numeric types, `NonZero*`, `Wrapping<T>`, `Saturating<T>`, and parsing/error types.

#[doc(hidden)]
pub mod niche_types;
pub mod parse_float;
pub mod parse_int;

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

// --- NonZero* Types ---

macro_rules! nonzero_int {
    ($name:ident, $int:ty, $prim_bits:expr, $signed:expr) => {
        #[repr(transparent)]
        pub struct $name($int);

        impl Clone for $name {
            #[inline]
            fn clone(&self) -> Self {
                *self
            }
        }
        impl Copy for $name {}
        impl PartialEq for $name {
            #[inline]
            fn eq(&self, other: &Self) -> bool {
                self.0 == other.0
            }
        }
        impl Eq for $name {}
        impl PartialOrd for $name {
            #[inline]
            fn partial_cmp(&self, other: &Self) -> crate::cmp::CmpOption<Ordering> {
                crate::cmp::to_cmp_opt(Some(self.cmp(other)))
            }
        }
        impl Ord for $name {
            #[inline]
            fn cmp(&self, other: &Self) -> Ordering {
                if self.0 < other.0 {
                    Ordering::Less
                } else if self.0 > other.0 {
                    Ordering::Greater
                } else {
                    Ordering::Equal
                }
            }
        }
        impl Hash for $name {
            #[inline]
            fn hash<H: Hasher>(&self, state: &mut H) {
                self.0.hash(state);
            }
        }
        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Debug::fmt(&self.0, f)
            }
        }
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Display::fmt(&self.0, f)
            }
        }
        impl fmt::Binary for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Binary::fmt(&self.0, f)
            }
        }
        impl fmt::Octal for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Octal::fmt(&self.0, f)
            }
        }
        impl fmt::LowerHex for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::LowerHex::fmt(&self.0, f)
            }
        }
        impl fmt::UpperHex for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::UpperHex::fmt(&self.0, f)
            }
        }

        impl From<$name> for $int {
            #[inline(always)]
            fn from(nz: $name) -> Self {
                nz.0
            }
        }

        impl TryFrom<$int> for $name {
            type Error = TryFromIntError;
            #[inline]
            fn try_from(value: $int) -> Result<Self, TryFromIntError> {
                match Self::new(value) {
                    Some(v) => Ok(v),
                    None => Err(TryFromIntError(IntErrorKind::Zero)),
                }
            }
        }

        impl FromStr for $name {
            type Err = ParseIntError;
            fn from_str(src: &str) -> Result<Self, ParseIntError> {
                let parsed: $int = if $signed {
                    match parse_int::parse_signed_i128(
                        src,
                        10,
                        (0u128.wrapping_sub(<$int>::MIN as i128 as u128)),
                        <$int>::MAX as u128,
                    ) {
                        Ok(v) => v as $int,
                        Err(e) => return Err(e),
                    }
                } else {
                    match parse_int::parse_unsigned_u128(src, 10, <$int>::MAX as u128) {
                        Ok(v) => v as $int,
                        Err(e) => return Err(e),
                    }
                };
                match Self::new(parsed) {
                    Some(nz) => Ok(nz),
                    None => Err(ParseIntError {
                        kind: IntErrorKind::Zero,
                    }),
                }
            }
        }

        impl BitOr<$int> for $name {
            type Output = $name;
            #[inline]
            fn bitor(self, rhs: $int) -> Self {
                unsafe { Self::new_unchecked(self.0 | rhs) }
            }
        }
        impl BitOr<$name> for $int {
            type Output = $name;
            #[inline]
            fn bitor(self, rhs: $name) -> $name {
                unsafe { $name::new_unchecked(self | rhs.0) }
            }
        }
        impl BitOr for $name {
            type Output = $name;
            #[inline]
            fn bitor(self, rhs: $name) -> $name {
                unsafe { Self::new_unchecked(self.0 | rhs.0) }
            }
        }

        impl $name {
            pub const MIN: Self = unsafe {
                Self::new_unchecked(if $signed { <$int>::MIN } else { 1 })
            };
            pub const MAX: Self = unsafe { Self::new_unchecked(<$int>::MAX) };

            #[inline(always)]
            pub const unsafe fn new_unchecked(n: $int) -> Self {
                $name(n)
            }

            #[inline(always)]
            pub const fn new(n: $int) -> Option<Self> {
                if n != 0 {
                    Some(unsafe { Self::new_unchecked(n) })
                } else {
                    None
                }
            }

            #[inline(always)]
            pub const fn get(self) -> $int {
                self.0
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
            pub const fn count_ones(self) -> u32 {
                self.0.count_ones()
            }

            #[inline]
            #[allow(unused_comparisons)]
            pub const fn checked_add(self, other: $int) -> Option<Self> {
                let res = self.0.wrapping_add(other);
                if $signed {
                    let overflow = ((other > 0 && res < self.0) || (other < 0 && res > self.0));
                    if overflow || res == 0 {
                        None
                    } else {
                        Some(unsafe { Self::new_unchecked(res) })
                    }
                } else if res < self.0 || res == 0 {
                    None
                } else {
                    Some(unsafe { Self::new_unchecked(res) })
                }
            }

            #[inline]
            #[allow(unused_comparisons)]
            pub const fn saturating_add(self, other: $int) -> Self {
                let res = self.0.saturating_add(other);
                if res == 0 {
                    if $signed {
                        if other >= 0 {
                            unsafe { Self::new_unchecked(1) }
                        } else {
                            unsafe { Self::new_unchecked((0 as $int).wrapping_sub(1)) }
                        }
                    } else {
                        Self::MAX
                    }
                } else {
                    unsafe { Self::new_unchecked(res) }
                }
            }

            #[inline]
            pub const fn checked_mul(self, other: Self) -> Option<Self> {
                let neg_one = (0 as $int).wrapping_sub(1);
                if $signed && self.0 == <$int>::MIN && other.0 == neg_one {
                    return None;
                }
                if $signed && other.0 == <$int>::MIN && self.0 == neg_one {
                    return None;
                }
                let prod = self.0.wrapping_mul(other.0);
                if prod == 0 || prod / other.0 != self.0 {
                    None
                } else {
                    Some(unsafe { Self::new_unchecked(prod) })
                }
            }
        }
    };
}

nonzero_int!(NonZeroU8, u8, 8, false);
nonzero_int!(NonZeroU16, u16, 16, false);
nonzero_int!(NonZeroU32, u32, 32, false);
nonzero_int!(NonZeroU64, u64, 64, false);
nonzero_int!(NonZeroU128, u128, 128, false);
nonzero_int!(NonZeroUsize, usize, 64, false);

nonzero_int!(NonZeroI8, i8, 8, true);
nonzero_int!(NonZeroI16, i16, 16, true);
nonzero_int!(NonZeroI32, i32, 32, true);
nonzero_int!(NonZeroI64, i64, 64, true);
nonzero_int!(NonZeroI128, i128, 128, true);
nonzero_int!(NonZeroIsize, isize, 64, true);

impl NonZeroU8 {
    #[inline]
    pub const fn is_power_of_two(self) -> bool {
        self.0.is_power_of_two()
    }
}
impl NonZeroU16 {
    #[inline]
    pub const fn is_power_of_two(self) -> bool {
        self.0.is_power_of_two()
    }
}
impl NonZeroU32 {
    #[inline]
    pub const fn is_power_of_two(self) -> bool {
        self.0.is_power_of_two()
    }
}
impl NonZeroU64 {
    #[inline]
    pub const fn is_power_of_two(self) -> bool {
        self.0.is_power_of_two()
    }
}
impl NonZeroU128 {
    #[inline]
    pub const fn is_power_of_two(self) -> bool {
        self.0.is_power_of_two()
    }
}
impl NonZeroUsize {
    #[inline]
    pub const fn is_power_of_two(self) -> bool {
        self.0.is_power_of_two()
    }
}

// --- Wrapping<T> & Saturating<T> ---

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
impl<T> From<T> for Wrapping<T> {
    #[inline]
    fn from(v: T) -> Self {
        Wrapping(v)
    }
}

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
impl<T> From<T> for Saturating<T> {
    #[inline]
    fn from(v: T) -> Self {
        Saturating(v)
    }
}

macro_rules! impl_wrap_sat_ops {
    ($($t:ty),*) => {
        $(
            impl Add for Wrapping<$t> {
                type Output = Self;
                #[inline]
                fn add(self, rhs: Self) -> Self { Wrapping(self.0.wrapping_add(rhs.0)) }
            }
            impl Sub for Wrapping<$t> {
                type Output = Self;
                #[inline]
                fn sub(self, rhs: Self) -> Self { Wrapping(self.0.wrapping_sub(rhs.0)) }
            }
            impl Mul for Wrapping<$t> {
                type Output = Self;
                #[inline]
                fn mul(self, rhs: Self) -> Self { Wrapping(self.0.wrapping_mul(rhs.0)) }
            }
            impl Div for Wrapping<$t> {
                type Output = Self;
                #[inline]
                fn div(self, rhs: Self) -> Self { Wrapping(self.0.wrapping_div(rhs.0)) }
            }
            impl Rem for Wrapping<$t> {
                type Output = Self;
                #[inline]
                fn rem(self, rhs: Self) -> Self { Wrapping(self.0.wrapping_rem(rhs.0)) }
            }
            impl Neg for Wrapping<$t> {
                type Output = Self;
                #[inline]
                fn neg(self) -> Self { Wrapping(self.0.wrapping_neg()) }
            }
            impl Not for Wrapping<$t> {
                type Output = Self;
                #[inline]
                fn not(self) -> Self { Wrapping(!self.0) }
            }
            impl BitAnd for Wrapping<$t> {
                type Output = Self;
                #[inline]
                fn bitand(self, rhs: Self) -> Self { Wrapping(self.0 & rhs.0) }
            }
            impl BitOr for Wrapping<$t> {
                type Output = Self;
                #[inline]
                fn bitor(self, rhs: Self) -> Self { Wrapping(self.0 | rhs.0) }
            }
            impl BitXor for Wrapping<$t> {
                type Output = Self;
                #[inline]
                fn bitxor(self, rhs: Self) -> Self { Wrapping(self.0 ^ rhs.0) }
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
            impl AddAssign for Wrapping<$t> {
                #[inline]
                fn add_assign(&mut self, rhs: Self) { *self = *self + rhs; }
            }
            impl AddAssign<$t> for Wrapping<$t> {
                #[inline]
                fn add_assign(&mut self, rhs: $t) { *self = *self + Wrapping(rhs); }
            }
            impl SubAssign for Wrapping<$t> {
                #[inline]
                fn sub_assign(&mut self, rhs: Self) { *self = *self - rhs; }
            }
            impl SubAssign<$t> for Wrapping<$t> {
                #[inline]
                fn sub_assign(&mut self, rhs: $t) { *self = *self - Wrapping(rhs); }
            }
            impl MulAssign for Wrapping<$t> {
                #[inline]
                fn mul_assign(&mut self, rhs: Self) { *self = *self * rhs; }
            }
            impl MulAssign<$t> for Wrapping<$t> {
                #[inline]
                fn mul_assign(&mut self, rhs: $t) { *self = *self * Wrapping(rhs); }
            }
            impl DivAssign for Wrapping<$t> {
                #[inline]
                fn div_assign(&mut self, rhs: Self) { *self = *self / rhs; }
            }
            impl DivAssign<$t> for Wrapping<$t> {
                #[inline]
                fn div_assign(&mut self, rhs: $t) { *self = *self / Wrapping(rhs); }
            }
            impl RemAssign for Wrapping<$t> {
                #[inline]
                fn rem_assign(&mut self, rhs: Self) { *self = *self % rhs; }
            }
            impl RemAssign<$t> for Wrapping<$t> {
                #[inline]
                fn rem_assign(&mut self, rhs: $t) { *self = *self % Wrapping(rhs); }
            }
            impl BitAndAssign for Wrapping<$t> {
                #[inline]
                fn bitand_assign(&mut self, rhs: Self) { *self = *self & rhs; }
            }
            impl BitAndAssign<$t> for Wrapping<$t> {
                #[inline]
                fn bitand_assign(&mut self, rhs: $t) { *self = *self & Wrapping(rhs); }
            }
            impl BitOrAssign for Wrapping<$t> {
                #[inline]
                fn bitor_assign(&mut self, rhs: Self) { *self = *self | rhs; }
            }
            impl BitOrAssign<$t> for Wrapping<$t> {
                #[inline]
                fn bitor_assign(&mut self, rhs: $t) { *self = *self | Wrapping(rhs); }
            }
            impl BitXorAssign for Wrapping<$t> {
                #[inline]
                fn bitxor_assign(&mut self, rhs: Self) { *self = *self ^ rhs; }
            }
            impl BitXorAssign<$t> for Wrapping<$t> {
                #[inline]
                fn bitxor_assign(&mut self, rhs: $t) { *self = *self ^ Wrapping(rhs); }
            }
            impl ShlAssign<usize> for Wrapping<$t> {
                #[inline]
                fn shl_assign(&mut self, rhs: usize) { *self = *self << rhs; }
            }
            impl ShrAssign<usize> for Wrapping<$t> {
                #[inline]
                fn shr_assign(&mut self, rhs: usize) { *self = *self >> rhs; }
            }

            impl Add for Saturating<$t> {
                type Output = Self;
                #[inline]
                fn add(self, rhs: Self) -> Self { Saturating(self.0.saturating_add(rhs.0)) }
            }
            impl Sub for Saturating<$t> {
                type Output = Self;
                #[inline]
                fn sub(self, rhs: Self) -> Self { Saturating(self.0.saturating_sub(rhs.0)) }
            }
            impl Mul for Saturating<$t> {
                type Output = Self;
                #[inline]
                fn mul(self, rhs: Self) -> Self { Saturating(self.0.saturating_mul(rhs.0)) }
            }
            impl Div for Saturating<$t> {
                type Output = Self;
                #[inline]
                fn div(self, rhs: Self) -> Self { Saturating(self.0.saturating_div(rhs.0)) }
            }
            impl AddAssign for Saturating<$t> {
                #[inline]
                fn add_assign(&mut self, rhs: Self) { *self = *self + rhs; }
            }
            impl SubAssign for Saturating<$t> {
                #[inline]
                fn sub_assign(&mut self, rhs: Self) { *self = *self - rhs; }
            }
            impl MulAssign for Saturating<$t> {
                #[inline]
                fn mul_assign(&mut self, rhs: Self) { *self = *self * rhs; }
            }
        )*
    };
}

impl_wrap_sat_ops!(u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize);

macro_rules! impl_try_from_int_range {
    ($(($src:ty, $dst:ty)),* $(,)?) => {
        $(
            impl crate::convert::TryFrom<$src> for $dst {
                type Error = TryFromIntError;
                #[inline]
                fn try_from(value: $src) -> Result<Self, TryFromIntError> {
                    let min_v = <$dst>::MIN as i128;
                    let max_v = <$dst>::MAX as i128;
                    let v = value as i128;
                    if v < min_v {
                        Err(TryFromIntError(IntErrorKind::NegOverflow))
                    } else if v > max_v {
                        Err(TryFromIntError(IntErrorKind::PosOverflow))
                    } else {
                        Ok(value as $dst)
                    }
                }
            }
        )*
    };
}

macro_rules! impl_try_from_uint_to_int {
    ($(($src:ty, $dst:ty)),* $(,)?) => {
        $(
            impl crate::convert::TryFrom<$src> for $dst {
                type Error = TryFromIntError;
                #[inline]
                fn try_from(value: $src) -> Result<Self, TryFromIntError> {
                    let max_v = <$dst>::MAX as u128;
                    if (value as u128) <= max_v {
                        Ok(value as $dst)
                    } else {
                        Err(TryFromIntError(IntErrorKind::PosOverflow))
                    }
                }
            }
        )*
    };
}

macro_rules! impl_try_from_int_to_uint {
    ($(($src:ty, $dst:ty)),* $(,)?) => {
        $(
            impl crate::convert::TryFrom<$src> for $dst {
                type Error = TryFromIntError;
                #[inline]
                fn try_from(value: $src) -> Result<Self, TryFromIntError> {
                    if value < 0 {
                        Err(TryFromIntError(IntErrorKind::NegOverflow))
                    } else if (value as u128) <= (<$dst>::MAX as u128) {
                        Ok(value as $dst)
                    } else {
                        Err(TryFromIntError(IntErrorKind::PosOverflow))
                    }
                }
            }
        )*
    };
}

impl_try_from_uint_to_int!(
    (u8, i8),
    (u16, u8), (u16, i8), (u16, i16),
    (u32, u8), (u32, u16), (u32, usize), (u32, i8), (u32, i16), (u32, i32), (u32, isize),
    (u64, u8), (u64, u16), (u64, u32), (u64, usize), (u64, i8), (u64, i16), (u64, i32), (u64, i64), (u64, isize),
    (usize, u8), (usize, u16), (usize, u32), (usize, u64), (usize, i8), (usize, i16), (usize, i32), (usize, i64), (usize, isize),
    (u128, u8), (u128, u16), (u128, u32), (u128, u64), (u128, usize), (u128, i8), (u128, i16), (u128, i32), (u128, i64), (u128, isize), (u128, i128),
);

impl_try_from_int_to_uint!(
    (i8, u8), (i8, u16), (i8, u32), (i8, u64), (i8, u128), (i8, usize),
    (i16, u8), (i16, u16), (i16, u32), (i16, u64), (i16, u128), (i16, usize),
    (i32, u8), (i32, u16), (i32, u32), (i32, u64), (i32, u128), (i32, usize),
    (i64, u8), (i64, u16), (i64, u32), (i64, u64), (i64, u128), (i64, usize),
    (isize, u8), (isize, u16), (isize, u32), (isize, u64), (isize, u128), (isize, usize),
    (i128, u8), (i128, u16), (i128, u32), (i128, u64), (i128, u128), (i128, usize),
);

impl_try_from_int_range!(
    (i16, i8),
    (i32, i8), (i32, i16),
    (i64, i8), (i64, i16), (i64, i32), (i64, isize),
    (isize, i8), (isize, i16), (isize, i32), (isize, i64),
    (i128, i8), (i128, i16), (i128, i32), (i128, i64), (i128, isize),
);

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
