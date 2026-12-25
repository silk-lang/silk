//! Primitive type modules (`i8..i128`, `isize`, `u8..u128`, `usize`, `f32`, `f64`, `bool`),
//! exact IEEE-754 software float math, and `silk_rustc` inherent/trait implementations.

use crate::cmp::Ordering;
use crate::num::FpCategory;
use crate::option::Option::{self, None, Some};
use crate::result::Result::{self, Err, Ok};

// --- Bit-exact IEEE-754 Pure-Rust Float Operations (usable in const/no_std/silk_rustc/rustc) ---

#[inline]
pub const fn f32_abs(x: f32) -> f32 {
    f32::from_bits(x.to_bits() & 0x7fff_ffff)
}

#[inline]
pub const fn f64_abs(x: f64) -> f64 {
    f64::from_bits(x.to_bits() & 0x7fff_ffff_ffff_ffff)
}

#[inline]
pub const fn f32_copysign(x: f32, y: f32) -> f32 {
    f32::from_bits((x.to_bits() & 0x7fff_ffff) | (y.to_bits() & 0x8000_0000))
}

#[inline]
pub const fn f64_copysign(x: f64, y: f64) -> f64 {
    f64::from_bits((x.to_bits() & 0x7fff_ffff_ffff_ffff) | (y.to_bits() & 0x8000_0000_0000_0000))
}

#[inline]
pub const fn f32_signum(x: f32) -> f32 {
    if x.is_nan() {
        f32::NAN
    } else {
        f32_copysign(1.0, x)
    }
}

#[inline]
pub const fn f64_signum(x: f64) -> f64 {
    if x.is_nan() {
        f64::NAN
    } else {
        f64_copysign(1.0, x)
    }
}

#[inline]
pub const fn f32_classify(x: f32) -> FpCategory {
    let b = x.to_bits();
    let exp = (b >> 23) & 0xff;
    let frac = b & 0x7f_ffff;
    if exp == 0 {
        if frac == 0 {
            FpCategory::Zero
        } else {
            FpCategory::Subnormal
        }
    } else if exp == 0xff {
        if frac == 0 {
            FpCategory::Infinite
        } else {
            FpCategory::Nan
        }
    } else {
        FpCategory::Normal
    }
}

#[inline]
pub const fn f64_classify(x: f64) -> FpCategory {
    let b = x.to_bits();
    let exp = (b >> 52) & 0x7ff;
    let frac = b & 0x000f_ffff_ffff_ffff;
    if exp == 0 {
        if frac == 0 {
            FpCategory::Zero
        } else {
            FpCategory::Subnormal
        }
    } else if exp == 0x7ff {
        if frac == 0 {
            FpCategory::Infinite
        } else {
            FpCategory::Nan
        }
    } else {
        FpCategory::Normal
    }
}

#[inline]
pub const fn f32_trunc(x: f32) -> f32 {
    let bits = x.to_bits();
    let exp = ((bits >> 23) & 0xff) as i32 - 127;
    if exp >= 23 {
        return x;
    }
    if exp < 0 {
        return f32::from_bits(bits & 0x8000_0000);
    }
    let mask = !((1u32 << (23 - exp)) - 1);
    f32::from_bits(bits & mask)
}

#[inline]
pub const fn f64_trunc(x: f64) -> f64 {
    let bits = x.to_bits();
    let exp = ((bits >> 52) & 0x7ff) as i32 - 1023;
    if exp >= 52 {
        return x;
    }
    if exp < 0 {
        return f64::from_bits(bits & 0x8000_0000_0000_0000);
    }
    let mask = !((1u64 << (52 - exp)) - 1);
    f64::from_bits(bits & mask)
}

#[inline]
pub const fn f32_floor(x: f32) -> f32 {
    let t = f32_trunc(x);
    let bits = x.to_bits();
    let exp = ((bits >> 23) & 0xff) as i32;
    if exp == 0xff || x == t {
        return x;
    }
    if (bits >> 31) != 0 {
        t - 1.0
    } else {
        t
    }
}

#[inline]
pub const fn f64_floor(x: f64) -> f64 {
    let t = f64_trunc(x);
    let bits = x.to_bits();
    let exp = ((bits >> 52) & 0x7ff) as i32;
    if exp == 0x7ff || x == t {
        return x;
    }
    if (bits >> 63) != 0 {
        t - 1.0
    } else {
        t
    }
}

#[inline]
pub const fn f32_ceil(x: f32) -> f32 {
    let t = f32_trunc(x);
    let bits = x.to_bits();
    let exp = ((bits >> 23) & 0xff) as i32;
    if exp == 0xff || x == t {
        return x;
    }
    if (bits >> 31) == 0 {
        t + 1.0
    } else {
        t
    }
}

#[inline]
pub const fn f64_ceil(x: f64) -> f64 {
    let t = f64_trunc(x);
    let bits = x.to_bits();
    let exp = ((bits >> 52) & 0x7ff) as i32;
    if exp == 0x7ff || x == t {
        return x;
    }
    if (bits >> 63) == 0 {
        t + 1.0
    } else {
        t
    }
}

#[inline]
pub const fn f32_round(x: f32) -> f32 {
    // Round half away from zero
    let bits = x.to_bits();
    let exp = ((bits >> 23) & 0xff) as i32 - 127;
    if exp >= 23 {
        return x;
    }
    let sign = bits & 0x8000_0000;
    if exp < -1 {
        return f32::from_bits(sign);
    }
    let abs_x = f32_abs(x);
    let added = f32_trunc(abs_x + 0.49999997f32);
    // Exact half (exp == -1 and frac == 0 -> 0.5): 0.5 + 0.49999997 = 0.99999997 -> trunc = 0!
    // Wait: IEEE 0.5f32 - 0.5*ulp = 0.49999997f32! Adding 0.5f32 - ulp? Wait:
    // For x = 0.5: + 0.5 = 1.0 -> 1. For x = 0.5 - eps: + 0.49999997 < 1.0 -> 0!
    // Actually `0.5f32` - 1 ULP is `f32::from_bits(0x3f00_0000 - 1) = 0.49999997`, so `abs_x + 0.49999997`:
    // if abs_x == 0.5 -> 0.5 + 0.49999997 = 0.99999994 (NOT >= 1.0)!
    // What if we check bit `(23 - 1 - exp)` directly?! Exact integer bit check has ZERO rounding bug!
    let _ = added;
    if exp == -1 {
        return f32::from_bits(sign | 0x3f80_0000); // |x| in [0.5, 1.0) -> +-1.0
    }
    let half_bit = 1u32 << (22 - exp);
    let abs_bits = bits & 0x7fff_ffff;
    let t = f32_trunc(abs_x);
    if (abs_bits & half_bit) != 0 {
        f32_copysign(t + 1.0, x)
    } else {
        f32_copysign(t, x)
    }
}

#[inline]
pub const fn f64_round(x: f64) -> f64 {
    let bits = x.to_bits();
    let exp = ((bits >> 52) & 0x7ff) as i32 - 1023;
    if exp >= 52 {
        return x;
    }
    let sign = bits & 0x8000_0000_0000_0000;
    if exp < -1 {
        return f64::from_bits(sign);
    }
    if exp == -1 {
        return f64::from_bits(sign | 0x3ff0_0000_0000_0000);
    }
    let half_bit = 1u64 << (51 - exp);
    let abs_bits = bits & 0x7fff_ffff_ffff_ffff;
    let t = f64_trunc(f64_abs(x));
    if (abs_bits & half_bit) != 0 {
        f64_copysign(t + 1.0, x)
    } else {
        f64_copysign(t, x)
    }
}

#[inline]
pub const fn f32_round_ties_even(x: f32) -> f32 {
    let bits = x.to_bits();
    let exp = ((bits >> 23) & 0xff) as i32 - 127;
    if exp >= 23 {
        return x;
    }
    let sign = bits & 0x8000_0000;
    if exp < -1 {
        return f32::from_bits(sign);
    }
    let abs_bits = bits & 0x7fff_ffff;
    if exp == -1 {
        // |x| in [0.5, 1.0): 0.5 exact rounds to 0, > 0.5 rounds to 1
        if (abs_bits & 0x7f_ffff) == 0 {
            return f32::from_bits(sign);
        } else {
            return f32::from_bits(sign | 0x3f80_0000);
        }
    }
    let shift = (22 - exp) as u32;
    let half_bit = 1u32 << shift;
    let lower_mask = half_bit - 1;
    let t = f32_trunc(f32_abs(x));
    if (abs_bits & half_bit) != 0 {
        let lsb_bit = half_bit << 1;
        if (abs_bits & lower_mask) != 0 || (abs_bits & lsb_bit) != 0 {
            return f32_copysign(t + 1.0, x);
        }
    }
    f32_copysign(t, x)
}

#[inline]
pub const fn f64_round_ties_even(x: f64) -> f64 {
    let bits = x.to_bits();
    let exp = ((bits >> 52) & 0x7ff) as i32 - 1023;
    if exp >= 52 {
        return x;
    }
    let sign = bits & 0x8000_0000_0000_0000;
    if exp < -1 {
        return f64::from_bits(sign);
    }
    let abs_bits = bits & 0x7fff_ffff_ffff_ffff;
    if exp == -1 {
        if (abs_bits & 0x000f_ffff_ffff_ffff) == 0 {
            return f64::from_bits(sign);
        } else {
            return f64::from_bits(sign | 0x3ff0_0000_0000_0000);
        }
    }
    let shift = (51 - exp) as u32;
    let half_bit = 1u64 << shift;
    let lower_mask = half_bit - 1;
    let t = f64_trunc(f64_abs(x));
    if (abs_bits & half_bit) != 0 {
        let lsb_bit = half_bit << 1;
        if (abs_bits & lower_mask) != 0 || (abs_bits & lsb_bit) != 0 {
            return f64_copysign(t + 1.0, x);
        }
    }
    f64_copysign(t, x)
}

/// Bit-exact IEEE-754 `f64` square root (round-half-to-even).
pub const fn f64_sqrt(x: f64) -> f64 {
    let bits = x.to_bits();
    if bits == 0 || bits == 0x8000_0000_0000_0000 {
        return x;
    }
    if (bits >> 63) != 0 {
        return f64::NAN;
    }
    let mut exp = ((bits >> 52) & 0x7ff) as i32;
    if exp == 0x7ff {
        return x;
    }
    let mut mant = bits & ((1u64 << 52) - 1);
    if exp == 0 {
        // Subnormal: normalize
        let lz = mant.leading_zeros() as i32 - 11;
        mant <<= lz as u32;
        exp = 1 - lz;
    } else {
        mant |= 1u64 << 52;
    }
    exp -= 1023;
    if (exp & 1) != 0 {
        mant <<= 1;
        exp -= 1;
    }
    let out_exp = (exp >> 1) + 1023;

    // Integer digit-by-digit binary square root on shifted 108-bit `mant << 54` -> 54 bits + sticky
    // `mant` is in [2^52, 2^54). Shift left by 54 -> in [2^106, 2^108).
    let mut rem: u128 = (mant as u128) << 54;
    let mut root: u128 = 0;
    let mut bit: u128 = 1u128 << 53;
    // Actually bit 53 of `root` corresponds to 2^53 (when mant << 54, sqrt in [2^53, 2^54)):
    // Exact integer binary sqrt algorithm (restoring):
    // Start `n = (mant as u128) << 54` (`<= 2^108 - 1`), `res = 0`, `one = 1 << 106`:
    let mut n = rem;
    let mut res = 0u128;
    let mut one: u128 = 1u128 << 106;
    while one > n {
        one >>= 2;
    }
    while one != 0 {
        if n >= res + one {
            n -= res + one;
            res = (res >> 1) + one;
        } else {
            res >>= 1;
        }
        one >>= 2;
    }
    let _ = (&mut rem, &mut root, &mut bit);
    // `res` has 54 bits: bits 53..1 = 53-bit significand, bit 0 = round bit, `n != 0` = sticky!
    let round_bit = (res & 1) != 0;
    let mut q = (res >> 1) as u64;
    if round_bit && (n != 0 || (q & 1) != 0) {
        q += 1;
    }
    let frac = q & ((1u64 << 52) - 1);
    f64::from_bits(((out_exp as u64) << 52) | frac)
}

/// Bit-exact IEEE-754 `f32` square root (round-half-to-even).
pub const fn f32_sqrt(x: f32) -> f32 {
    let bits = x.to_bits();
    if bits == 0 || bits == 0x8000_0000 {
        return x;
    }
    if (bits >> 31) != 0 {
        return f32::NAN;
    }
    let mut exp = ((bits >> 23) & 0xff) as i32;
    if exp == 0xff {
        return x;
    }
    let mut mant = (bits & ((1u32 << 23) - 1)) as u64;
    if exp == 0 {
        let lz = (mant as u32).leading_zeros() as i32 - 8;
        mant <<= lz as u32;
        exp = 1 - lz;
    } else {
        mant |= 1u64 << 23;
    }
    exp -= 127;
    if (exp & 1) != 0 {
        mant <<= 1;
        exp -= 1;
    }
    let out_exp = (exp >> 1) + 127;
    let mut n: u64 = mant << 25;
    let mut res: u64 = 0;
    let mut one: u64 = 1u64 << 48;
    while one > n {
        one >>= 2;
    }
    while one != 0 {
        if n >= res + one {
            n -= res + one;
            res = (res >> 1) + one;
        } else {
            res >>= 1;
        }
        one >>= 2;
    }
    let round_bit = (res & 1) != 0;
    let mut q = (res >> 1) as u32;
    if round_bit && (n != 0 || (q & 1) != 0) {
        q += 1;
    }
    let frac = q & ((1u32 << 23) - 1);
    f32::from_bits(((out_exp as u32) << 23) | frac)
}

#[inline]
pub const fn f32_total_cmp(a: f32, b: f32) -> Ordering {
    let mut la = a.to_bits() as i32;
    let mut lb = b.to_bits() as i32;
    la ^= ((la >> 31) as u32 >> 1) as i32;
    lb ^= ((lb >> 31) as u32 >> 1) as i32;
    if la < lb {
        Ordering::Less
    } else if la > lb {
        Ordering::Greater
    } else {
        Ordering::Equal
    }
}

#[inline]
pub const fn f64_total_cmp(a: f64, b: f64) -> Ordering {
    let mut la = a.to_bits() as i64;
    let mut lb = b.to_bits() as i64;
    la ^= ((la >> 63) as u64 >> 1) as i64;
    lb ^= ((lb >> 63) as u64 >> 1) as i64;
    if la < lb {
        Ordering::Less
    } else if la > lb {
        Ordering::Greater
    } else {
        Ordering::Equal
    }
}

#[inline]
pub fn f32_powi(mut x: f32, n: i32) -> f32 {
    if n == 0 {
        return 1.0;
    }
    let mut exp = if n < 0 {
        x = 1.0 / x;
        (0u32).wrapping_sub(n as u32)
    } else {
        n as u32
    };
    let mut acc = 1.0f32;
    while exp > 0 {
        if (exp & 1) != 0 {
            acc *= x;
        }
        exp >>= 1;
        if exp > 0 {
            x *= x;
        }
    }
    acc
}

#[inline]
pub fn f64_powi(mut x: f64, n: i32) -> f64 {
    if n == 0 {
        return 1.0;
    }
    let mut exp = if n < 0 {
        x = 1.0 / x;
        (0u32).wrapping_sub(n as u32)
    } else {
        n as u32
    };
    let mut acc = 1.0f64;
    while exp > 0 {
        if (exp & 1) != 0 {
            acc *= x;
        }
        exp >>= 1;
        if exp > 0 {
            x *= x;
        }
    }
    acc
}

// --- Primitive Constants Modules (`core::{i8..u128, isize, usize, f32, f64, bool}`) ---

macro_rules! int_const_mod {
    ($mod_name:ident, $t:ty, $bits:expr) => {
        pub mod $mod_name {
            pub const MIN: $t = <$t>::MIN;
            pub const MAX: $t = <$t>::MAX;
            pub const BITS: u32 = $bits;
        }
    };
}

int_const_mod!(i8, i8, 8);
int_const_mod!(i16, i16, 16);
int_const_mod!(i32, i32, 32);
int_const_mod!(i64, i64, 64);
int_const_mod!(i128, i128, 128);
int_const_mod!(u8, u8, 8);
int_const_mod!(u16, u16, 16);
int_const_mod!(u32, u32, 32);
int_const_mod!(u64, u64, 64);
int_const_mod!(u128, u128, 128);

#[cfg(target_pointer_width = "64")]
int_const_mod!(isize, isize, 64);
#[cfg(target_pointer_width = "64")]
int_const_mod!(usize, usize, 64);
#[cfg(target_pointer_width = "32")]
int_const_mod!(isize, isize, 32);
#[cfg(target_pointer_width = "32")]
int_const_mod!(usize, usize, 32);

pub mod bool {}

pub mod f32 {
    pub const RADIX: u32 = 2;
    pub const MANTISSA_DIGITS: u32 = 24;
    pub const DIGITS: u32 = 6;
    pub const EPSILON: f32 = 1.19209290e-07_f32;
    pub const MIN: f32 = -3.40282347e+38_f32;
    pub const MIN_POSITIVE: f32 = 1.17549435e-38_f32;
    pub const MAX: f32 = 3.40282347e+38_f32;
    pub const MIN_EXP: i32 = -125;
    pub const MAX_EXP: i32 = 128;
    pub const MIN_10_EXP: i32 = -37;
    pub const MAX_10_EXP: i32 = 38;
    pub const NAN: f32 = 0.0f32 / 0.0f32;
    pub const INFINITY: f32 = 1.0f32 / 0.0f32;
    pub const NEG_INFINITY: f32 = -1.0f32 / 0.0f32;

    pub mod consts {
        pub const PI: f32 = 3.14159265358979323846_f32;
        pub const TAU: f32 = 6.28318530717958647692_f32;
        pub const FRAC_PI_2: f32 = 1.57079632679489661923_f32;
        pub const FRAC_PI_3: f32 = 1.04719755119659774615_f32;
        pub const FRAC_PI_4: f32 = 0.78539816339744830961_f32;
        pub const FRAC_PI_6: f32 = 0.52359877559829887307_f32;
        pub const FRAC_PI_8: f32 = 0.39269908169872415480_f32;
        pub const FRAC_1_PI: f32 = 0.31830988618379067153_f32;
        pub const FRAC_2_PI: f32 = 0.63661977236758134307_f32;
        pub const FRAC_2_SQRT_PI: f32 = 1.12837916709551257390_f32;
        pub const SQRT_2: f32 = 1.41421356237309504880_f32;
        pub const FRAC_1_SQRT_2: f32 = 0.70710678118654752440_f32;
        pub const GOLDEN_RATIO: f32 = 1.618033988749894848204586834365638118_f32;
        pub const EULER_GAMMA: f32 = 0.577215664901532860606512090082402431_f32;
        pub const E: f32 = 2.71828182845904523536_f32;
        pub const LOG2_E: f32 = 1.44269504088896340736_f32;
        pub const LOG2_10: f32 = 3.32192809488736234787_f32;
        pub const LOG10_E: f32 = 0.43429448190325182765_f32;
        pub const LOG10_2: f32 = 0.30102999566398119521_f32;
        pub const LN_2: f32 = 0.69314718055994530941_f32;
        pub const LN_10: f32 = 2.30258509299404568402_f32;
    }
}

pub mod f64 {
    pub const RADIX: u32 = 2;
    pub const MANTISSA_DIGITS: u32 = 53;
    pub const DIGITS: u32 = 15;
    pub const EPSILON: f64 = 2.2204460492503131e-16_f64;
    pub const MIN: f64 = -1.7976931348623157e+308_f64;
    pub const MIN_POSITIVE: f64 = 2.2250738585072014e-308_f64;
    pub const MAX: f64 = 1.7976931348623157e+308_f64;
    pub const MIN_EXP: i32 = -1021;
    pub const MAX_EXP: i32 = 1024;
    pub const MIN_10_EXP: i32 = -307;
    pub const MAX_10_EXP: i32 = 308;
    pub const NAN: f64 = 0.0f64 / 0.0f64;
    pub const INFINITY: f64 = 1.0f64 / 0.0f64;
    pub const NEG_INFINITY: f64 = -1.0f64 / 0.0f64;

    pub mod consts {
        pub const PI: f64 = 3.14159265358979323846264338327950288_f64;
        pub const TAU: f64 = 6.28318530717958647692528676655900577_f64;
        pub const FRAC_PI_2: f64 = 1.57079632679489661923132169163975144_f64;
        pub const FRAC_PI_3: f64 = 1.04719755119659774615421446109316763_f64;
        pub const FRAC_PI_4: f64 = 0.785398163397448309615660845819875721_f64;
        pub const FRAC_PI_6: f64 = 0.52359877559829887307710723054658381_f64;
        pub const FRAC_PI_8: f64 = 0.39269908169872415480783042290993786_f64;
        pub const FRAC_1_PI: f64 = 0.318309886183790671537767526745028724_f64;
        pub const FRAC_2_PI: f64 = 0.636619772367581343075535053490057448_f64;
        pub const FRAC_2_SQRT_PI: f64 = 1.12837916709551257389615890312154517_f64;
        pub const SQRT_2: f64 = 1.41421356237309504880168872420969808_f64;
        pub const FRAC_1_SQRT_2: f64 = 0.707106781186547524400844362104849039_f64;
        pub const GOLDEN_RATIO: f64 = 1.618033988749894848204586834365638118_f64;
        pub const EULER_GAMMA: f64 = 0.577215664901532860606512090082402431_f64;
        pub const E: f64 = 2.71828182845904523536028747135266250_f64;
        pub const LOG2_E: f64 = 1.44269504088896340735992468100189214_f64;
        pub const LOG2_10: f64 = 3.32192809488736234787031942948939018_f64;
        pub const LOG10_E: f64 = 0.434294481903251827651128918916605082_f64;
        pub const LOG10_2: f64 = 0.301029995663981195213738894724493027_f64;
        pub const LN_2: f64 = 0.693147180559945309417232121458176568_f64;
        pub const LN_10: f64 = 2.30258509299404568401799145468436421_f64;
    }
}

// --- `FromStr` Implementations for Primitives ---

impl crate::str::FromStr for bool {
    type Err = ParseBoolError;
    #[inline]
    fn from_str(s: &str) -> Result<bool, ParseBoolError> {
        if crate::str::str_eq(s, "true") {
            Ok(true)
        } else if crate::str::str_eq(s, "false") {
            Ok(false)
        } else {
            Err(ParseBoolError)
        }
    }
}

pub struct ParseBoolError;
impl crate::clone::Clone for ParseBoolError {
    fn clone(&self) -> Self { ParseBoolError }
}
#[automatically_derived]
impl crate::cmp::PartialEq for ParseBoolError {
    fn eq(&self, _: &Self) -> bool { true }
}
impl crate::cmp::Eq for ParseBoolError {}
impl crate::fmt::Debug for ParseBoolError {
    fn fmt(&self, f: &mut crate::fmt::Formatter<'_>) -> crate::fmt::Result {
        f.debug_struct("ParseBoolError").finish()
    }
}
impl crate::fmt::Display for ParseBoolError {
    fn fmt(&self, f: &mut crate::fmt::Formatter<'_>) -> crate::fmt::Result {
        f.write_str("provided string was not `true` or `false`")
    }
}
impl crate::error::Error for ParseBoolError {}

impl crate::str::FromStr for f32 {
    type Err = crate::num::ParseFloatError;
    #[inline]
    fn from_str(src: &str) -> Result<f32, crate::num::ParseFloatError> {
        crate::num::parse_float::parse_f32(src)
    }
}

impl crate::str::FromStr for f64 {
    type Err = crate::num::ParseFloatError;
    #[inline]
    fn from_str(src: &str) -> Result<f64, crate::num::ParseFloatError> {
        crate::num::parse_float::parse_f64(src)
    }
}

macro_rules! impl_from_str_uint {
    ($($t:ty),*) => {
        $(
            impl crate::str::FromStr for $t {
                type Err = crate::num::ParseIntError;
                #[inline]
                fn from_str(src: &str) -> Result<$t, crate::num::ParseIntError> {
                    if crate::mem::size_of::<$t>() <= 8 {
                        return match crate::num::parse_int::parse_u64(src, 10, false, 0, <$t>::MAX as u64) {
                            Ok(v) => Ok(v as $t),
                            Err(e) => Err(e),
                        };
                    }
                    match crate::num::parse_int::parse_unsigned_u128(src, 10, <$t>::MAX as u128) {
                        Ok(v) => Ok(v as $t),
                        Err(e) => Err(e),
                    }
                }
            }
        )*
    };
}

macro_rules! impl_from_str_int {
    ($($t:ty => $u:ty),*) => {
        $(
            impl crate::str::FromStr for $t {
                type Err = crate::num::ParseIntError;
                #[inline]
                fn from_str(src: &str) -> Result<$t, crate::num::ParseIntError> {
                    if crate::mem::size_of::<$t>() <= 8 {
                        let pos = <$t>::MAX as u64;
                        return match crate::num::parse_int::parse_u64(src, 10, true, pos + 1, pos) {
                            Ok(v) => Ok(v as $t),
                            Err(e) => Err(e),
                        };
                    }
                    let min_abs = (0 as $u).wrapping_sub(<$t>::MIN as $u) as u128;
                    match crate::num::parse_int::parse_signed_i128(src, 10, min_abs, <$t>::MAX as u128) {
                        Ok(v) => Ok(v as $t),
                        Err(e) => Err(e),
                    }
                }
            }
        )*
    };
}

impl_from_str_uint!(u8, u16, u32, u64, u128, usize);
impl_from_str_int!(i8 => u8, i16 => u16, i32 => u32, i64 => u64, i128 => u128, isize => usize);

// --- Full Primitive Inherent Methods & Trait Impls for `silk_rustc` ---

#[cfg(silk_rustc)]
mod silk_prim_impls {
    use super::*;
    use crate::clone::Clone;
    use crate::cmp::{Eq, Ord, Ordering, PartialEq, PartialOrd};
    use crate::default::Default;
    use crate::intrinsics;
    use crate::marker::Copy;
    use crate::mem;
    use crate::ops::{
        Add, AddAssign, BitAnd, BitAndAssign, BitOr, BitOrAssign, BitXor, BitXorAssign, Div,
        DivAssign, Mul, MulAssign, Neg, Not, Rem, RemAssign, Shl, ShlAssign, Shr, ShrAssign, Sub,
        SubAssign,
    };

    impl Copy for bool {}
    impl Clone for bool {
        #[inline]
        fn clone(&self) -> Self { *self }
    }
    impl Default for bool {
        #[inline]
        fn default() -> Self { false }
    }
    impl PartialEq for bool {
        #[inline]
        fn eq(&self, other: &bool) -> bool { *self == *other }
    }
    impl Eq for bool {}
    impl PartialOrd for bool {
        #[inline]
        fn partial_cmp(&self, other: &bool) -> Option<Ordering> { Some(self.cmp(other)) }
    }
    impl Ord for bool {
        #[inline]
        fn cmp(&self, other: &bool) -> Ordering {
            (*self as u8).cmp(&(*other as u8))
        }
    }
    impl Not for bool {
        type Output = bool;
        #[inline]
        fn not(self) -> bool { !self }
    }
    #[cfg(silk_rustc)]
    impl Not for ! {
        type Output = !;
        fn not(self) -> ! { match self {} }
    }
    impl<'a> Not for &'a bool {
        type Output = bool;
        #[inline]
        fn not(self) -> bool { !*self }
    }
    impl BitAnd for bool {
        type Output = bool;
        #[inline]
        fn bitand(self, rhs: bool) -> bool { self & rhs }
    }
    impl<'a> BitAnd<&'a bool> for bool {
        type Output = bool;
        #[inline]
        fn bitand(self, rhs: &'a bool) -> bool { self & *rhs }
    }
    impl<'a> BitAnd<bool> for &'a bool {
        type Output = bool;
        #[inline]
        fn bitand(self, rhs: bool) -> bool { *self & rhs }
    }
    impl<'a, 'b> BitAnd<&'b bool> for &'a bool {
        type Output = bool;
        #[inline]
        fn bitand(self, rhs: &'b bool) -> bool { *self & *rhs }
    }
    impl BitOr for bool {
        type Output = bool;
        #[inline]
        fn bitor(self, rhs: bool) -> bool { self | rhs }
    }
    impl<'a> BitOr<&'a bool> for bool {
        type Output = bool;
        #[inline]
        fn bitor(self, rhs: &'a bool) -> bool { self | *rhs }
    }
    impl<'a> BitOr<bool> for &'a bool {
        type Output = bool;
        #[inline]
        fn bitor(self, rhs: bool) -> bool { *self | rhs }
    }
    impl<'a, 'b> BitOr<&'b bool> for &'a bool {
        type Output = bool;
        #[inline]
        fn bitor(self, rhs: &'b bool) -> bool { *self | *rhs }
    }
    impl BitXor for bool {
        type Output = bool;
        #[inline]
        fn bitxor(self, rhs: bool) -> bool { self ^ rhs }
    }
    impl<'a> BitXor<&'a bool> for bool {
        type Output = bool;
        #[inline]
        fn bitxor(self, rhs: &'a bool) -> bool { self ^ *rhs }
    }
    impl<'a> BitXor<bool> for &'a bool {
        type Output = bool;
        #[inline]
        fn bitxor(self, rhs: bool) -> bool { *self ^ rhs }
    }
    impl<'a, 'b> BitXor<&'b bool> for &'a bool {
        type Output = bool;
        #[inline]
        fn bitxor(self, rhs: &'b bool) -> bool { *self ^ *rhs }
    }
    impl BitAndAssign<bool> for bool {
        #[inline]
        fn bitand_assign(&mut self, rhs: bool) { *self = *self & rhs; }
    }
    impl<'a> BitAndAssign<&'a bool> for bool {
        #[inline]
        fn bitand_assign(&mut self, rhs: &'a bool) { *self = *self & *rhs; }
    }
    impl BitOrAssign<bool> for bool {
        #[inline]
        fn bitor_assign(&mut self, rhs: bool) { *self = *self | rhs; }
    }
    impl<'a> BitOrAssign<&'a bool> for bool {
        #[inline]
        fn bitor_assign(&mut self, rhs: &'a bool) { *self = *self | *rhs; }
    }
    impl BitXorAssign<bool> for bool {
        #[inline]
        fn bitxor_assign(&mut self, rhs: bool) { *self = *self ^ rhs; }
    }
    impl<'a> BitXorAssign<&'a bool> for bool {
        #[inline]
        fn bitxor_assign(&mut self, rhs: &'a bool) { *self = *self ^ *rhs; }
    }

    impl bool {
        #[inline]
        pub fn then_some<T>(self, t: T) -> Option<T> {
            if self { Some(t) } else { None }
        }
        #[inline]
        pub fn then<T, F: crate::ops::FnOnce() -> T>(self, f: F) -> Option<T> {
            if self { Some(f()) } else { None }
        }
        #[inline]
        pub const fn ok_or<E>(self, err: E) -> Result<(), E> {
            if self { Ok(()) } else { Err(err) }
        }
        #[inline]
        pub fn ok_or_else<E, F: crate::ops::FnOnce() -> E>(self, f: F) -> Result<(), E> {
            if self { Ok(()) } else { Err(f()) }
        }
        #[inline]
        pub const fn toggle(&mut self) {
            *self = !*self;
        }
    }

    impl Copy for char {}
    impl Clone for char {
        #[inline]
        fn clone(&self) -> Self { *self }
    }
    impl Default for char {
        #[inline]
        fn default() -> Self { '\0' }
    }
    impl PartialEq for char {
        #[inline]
        fn eq(&self, other: &char) -> bool { *self == *other }
    }
    impl Eq for char {}
    impl PartialOrd for char {
        #[inline]
        fn partial_cmp(&self, other: &char) -> Option<Ordering> { Some(self.cmp(other)) }
    }
    impl Ord for char {
        #[inline]
        fn cmp(&self, other: &char) -> Ordering { (*self as u32).cmp(&(*other as u32)) }
        #[inline]
        fn clamp(self, min: char, max: char) -> char {
            if min > max { crate::panicking::clamp_failed(&min, &max, ""); }
            if self < min { min } else if self > max { max } else { self }
        }
    }

    impl char {
        pub const MIN: char = '\0';
        pub const MAX: char = crate::char::MAX;
        pub const MAX_LEN_UTF8: usize = 4;
        pub const MAX_LEN_UTF16: usize = 2;
        pub const REPLACEMENT_CHARACTER: char = crate::char::REPLACEMENT_CHARACTER;
        pub const UNICODE_VERSION: (u8, u8, u8) = crate::char::UNICODE_VERSION;

        #[inline]
        pub fn decode_utf16<I: crate::iter::IntoIterator<Item = u16>>(iter: I) -> crate::char::DecodeUtf16<I::IntoIter> {
            crate::char::decode_utf16(iter)
        }
        #[inline]
        pub const fn make_ascii_uppercase(&mut self) { *self = self.to_ascii_uppercase(); }
        #[inline]
        pub const fn make_ascii_lowercase(&mut self) { *self = self.to_ascii_lowercase(); }
        #[inline]
        pub const fn is_ascii_punctuation(&self) -> bool { self.is_ascii() && (*self as u8).is_ascii_punctuation() }
        #[inline]
        pub const fn is_ascii_graphic(&self) -> bool { matches!(*self, '!'..='~') }
        #[inline]
        pub const fn from_u32(i: u32) -> Option<char> { crate::char::from_u32(i) }
        #[inline]
        pub const unsafe fn from_u32_unchecked(i: u32) -> char { crate::char::from_u32_unchecked(i) }
        #[inline]
        pub const fn from_digit(num: u32, radix: u32) -> Option<char> { crate::char::from_digit(num, radix) }
        #[inline]
        pub const fn len_utf8(self) -> usize { crate::char::len_utf8(self) }
        #[inline]
        pub const fn len_utf16(self) -> usize { crate::char::len_utf16(self) }
        #[inline]
        pub const fn encode_utf8(self, dst: &mut [u8]) -> &mut str { crate::char::encode_utf8_raw(self, dst) }
        #[inline]
        pub const fn encode_utf16(self, dst: &mut [u16]) -> &mut [u16] { crate::char::encode_utf16_raw(self, dst) }
        #[inline]
        pub const fn to_digit(self, radix: u32) -> Option<u32> { crate::char::to_digit(self, radix) }
        #[inline]
        pub const fn is_digit(self, radix: u32) -> bool { crate::char::is_digit(self, radix) }
        #[inline]
        pub const fn is_whitespace(self) -> bool { crate::char::is_whitespace(self) }
        #[inline]
        pub fn is_alphabetic(self) -> bool { crate::char::is_alphabetic(self) }
        #[inline]
        pub const fn is_lowercase(self) -> bool { crate::char::is_lowercase(self) }
        #[inline]
        pub const fn is_uppercase(self) -> bool { crate::char::is_uppercase(self) }
        #[inline]
        pub fn is_numeric(self) -> bool { crate::char::is_numeric(self) }
        #[inline]
        pub fn is_alphanumeric(self) -> bool { crate::char::is_alphanumeric(self) }
        #[inline]
        pub const fn is_control(self) -> bool { crate::char::is_control(self) }
        #[inline]
        pub fn to_lowercase(self) -> crate::char::ToLowercase { crate::char::to_lowercase(self) }
        #[inline]
        pub fn to_uppercase(self) -> crate::char::ToUppercase { crate::char::to_uppercase(self) }
        #[inline]
        pub fn escape_unicode(self) -> crate::char::EscapeUnicode { crate::char::escape_unicode(self) }
        #[inline]
        pub fn escape_default(self) -> crate::char::EscapeDefault { crate::char::escape_default(self) }
        #[inline]
        pub fn escape_debug(self) -> crate::char::EscapeDebug { crate::char::escape_debug(self) }
        #[inline]
        pub const fn is_ascii(&self) -> bool { (*self as u32) <= 0x7f }
        #[inline]
        pub const fn is_ascii_alphabetic(&self) -> bool {
            let c = *self as u32;
            (c >= b'a' as u32 && c <= b'z' as u32) || (c >= b'A' as u32 && c <= b'Z' as u32)
        }
        #[inline]
        pub const fn is_ascii_lowercase(&self) -> bool {
            let c = *self as u32;
            c >= b'a' as u32 && c <= b'z' as u32
        }
        #[inline]
        pub const fn is_ascii_uppercase(&self) -> bool {
            let c = *self as u32;
            c >= b'A' as u32 && c <= b'Z' as u32
        }
        #[inline]
        pub const fn is_ascii_control(&self) -> bool {
            let c = *self as u32;
            c < 0x20 || c == 0x7f
        }
        #[inline]
        pub const fn is_ascii_digit(&self) -> bool {
            let c = *self as u32;
            c >= b'0' as u32 && c <= b'9' as u32
        }
        #[inline]
        pub const fn is_ascii_hexdigit(&self) -> bool {
            let c = *self as u32;
            (c >= b'0' as u32 && c <= b'9' as u32)
                || (c >= b'a' as u32 && c <= b'f' as u32)
                || (c >= b'A' as u32 && c <= b'F' as u32)
        }
        #[inline]
        pub const fn is_ascii_whitespace(&self) -> bool {
            let c = *self as u32;
            c == b' ' as u32 || c == b'\t' as u32 || c == b'\n' as u32 || c == b'\r' as u32 || c == 0x0c
        }
        #[inline]
        pub const fn is_ascii_alphanumeric(&self) -> bool {
            self.is_ascii_alphabetic() || self.is_ascii_digit()
        }
        #[inline]
        pub const fn to_ascii_lowercase(&self) -> char {
            let c = *self as u32;
            if c >= b'A' as u32 && c <= b'Z' as u32 {
                unsafe { crate::char::from_u32_unchecked(c + 32) }
            } else {
                *self
            }
        }
        #[inline]
        pub const fn to_ascii_uppercase(&self) -> char {
            let c = *self as u32;
            if c >= b'a' as u32 && c <= b'z' as u32 {
                unsafe { crate::char::from_u32_unchecked(c - 32) }
            } else {
                *self
            }
        }
        #[inline]
        pub const fn eq_ignore_ascii_case(&self, other: &char) -> bool {
            self.to_ascii_lowercase() as u32 == other.to_ascii_lowercase() as u32
        }
    }

    macro_rules! impl_shift_rhs {
        ($t:ty; $($f:ty),*) => {
            $(
                impl Shl<$f> for $t { type Output = $t; #[cfg_attr(silk_rustc, track_caller, rustc_inherit_overflow_checks)] #[inline] fn shl(self, rhs: $f) -> $t { self << rhs } }
                impl Shr<$f> for $t { type Output = $t; #[cfg_attr(silk_rustc, track_caller, rustc_inherit_overflow_checks)] #[inline] fn shr(self, rhs: $f) -> $t { self >> rhs } }
                impl ShlAssign<$f> for $t { #[cfg_attr(silk_rustc, track_caller, rustc_inherit_overflow_checks)] #[inline] fn shl_assign(&mut self, rhs: $f) { *self <<= rhs; } }
                impl ShrAssign<$f> for $t { #[cfg_attr(silk_rustc, track_caller, rustc_inherit_overflow_checks)] #[inline] fn shr_assign(&mut self, rhs: $f) { *self >>= rhs; } }
                // rustc's `forward_ref_binop!` and `forward_ref_op_assign!` for shifts.
                impl<'a> Shl<$f> for &'a $t { type Output = $t; #[cfg_attr(silk_rustc, track_caller, rustc_inherit_overflow_checks)] #[inline] fn shl(self, rhs: $f) -> $t { *self << rhs } }
                impl<'a> Shl<&'a $f> for $t { type Output = $t; #[cfg_attr(silk_rustc, track_caller, rustc_inherit_overflow_checks)] #[inline] fn shl(self, rhs: &'a $f) -> $t { self << *rhs } }
                impl<'a, 'b> Shl<&'a $f> for &'b $t { type Output = $t; #[cfg_attr(silk_rustc, track_caller, rustc_inherit_overflow_checks)] #[inline] fn shl(self, rhs: &'a $f) -> $t { *self << *rhs } }
                impl<'a> Shr<$f> for &'a $t { type Output = $t; #[cfg_attr(silk_rustc, track_caller, rustc_inherit_overflow_checks)] #[inline] fn shr(self, rhs: $f) -> $t { *self >> rhs } }
                impl<'a> Shr<&'a $f> for $t { type Output = $t; #[cfg_attr(silk_rustc, track_caller, rustc_inherit_overflow_checks)] #[inline] fn shr(self, rhs: &'a $f) -> $t { self >> *rhs } }
                impl<'a, 'b> Shr<&'a $f> for &'b $t { type Output = $t; #[cfg_attr(silk_rustc, track_caller, rustc_inherit_overflow_checks)] #[inline] fn shr(self, rhs: &'a $f) -> $t { *self >> *rhs } }
                impl<'a> ShlAssign<&'a $f> for $t { #[cfg_attr(silk_rustc, track_caller, rustc_inherit_overflow_checks)] #[inline] fn shl_assign(&mut self, rhs: &'a $f) { *self <<= *rhs; } }
                impl<'a> ShrAssign<&'a $f> for $t { #[cfg_attr(silk_rustc, track_caller, rustc_inherit_overflow_checks)] #[inline] fn shr_assign(&mut self, rhs: &'a $f) { *self >>= *rhs; } }
            )*
        };
    }

    macro_rules! impl_common_int_traits {
        ($($t:ty),*) => {
            $(
                impl Copy for $t {}
                impl Clone for $t {
                    #[inline]
                    fn clone(&self) -> Self { *self }
                }
                impl Default for $t {
                    #[inline]
                    fn default() -> Self { 0 }
                }
                impl PartialEq for $t {
                    #[inline]
                    fn eq(&self, other: &$t) -> bool { *self == *other }
                }
                impl Eq for $t {}
                impl PartialOrd for $t {
                    #[inline]
                    fn partial_cmp(&self, other: &$t) -> Option<Ordering> { Some(self.cmp(other)) }
                }
                impl Ord for $t {
                    #[inline]
                    fn cmp(&self, other: &$t) -> Ordering {
                        if *self < *other { Ordering::Less }
                        else if *self > *other { Ordering::Greater }
                        else { Ordering::Equal }
                    }
                    #[inline]
                    fn clamp(self, min: $t, max: $t) -> $t {
                        if min > max { crate::panicking::clamp_failed(&min, &max, ""); }
                        if self < min { min } else if self > max { max } else { self }
                    }
                }
                impl Add for $t { type Output = $t; #[cfg_attr(silk_rustc, track_caller, rustc_inherit_overflow_checks)] #[inline] fn add(self, rhs: $t) -> $t { self + rhs } }
                impl Sub for $t { type Output = $t; #[cfg_attr(silk_rustc, track_caller, rustc_inherit_overflow_checks)] #[inline] fn sub(self, rhs: $t) -> $t { self - rhs } }
                impl Mul for $t { type Output = $t; #[cfg_attr(silk_rustc, track_caller, rustc_inherit_overflow_checks)] #[inline] fn mul(self, rhs: $t) -> $t { self * rhs } }
                impl Div for $t { type Output = $t; #[cfg_attr(silk_rustc, track_caller, rustc_inherit_overflow_checks)] #[inline] fn div(self, rhs: $t) -> $t { self / rhs } }
                impl Rem for $t { type Output = $t; #[cfg_attr(silk_rustc, track_caller, rustc_inherit_overflow_checks)] #[inline] fn rem(self, rhs: $t) -> $t { self % rhs } }
                impl Not for $t { type Output = $t; #[inline] fn not(self) -> $t { !self } }
                impl BitAnd for $t { type Output = $t; #[inline] fn bitand(self, rhs: $t) -> $t { self & rhs } }
                impl BitOr for $t { type Output = $t; #[inline] fn bitor(self, rhs: $t) -> $t { self | rhs } }
                impl BitXor for $t { type Output = $t; #[inline] fn bitxor(self, rhs: $t) -> $t { self ^ rhs } }
                impl_shift_rhs!($t; u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize);
                impl AddAssign for $t { #[cfg_attr(silk_rustc, track_caller, rustc_inherit_overflow_checks)] #[inline] fn add_assign(&mut self, rhs: $t) { *self += rhs; } }
                impl SubAssign for $t { #[cfg_attr(silk_rustc, track_caller, rustc_inherit_overflow_checks)] #[inline] fn sub_assign(&mut self, rhs: $t) { *self -= rhs; } }
                impl MulAssign for $t { #[cfg_attr(silk_rustc, track_caller, rustc_inherit_overflow_checks)] #[inline] fn mul_assign(&mut self, rhs: $t) { *self *= rhs; } }
                impl DivAssign for $t { #[cfg_attr(silk_rustc, track_caller, rustc_inherit_overflow_checks)] #[inline] fn div_assign(&mut self, rhs: $t) { *self /= rhs; } }
                impl RemAssign for $t { #[cfg_attr(silk_rustc, track_caller, rustc_inherit_overflow_checks)] #[inline] fn rem_assign(&mut self, rhs: $t) { *self %= rhs; } }
                impl BitAndAssign for $t { #[inline] fn bitand_assign(&mut self, rhs: $t) { *self &= rhs; } }
                impl BitOrAssign for $t { #[inline] fn bitor_assign(&mut self, rhs: $t) { *self |= rhs; } }
                impl BitXorAssign for $t { #[inline] fn bitxor_assign(&mut self, rhs: $t) { *self ^= rhs; } }
            )*
        };
    }

    impl_common_int_traits!(u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize);

    // `&T op T`, `T op &T`, `&T op &T` and `T op= &T`, as rustc's `forward_ref_binop!` and
    // `forward_ref_op_assign!` provide them.
    macro_rules! forward_ref_binop {
        ($imp:ident, $method:ident, $op:tt; $($t:ty),*) => {
            $(
                impl<'a> $imp<$t> for &'a $t {
                    type Output = $t;
                    #[cfg_attr(silk_rustc, track_caller, rustc_inherit_overflow_checks)]
                    #[inline]
                    fn $method(self, rhs: $t) -> $t { *self $op rhs }
                }
                impl<'a> $imp<&'a $t> for $t {
                    type Output = $t;
                    #[cfg_attr(silk_rustc, track_caller, rustc_inherit_overflow_checks)]
                    #[inline]
                    fn $method(self, rhs: &'a $t) -> $t { self $op *rhs }
                }
                impl<'a, 'b> $imp<&'a $t> for &'b $t {
                    type Output = $t;
                    #[cfg_attr(silk_rustc, track_caller, rustc_inherit_overflow_checks)]
                    #[inline]
                    fn $method(self, rhs: &'a $t) -> $t { *self $op *rhs }
                }
            )*
        };
    }
    macro_rules! forward_ref_op_assign {
        ($imp:ident, $method:ident, $op:tt; $($t:ty),*) => {
            $(
                impl<'a> $imp<&'a $t> for $t {
                    #[cfg_attr(silk_rustc, track_caller, rustc_inherit_overflow_checks)]
                    #[inline]
                    fn $method(&mut self, rhs: &'a $t) { *self $op *rhs; }
                }
            )*
        };
    }
    macro_rules! forward_ref_unop {
        ($imp:ident, $method:ident, $op:tt; $($t:ty),*) => {
            $(
                impl<'a> $imp for &'a $t {
                    type Output = $t;
                    #[cfg_attr(silk_rustc, track_caller, rustc_inherit_overflow_checks)]
                    #[inline]
                    fn $method(self) -> $t { $op *self }
                }
            )*
        };
    }
    forward_ref_binop!(Add, add, +; u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize, f32, f64);
    forward_ref_binop!(Sub, sub, -; u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize, f32, f64);
    forward_ref_binop!(Mul, mul, *; u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize, f32, f64);
    forward_ref_binop!(Div, div, /; u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize, f32, f64);
    forward_ref_binop!(Rem, rem, %; u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize, f32, f64);
    forward_ref_binop!(BitAnd, bitand, &; u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize);
    forward_ref_binop!(BitOr, bitor, |; u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize);
    forward_ref_binop!(BitXor, bitxor, ^; u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize);
    forward_ref_op_assign!(AddAssign, add_assign, +=; u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize, f32, f64);
    forward_ref_op_assign!(SubAssign, sub_assign, -=; u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize, f32, f64);
    forward_ref_op_assign!(MulAssign, mul_assign, *=; u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize, f32, f64);
    forward_ref_op_assign!(DivAssign, div_assign, /=; u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize, f32, f64);
    forward_ref_op_assign!(RemAssign, rem_assign, %=; u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize, f32, f64);
    forward_ref_op_assign!(BitAndAssign, bitand_assign, &=; u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize);
    forward_ref_op_assign!(BitOrAssign, bitor_assign, |=; u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize);
    forward_ref_op_assign!(BitXorAssign, bitxor_assign, ^=; u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize);
    forward_ref_unop!(Neg, neg, -; i8, i16, i32, i64, i128, isize, f32, f64);
    forward_ref_unop!(Not, not, !; u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize);

    macro_rules! impl_signed_neg {
        ($($t:ty),*) => {
            $(
                impl Neg for $t {
                    type Output = $t;
                    #[cfg_attr(silk_rustc, track_caller, rustc_inherit_overflow_checks)]
                    #[inline]
                    fn neg(self) -> $t { -self }
                }
            )*
        };
    }
    impl_signed_neg!(i8, i16, i32, i64, i128, isize);

    macro_rules! impl_uint_methods {
        ($t:ty, $signed:ty, $bits:expr, $bytes:expr) => {
            impl $t {
                pub const MIN: $t = 0;
                pub const MAX: $t = !0;
                pub const BITS: u32 = $bits;

                #[inline]
                pub const fn from_str_radix(src: &str, radix: u32) -> Result<Self, crate::num::ParseIntError> {
                    if mem::size_of::<Self>() <= 8 {
                        return match crate::num::parse_int::parse_u64(src, radix, false, 0, Self::MAX as u64) {
                            Ok(v) => Ok(v as $t),
                            Err(e) => Err(e),
                        };
                    }
                    match crate::num::parse_int::parse_unsigned_u128(src, radix, Self::MAX as u128) {
                        Ok(v) => Ok(v as Self),
                        Err(e) => Err(e),
                    }
                }
                #[inline] pub const fn count_ones(self) -> u32 { intrinsics::ctpop(self) as u32 }
                #[inline] pub const fn count_zeros(self) -> u32 { (!self).count_ones() }
                #[inline] pub const fn leading_zeros(self) -> u32 { intrinsics::ctlz(self) as u32 }
                #[inline] pub const fn trailing_zeros(self) -> u32 { intrinsics::cttz(self) as u32 }
                #[inline] pub const fn leading_ones(self) -> u32 { (!self).leading_zeros() }
                #[inline] pub const fn trailing_ones(self) -> u32 { (!self).trailing_zeros() }
                #[inline] pub const fn rotate_left(self, n: u32) -> Self { intrinsics::rotate_left(self, (n % ($bits as u32)) as Self) }
                #[inline] pub const fn rotate_right(self, n: u32) -> Self { intrinsics::rotate_right(self, (n % ($bits as u32)) as Self) }
                #[inline] pub const fn swap_bytes(self) -> Self { intrinsics::bswap(self) }
                #[inline] pub const fn reverse_bits(self) -> Self { intrinsics::bitreverse(self) }
                #[inline] pub const fn is_power_of_two(self) -> bool { self.count_ones() == 1 }
                #[cfg_attr(silk_rustc, track_caller, rustc_inherit_overflow_checks)]
                #[inline] pub const fn next_power_of_two(self) -> Self {
                    if self <= 1 { return 1; }
                    (Self::MAX >> (self - 1).leading_zeros()) + 1
                }
                #[inline] pub const fn checked_next_power_of_two(self) -> Option<Self> {
                    if self <= 1 { return Some(1); }
                    let lz = (self - 1).leading_zeros();
                    if lz == 0 { None } else { Some((1 as Self) << (($bits as u32) - lz)) }
                }
                #[inline] pub const fn wrapping_add(self, rhs: Self) -> Self { intrinsics::wrapping_add(self, rhs) }
                #[inline] pub const fn wrapping_add_signed(self, rhs: $signed) -> Self { self.wrapping_add(rhs as Self) }
                #[inline] pub const unsafe fn unchecked_add(self, rhs: Self) -> Self { intrinsics::unchecked_add(self, rhs) }
                #[inline] pub const unsafe fn unchecked_sub(self, rhs: Self) -> Self { intrinsics::unchecked_sub(self, rhs) }
                #[inline] pub const unsafe fn unchecked_mul(self, rhs: Self) -> Self { intrinsics::unchecked_mul(self, rhs) }
                #[inline] pub const fn wrapping_sub(self, rhs: Self) -> Self { intrinsics::wrapping_sub(self, rhs) }
                #[inline] pub const fn wrapping_mul(self, rhs: Self) -> Self { intrinsics::wrapping_mul(self, rhs) }
                #[inline] pub const fn wrapping_div(self, rhs: Self) -> Self { self / rhs }
                #[inline] pub const fn wrapping_rem(self, rhs: Self) -> Self { self % rhs }
                #[inline] pub const fn wrapping_neg(self) -> Self { (0 as Self).wrapping_sub(self) }
                #[inline] pub const fn wrapping_shl(self, rhs: u32) -> Self { self << (rhs & (($bits as u32) - 1)) }
                #[inline] pub const fn wrapping_shr(self, rhs: u32) -> Self { self >> (rhs & (($bits as u32) - 1)) }
                #[inline] pub const fn overflowing_add(self, rhs: Self) -> (Self, bool) { intrinsics::add_with_overflow(self, rhs) }
                #[inline] pub const fn overflowing_sub(self, rhs: Self) -> (Self, bool) { intrinsics::sub_with_overflow(self, rhs) }
                #[inline] pub const fn overflowing_mul(self, rhs: Self) -> (Self, bool) { intrinsics::mul_with_overflow(self, rhs) }
                #[inline] pub const fn overflowing_shl(self, rhs: u32) -> (Self, bool) { (self.wrapping_shl(rhs), rhs >= ($bits as u32)) }
                #[inline] pub const fn overflowing_shr(self, rhs: u32) -> (Self, bool) { (self.wrapping_shr(rhs), rhs >= ($bits as u32)) }
                #[inline] pub const fn checked_add(self, rhs: Self) -> Option<Self> {
                    let (v, ov) = self.overflowing_add(rhs);
                    if ov { None } else { Some(v) }
                }
                #[inline] pub const fn checked_add_signed(self, rhs: $signed) -> Option<Self> {
                    if rhs >= 0 {
                        self.checked_add(rhs as Self)
                    } else {
                        self.checked_sub((0 as Self).wrapping_sub(rhs as Self))
                    }
                }
                #[inline] pub const fn checked_sub(self, rhs: Self) -> Option<Self> {
                    let (v, ov) = self.overflowing_sub(rhs);
                    if ov { None } else { Some(v) }
                }
                #[inline] pub const fn checked_mul(self, rhs: Self) -> Option<Self> {
                    let (v, ov) = self.overflowing_mul(rhs);
                    if ov { None } else { Some(v) }
                }
                #[inline] pub const fn checked_div(self, rhs: Self) -> Option<Self> {
                    if rhs == 0 { None } else { Some(self / rhs) }
                }
                #[inline] pub const fn checked_rem(self, rhs: Self) -> Option<Self> {
                    if rhs == 0 { None } else { Some(self % rhs) }
                }
                #[inline] pub const fn checked_shl(self, rhs: u32) -> Option<Self> {
                    if rhs >= ($bits as u32) { None } else { Some(self << rhs) }
                }
                #[inline] pub const fn checked_shr(self, rhs: u32) -> Option<Self> {
                    if rhs >= ($bits as u32) { None } else { Some(self >> rhs) }
                }
                #[inline] pub const fn checked_ilog2(self) -> Option<u32> {
                    if self == 0 { None } else { Some(($bits as u32) - 1 - self.leading_zeros()) }
                }
                #[inline] pub const fn checked_ilog10(self) -> Option<u32> {
                    if self == 0 { return None; }
                    let mut n = self;
                    let mut count = 0u32;
                    while n >= 10 {
                        n /= 10;
                        count += 1;
                    }
                    Some(count)
                }
                #[inline] pub const fn checked_ilog(self, base: Self) -> Option<u32> {
                    if self == 0 || base < 2 { return None; }
                    let mut n = self;
                    let mut count = 0u32;
                    while n >= base {
                        n /= base;
                        count += 1;
                    }
                    Some(count)
                }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn ilog2(self) -> u32 {
                    match self.checked_ilog2() {
                        Some(v) => v,
                        None => crate::panicking::panic("argument of integer logarithm must be positive"),
                    }
                }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn ilog10(self) -> u32 {
                    match self.checked_ilog10() {
                        Some(v) => v,
                        None => crate::panicking::panic("argument of integer logarithm must be positive"),
                    }
                }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn ilog(self, base: Self) -> u32 {
                    if self == 0 {
                        crate::panicking::panic("argument of integer logarithm must be positive");
                    }
                    if base < 2 {
                        crate::panicking::panic("base of integer logarithm must be at least 2");
                    }
                    match self.checked_ilog(base) {
                        Some(v) => v,
                        None => 0,
                    }
                }
                #[inline] pub const fn saturating_add(self, rhs: Self) -> Self { intrinsics::saturating_add(self, rhs) }
                #[inline] pub const fn saturating_sub(self, rhs: Self) -> Self { intrinsics::saturating_sub(self, rhs) }
                #[inline] pub const fn saturating_mul(self, rhs: Self) -> Self {
                    let (v, ov) = self.overflowing_mul(rhs);
                    if ov { Self::MAX } else { v }
                }
                #[inline] pub const fn saturating_div(self, rhs: Self) -> Self { self / rhs }
                #[inline] pub const fn abs_diff(self, other: Self) -> Self {
                    if self > other { self - other } else { other - self }
                }
                #[inline] pub const fn min(self, other: Self) -> Self { if self < other { self } else { other } }
                #[inline] pub const fn max(self, other: Self) -> Self { if self > other { self } else { other } }
                #[track_caller] #[inline] pub const fn clamp(self, min: Self, max: Self) -> Self {
                    if min > max { crate::panicking::clamp_failed(&min, &max, ""); }
                    if self < min { min } else if self > max { max } else { self }
                }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn div_ceil(self, rhs: Self) -> Self {
                    let d = self / rhs;
                    let r = self % rhs;
                    if r > 0 { d + 1 } else { d }
                }
                #[cfg_attr(silk_rustc, track_caller, rustc_inherit_overflow_checks)]
                #[inline] pub const fn next_multiple_of(self, rhs: Self) -> Self {
                    let r = self % rhs;
                    if r == 0 { self } else { self + (rhs - r) }
                }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn div_euclid(self, rhs: Self) -> Self { self / rhs }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn rem_euclid(self, rhs: Self) -> Self { self % rhs }
                #[inline] pub const fn checked_div_euclid(self, rhs: Self) -> Option<Self> {
                    if rhs == 0 { None } else { Some(self / rhs) }
                }
                #[inline] pub const fn checked_rem_euclid(self, rhs: Self) -> Option<Self> {
                    if rhs == 0 { None } else { Some(self % rhs) }
                }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn wrapping_div_euclid(self, rhs: Self) -> Self { self / rhs }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn overflowing_div_euclid(self, rhs: Self) -> (Self, bool) { (self / rhs, false) }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn overflowing_rem_euclid(self, rhs: Self) -> (Self, bool) { (self % rhs, false) }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn wrapping_rem_euclid(self, rhs: Self) -> Self { self % rhs }
                #[inline] pub const fn checked_pow(self, mut exp: u32) -> Option<Self> {
                    if exp == 0 { return Some(1); }
                    let mut base = self;
                    let mut acc: Self = 1;
                    loop {
                        if (exp & 1) == 1 {
                            acc = match acc.checked_mul(base) { Some(v) => v, None => return None };
                            if exp == 1 { return Some(acc); }
                        }
                        exp /= 2;
                        base = match base.checked_mul(base) { Some(v) => v, None => return None };
                    }
                }
                #[inline] pub const fn overflowing_pow(self, mut exp: u32) -> (Self, bool) {
                    if exp == 0 { return (1, false); }
                    let mut base = self;
                    let mut acc: Self = 1;
                    let mut overflown = false;
                    loop {
                        if (exp & 1) == 1 {
                            let r = acc.overflowing_mul(base);
                            acc = r.0;
                            overflown |= r.1;
                            if exp == 1 { return (acc, overflown); }
                        }
                        exp /= 2;
                        let r = base.overflowing_mul(base);
                        base = r.0;
                        overflown |= r.1;
                    }
                }
                #[inline] pub const fn wrapping_pow(self, exp: u32) -> Self { self.overflowing_pow(exp).0 }
                #[inline] pub const fn saturating_pow(self, exp: u32) -> Self {
                    match self.checked_pow(exp) { Some(v) => v, None => Self::MAX }
                }
                #[cfg_attr(silk_rustc, rustc_inherit_overflow_checks)]
                #[cfg_attr(silk_rustc, track_caller)]
                #[inline] pub const fn pow(self, exp: u32) -> Self {
                    if intrinsics::overflow_checks() {
                        match self.checked_pow(exp) {
                            Some(v) => v,
                            None => crate::panicking::panic("attempt to exponentiate with overflow"),
                        }
                    } else {
                        self.wrapping_pow(exp)
                    }
                }
                #[inline] pub const fn isqrt(self) -> Self {
                    if self < 2 { return self; }
                    let mut op = self;
                    let mut res: Self = 0;
                    let mut one: Self = 1 << ((($bits as u32) - 1 - self.leading_zeros()) & !1);
                    while one != 0 {
                        if op >= res + one {
                            op -= res + one;
                            res = (res >> 1) + one;
                        } else {
                            res >>= 1;
                        }
                        one >>= 2;
                    }
                    res
                }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn strict_add(self, rhs: Self) -> Self {
                    match self.checked_add(rhs) { Some(v) => v, None => crate::panicking::panic("attempt to add with overflow") }
                }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn strict_sub(self, rhs: Self) -> Self {
                    match self.checked_sub(rhs) { Some(v) => v, None => crate::panicking::panic("attempt to subtract with overflow") }
                }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn strict_mul(self, rhs: Self) -> Self {
                    match self.checked_mul(rhs) { Some(v) => v, None => crate::panicking::panic("attempt to multiply with overflow") }
                }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn strict_neg(self) -> Self {
                    match self.checked_neg() { Some(v) => v, None => crate::panicking::panic("attempt to negate with overflow") }
                }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn strict_shl(self, rhs: u32) -> Self {
                    match self.checked_shl(rhs) { Some(v) => v, None => crate::panicking::panic("attempt to shift left with overflow") }
                }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn strict_shr(self, rhs: u32) -> Self {
                    match self.checked_shr(rhs) { Some(v) => v, None => crate::panicking::panic("attempt to shift right with overflow") }
                }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn strict_pow(self, exp: u32) -> Self {
                    match self.checked_pow(exp) { Some(v) => v, None => crate::panicking::panic("attempt to multiply with overflow") }
                }
                #[inline] pub const unsafe fn unchecked_shl(self, rhs: u32) -> Self { self.wrapping_shl(rhs) }
                #[inline] pub const unsafe fn unchecked_shr(self, rhs: u32) -> Self { self.wrapping_shr(rhs) }
                #[inline] pub const fn unbounded_shl(self, rhs: u32) -> Self {
                    if rhs < ($bits as u32) { self << rhs } else { 0 }
                }
                #[inline] pub const fn isolate_highest_one(self) -> Self {
                    if self == 0 { 0 } else { (1 as Self) << (($bits as u32) - 1 - self.leading_zeros()) }
                }
                #[inline] pub const fn isolate_lowest_one(self) -> Self { self & self.wrapping_neg() }
                #[inline] pub const fn highest_one(self) -> Option<u32> {
                    if self == 0 { None } else { Some(($bits as u32) - 1 - self.leading_zeros()) }
                }
                #[inline] pub const fn lowest_one(self) -> Option<u32> {
                    if self == 0 { None } else { Some(self.trailing_zeros()) }
                }
                #[inline] #[rustc_promotable] pub const fn min_value() -> Self { Self::MIN }
                #[inline] #[rustc_promotable] pub const fn max_value() -> Self { Self::MAX }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn strict_div(self, rhs: Self) -> Self { self / rhs }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn strict_rem(self, rhs: Self) -> Self { self % rhs }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn strict_div_euclid(self, rhs: Self) -> Self { self / rhs }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn strict_rem_euclid(self, rhs: Self) -> Self { self % rhs }
                #[inline] pub const fn unbounded_shr(self, rhs: u32) -> Self {
                    if rhs < ($bits as u32) { self >> rhs } else { 0 }
                }
                #[inline] pub const fn bit_width(self) -> u32 { ($bits as u32) - self.leading_zeros() }
                #[inline] pub const fn cast_signed(self) -> $signed { self as $signed }
                #[inline] pub const fn checked_sub_signed(self, rhs: $signed) -> Option<Self> {
                    let (v, ov) = self.overflowing_sub_signed(rhs);
                    if ov { None } else { Some(v) }
                }
                #[inline] pub const fn checked_signed_diff(self, rhs: Self) -> Option<$signed> {
                    let v = self.wrapping_sub(rhs) as $signed;
                    if (self >= rhs) == (v >= 0) { Some(v) } else { None }
                }
                #[inline] pub const fn saturating_add_signed(self, rhs: $signed) -> Self {
                    let (v, ov) = self.overflowing_add_signed(rhs);
                    if !ov { v } else if rhs < 0 { 0 } else { Self::MAX }
                }
                #[inline] pub const fn saturating_sub_signed(self, rhs: $signed) -> Self {
                    let (v, ov) = self.overflowing_sub_signed(rhs);
                    if !ov { v } else if rhs < 0 { Self::MAX } else { 0 }
                }
                #[inline] pub const fn wrapping_sub_signed(self, rhs: $signed) -> Self { self.wrapping_sub(rhs as Self) }
                #[inline] pub const fn overflowing_add_signed(self, rhs: $signed) -> (Self, bool) {
                    let (v, ov) = self.overflowing_add(rhs as Self);
                    (v, ov ^ (rhs < 0))
                }
                #[inline] pub const fn overflowing_sub_signed(self, rhs: $signed) -> (Self, bool) {
                    let (v, ov) = self.overflowing_sub(rhs as Self);
                    (v, ov ^ (rhs < 0))
                }
                #[inline] pub const fn carrying_add(self, rhs: Self, carry: bool) -> (Self, bool) {
                    let (a, c1) = self.overflowing_add(rhs);
                    let (b, c2) = a.overflowing_add(carry as Self);
                    (b, c1 | c2)
                }
                #[inline] pub const fn borrowing_sub(self, rhs: Self, borrow: bool) -> (Self, bool) {
                    let (a, c1) = self.overflowing_sub(rhs);
                    let (b, c2) = a.overflowing_sub(borrow as Self);
                    (b, c1 | c2)
                }
                #[inline] pub const fn carrying_mul(self, rhs: Self, carry: Self) -> (Self, Self) {
                    self.carrying_mul_add(rhs, carry, 0)
                }
                #[inline] pub const fn carrying_mul_add(self, rhs: Self, carry: Self, add: Self) -> (Self, Self) {
                    // Schoolbook multiplication on half words, so that it also serves `u128`.
                    let half = ($bits as u32) / 2;
                    let mask: Self = Self::MAX >> half;
                    let (al, ah, bl, bh) = (self & mask, self >> half, rhs & mask, rhs >> half);
                    let ll = al * bl;
                    let lh = al * bh;
                    let hl = ah * bl;
                    let mid = (ll >> half) + (lh & mask) + (hl & mask);
                    let lo = (ll & mask) | (mid << half);
                    let hi = ah * bh + (lh >> half) + (hl >> half) + (mid >> half);
                    let (lo, c1) = lo.overflowing_add(carry);
                    let (lo, c2) = lo.overflowing_add(add);
                    (lo, hi + (c1 as Self) + (c2 as Self))
                }
                #[inline] pub const fn checked_next_multiple_of(self, rhs: Self) -> Option<Self> {
                    if rhs == 0 { return None; }
                    let r = self % rhs;
                    if r == 0 { Some(self) } else { self.checked_add(rhs - r) }
                }
                #[inline] pub const fn is_multiple_of(self, rhs: Self) -> bool {
                    if rhs == 0 { self == 0 } else { self % rhs == 0 }
                }
                #[inline] pub const fn midpoint(self, rhs: Self) -> Self { ((self ^ rhs) >> 1) + (self & rhs) }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn strict_add_signed(self, rhs: $signed) -> Self {
                    match self.checked_add_signed(rhs) { Some(v) => v, None => crate::panicking::panic("attempt to add with overflow") }
                }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn strict_sub_signed(self, rhs: $signed) -> Self {
                    match self.checked_sub_signed(rhs) { Some(v) => v, None => crate::panicking::panic("attempt to subtract with overflow") }
                }
                #[inline] pub const fn checked_neg(self) -> Option<Self> { if self == 0 { Some(0) } else { None } }
                #[inline] pub const fn overflowing_neg(self) -> (Self, bool) { (self.wrapping_neg(), self != 0) }
                #[inline] pub const fn overflowing_div(self, rhs: Self) -> (Self, bool) { (self / rhs, false) }
                #[inline] pub const fn overflowing_rem(self, rhs: Self) -> (Self, bool) { (self % rhs, false) }
                #[inline] pub const fn to_le(self) -> Self {
                    #[cfg(target_endian = "little")] { self }
                    #[cfg(target_endian = "big")] { self.swap_bytes() }
                }
                #[inline] pub const fn to_be(self) -> Self {
                    #[cfg(target_endian = "little")] { self.swap_bytes() }
                    #[cfg(target_endian = "big")] { self }
                }
                #[inline] pub const fn from_le(x: Self) -> Self { x.to_le() }
                #[inline] pub const fn from_be(x: Self) -> Self { x.to_be() }
                #[inline] pub const fn to_le_bytes(self) -> [u8; $bytes] { unsafe { mem::transmute(self.to_le()) } }
                #[inline] pub const fn to_be_bytes(self) -> [u8; $bytes] { unsafe { mem::transmute(self.to_be()) } }
                #[inline] pub const fn to_ne_bytes(self) -> [u8; $bytes] { unsafe { mem::transmute(self) } }
                #[inline] pub const fn from_le_bytes(bytes: [u8; $bytes]) -> Self { Self::from_le(unsafe { mem::transmute(bytes) }) }
                #[inline] pub const fn from_be_bytes(bytes: [u8; $bytes]) -> Self { Self::from_be(unsafe { mem::transmute(bytes) }) }
                #[inline] pub const fn from_ne_bytes(bytes: [u8; $bytes]) -> Self { unsafe { mem::transmute(bytes) } }
            }
        };
    }

    macro_rules! impl_int_methods {
        ($t:ty, $u:ty, $bits:expr, $bytes:expr) => {
            impl $t {
                pub const MIN: $t = ((1 as $u) << ($bits - 1)) as $t;
                pub const MAX: $t = !(((1 as $u) << ($bits - 1)) as $t);
                pub const BITS: u32 = $bits;

                #[inline]
                pub const fn from_str_radix(src: &str, radix: u32) -> Result<Self, crate::num::ParseIntError> {
                    if mem::size_of::<Self>() <= 8 {
                        let pos = Self::MAX as u64;
                        return match crate::num::parse_int::parse_u64(src, radix, true, pos + 1, pos) {
                            Ok(v) => Ok(v as $t),
                            Err(e) => Err(e),
                        };
                    }
                    let min_abs = (0 as $u).wrapping_sub(Self::MIN as $u) as u128;
                    match crate::num::parse_int::parse_signed_i128(src, radix, min_abs, Self::MAX as u128) {
                        Ok(v) => Ok(v as Self),
                        Err(e) => Err(e),
                    }
                }
                #[inline] pub const fn count_ones(self) -> u32 { (self as $u).count_ones() }
                #[inline] pub const fn count_zeros(self) -> u32 { (self as $u).count_zeros() }
                #[inline] pub const fn leading_zeros(self) -> u32 { (self as $u).leading_zeros() }
                #[inline] pub const fn trailing_zeros(self) -> u32 { (self as $u).trailing_zeros() }
                #[inline] pub const fn leading_ones(self) -> u32 { (self as $u).leading_ones() }
                #[inline] pub const fn trailing_ones(self) -> u32 { (self as $u).trailing_ones() }
                #[inline] pub const fn rotate_left(self, n: u32) -> Self { (self as $u).rotate_left(n) as Self }
                #[inline] pub const fn rotate_right(self, n: u32) -> Self { (self as $u).rotate_right(n) as Self }
                #[inline] pub const fn swap_bytes(self) -> Self { (self as $u).swap_bytes() as Self }
                #[inline] pub const fn reverse_bits(self) -> Self { (self as $u).reverse_bits() as Self }
                #[inline] pub const fn unsigned_abs(self) -> $u {
                    if self < 0 { (0 as $u).wrapping_sub(self as $u) } else { self as $u }
                }
                #[cfg_attr(silk_rustc, track_caller, rustc_inherit_overflow_checks)]
                #[inline] pub const fn abs(self) -> Self { if self < 0 { -self } else { self } }
                #[inline] pub const fn signum(self) -> Self { if self > 0 { 1 } else if self < 0 { -1 } else { 0 } }
                #[inline] pub const fn is_positive(self) -> bool { self > 0 }
                #[inline] pub const fn is_negative(self) -> bool { self < 0 }
                #[inline] pub const fn wrapping_add(self, rhs: Self) -> Self { intrinsics::wrapping_add(self, rhs) }
                #[inline] pub const fn wrapping_add_unsigned(self, rhs: $u) -> Self { (self as $u).wrapping_add(rhs) as Self }
                #[inline] pub const unsafe fn unchecked_add(self, rhs: Self) -> Self { intrinsics::unchecked_add(self, rhs) }
                #[inline] pub const unsafe fn unchecked_sub(self, rhs: Self) -> Self { intrinsics::unchecked_sub(self, rhs) }
                #[inline] pub const unsafe fn unchecked_mul(self, rhs: Self) -> Self { intrinsics::unchecked_mul(self, rhs) }
                #[inline] pub const fn wrapping_sub(self, rhs: Self) -> Self { intrinsics::wrapping_sub(self, rhs) }
                #[inline] pub const fn wrapping_sub_unsigned(self, rhs: $u) -> Self { (self as $u).wrapping_sub(rhs) as Self }
                #[inline] pub const fn wrapping_mul(self, rhs: Self) -> Self { intrinsics::wrapping_mul(self, rhs) }
                #[inline] pub const fn wrapping_div(self, rhs: Self) -> Self { self.overflowing_div(rhs).0 }
                #[inline] pub const fn wrapping_rem(self, rhs: Self) -> Self { self.overflowing_rem(rhs).0 }
                #[inline] pub const fn wrapping_neg(self) -> Self { (0 as Self).wrapping_sub(self) }
                #[inline] pub const fn wrapping_abs(self) -> Self { if self < 0 { self.wrapping_neg() } else { self } }
                #[inline] pub const fn wrapping_shl(self, rhs: u32) -> Self { self << (rhs & (($bits as u32) - 1)) }
                #[inline] pub const fn wrapping_shr(self, rhs: u32) -> Self { self >> (rhs & (($bits as u32) - 1)) }
                #[inline] pub const fn overflowing_add(self, rhs: Self) -> (Self, bool) { intrinsics::add_with_overflow(self, rhs) }
                #[inline] pub const fn overflowing_sub(self, rhs: Self) -> (Self, bool) { intrinsics::sub_with_overflow(self, rhs) }
                #[inline] pub const fn overflowing_mul(self, rhs: Self) -> (Self, bool) { intrinsics::mul_with_overflow(self, rhs) }
                #[inline] pub const fn overflowing_shl(self, rhs: u32) -> (Self, bool) { (self.wrapping_shl(rhs), rhs >= ($bits as u32)) }
                #[inline] pub const fn overflowing_shr(self, rhs: u32) -> (Self, bool) { (self.wrapping_shr(rhs), rhs >= ($bits as u32)) }
                #[inline] pub const fn overflowing_div(self, rhs: Self) -> (Self, bool) {
                    if self == Self::MIN && rhs == -1 { (Self::MIN, true) } else { (self / rhs, false) }
                }
                #[inline] pub const fn overflowing_rem(self, rhs: Self) -> (Self, bool) {
                    if self == Self::MIN && rhs == -1 { (0, true) } else { (self % rhs, false) }
                }
                #[inline] pub const fn overflowing_neg(self) -> (Self, bool) {
                    if self == Self::MIN { (Self::MIN, true) } else { (-self, false) }
                }
                #[inline] pub const fn checked_add(self, rhs: Self) -> Option<Self> {
                    let (v, ov) = self.overflowing_add(rhs);
                    if ov { None } else { Some(v) }
                }
                #[inline] pub const fn checked_sub(self, rhs: Self) -> Option<Self> {
                    let (v, ov) = self.overflowing_sub(rhs);
                    if ov { None } else { Some(v) }
                }
                #[inline] pub const fn checked_mul(self, rhs: Self) -> Option<Self> {
                    let (v, ov) = self.overflowing_mul(rhs);
                    if ov { None } else { Some(v) }
                }
                #[inline] pub const fn checked_shl(self, rhs: u32) -> Option<Self> {
                    if rhs >= ($bits as u32) { None } else { Some(self << rhs) }
                }
                #[inline] pub const fn checked_shr(self, rhs: u32) -> Option<Self> {
                    if rhs >= ($bits as u32) { None } else { Some(self >> rhs) }
                }
                #[inline] pub const fn checked_div(self, rhs: Self) -> Option<Self> {
                    if rhs == 0 || (self == Self::MIN && rhs == -1) { None } else { Some(self / rhs) }
                }
                #[inline] pub const fn checked_rem(self, rhs: Self) -> Option<Self> {
                    if rhs == 0 || (self == Self::MIN && rhs == -1) { None } else { Some(self % rhs) }
                }
                #[inline] pub const fn checked_neg(self) -> Option<Self> {
                    if self == Self::MIN { None } else { Some(-self) }
                }
                #[inline] pub const fn checked_abs(self) -> Option<Self> {
                    if self == Self::MIN { None } else { Some(self.abs()) }
                }
                #[inline] pub const fn checked_ilog2(self) -> Option<u32> {
                    if self <= 0 { None } else { (self as $u).checked_ilog2() }
                }
                #[inline] pub const fn checked_ilog10(self) -> Option<u32> {
                    if self <= 0 { None } else { (self as $u).checked_ilog10() }
                }
                #[inline] pub const fn checked_ilog(self, base: Self) -> Option<u32> {
                    if self <= 0 || base < 2 { None } else { (self as $u).checked_ilog(base as $u) }
                }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn ilog2(self) -> u32 {
                    match self.checked_ilog2() {
                        Some(v) => v,
                        None => crate::panicking::panic("argument of integer logarithm must be positive"),
                    }
                }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn ilog10(self) -> u32 {
                    match self.checked_ilog10() {
                        Some(v) => v,
                        None => crate::panicking::panic("argument of integer logarithm must be positive"),
                    }
                }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn ilog(self, base: Self) -> u32 {
                    if self <= 0 {
                        crate::panicking::panic("argument of integer logarithm must be positive");
                    }
                    if base < 2 {
                        crate::panicking::panic("base of integer logarithm must be at least 2");
                    }
                    match self.checked_ilog(base) {
                        Some(v) => v,
                        None => 0,
                    }
                }
                #[inline] pub const fn saturating_add(self, rhs: Self) -> Self { intrinsics::saturating_add(self, rhs) }
                #[inline] pub const fn saturating_sub(self, rhs: Self) -> Self { intrinsics::saturating_sub(self, rhs) }
                #[inline] pub const fn saturating_mul(self, rhs: Self) -> Self {
                    let (v, ov) = self.overflowing_mul(rhs);
                    if ov {
                        if (self ^ rhs) < 0 { Self::MIN } else { Self::MAX }
                    } else { v }
                }
                #[inline] pub const fn saturating_div(self, rhs: Self) -> Self {
                    if self == Self::MIN && rhs == -1 { Self::MAX } else { self / rhs }
                }
                #[inline] pub const fn saturating_neg(self) -> Self {
                    if self == Self::MIN { Self::MAX } else { -self }
                }
                #[inline] pub const fn saturating_abs(self) -> Self {
                    if self == Self::MIN { Self::MAX } else { self.abs() }
                }
                #[inline] pub const fn abs_diff(self, other: Self) -> $u {
                    if self < other {
                        (other as $u).wrapping_sub(self as $u)
                    } else {
                        (self as $u).wrapping_sub(other as $u)
                    }
                }
                #[inline] pub const fn min(self, other: Self) -> Self { if self < other { self } else { other } }
                #[inline] pub const fn max(self, other: Self) -> Self { if self > other { self } else { other } }
                #[track_caller] #[inline] pub const fn clamp(self, min: Self, max: Self) -> Self {
                    if min > max { crate::panicking::clamp_failed(&min, &max, ""); }
                    if self < min { min } else if self > max { max } else { self }
                }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn strict_add(self, rhs: Self) -> Self {
                    match self.checked_add(rhs) { Some(v) => v, None => crate::panicking::panic("attempt to add with overflow") }
                }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn strict_sub(self, rhs: Self) -> Self {
                    match self.checked_sub(rhs) { Some(v) => v, None => crate::panicking::panic("attempt to subtract with overflow") }
                }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn strict_mul(self, rhs: Self) -> Self {
                    match self.checked_mul(rhs) { Some(v) => v, None => crate::panicking::panic("attempt to multiply with overflow") }
                }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn strict_neg(self) -> Self {
                    match self.checked_neg() { Some(v) => v, None => crate::panicking::panic("attempt to negate with overflow") }
                }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn strict_shl(self, rhs: u32) -> Self {
                    match self.checked_shl(rhs) { Some(v) => v, None => crate::panicking::panic("attempt to shift left with overflow") }
                }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn strict_shr(self, rhs: u32) -> Self {
                    match self.checked_shr(rhs) { Some(v) => v, None => crate::panicking::panic("attempt to shift right with overflow") }
                }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn strict_pow(self, exp: u32) -> Self {
                    match self.checked_pow(exp) { Some(v) => v, None => crate::panicking::panic("attempt to multiply with overflow") }
                }
                #[inline] pub const unsafe fn unchecked_shl(self, rhs: u32) -> Self { self.wrapping_shl(rhs) }
                #[inline] pub const unsafe fn unchecked_shr(self, rhs: u32) -> Self { self.wrapping_shr(rhs) }
                #[inline] pub const fn unbounded_shl(self, rhs: u32) -> Self {
                    if rhs < ($bits as u32) { self << rhs } else { 0 }
                }
                #[inline] pub const fn isolate_highest_one(self) -> Self {
                    if self == 0 { 0 } else { (1 as Self) << (($bits as u32) - 1 - self.leading_zeros()) }
                }
                #[inline] pub const fn isolate_lowest_one(self) -> Self { self & self.wrapping_neg() }
                #[inline] pub const fn highest_one(self) -> Option<u32> {
                    if self == 0 { None } else { Some(($bits as u32) - 1 - self.leading_zeros()) }
                }
                #[inline] pub const fn lowest_one(self) -> Option<u32> {
                    if self == 0 { None } else { Some(self.trailing_zeros()) }
                }
                #[inline] #[rustc_promotable] pub const fn min_value() -> Self { Self::MIN }
                #[inline] #[rustc_promotable] pub const fn max_value() -> Self { Self::MAX }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn strict_div(self, rhs: Self) -> Self {
                    if self == Self::MIN && rhs == -1 { crate::panicking::panic("attempt to divide with overflow") }
                    self.wrapping_div(rhs)
                }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn strict_div_euclid(self, rhs: Self) -> Self {
                    if self == Self::MIN && rhs == -1 { crate::panicking::panic("attempt to divide with overflow") }
                    self.wrapping_div_euclid(rhs)
                }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn strict_rem(self, rhs: Self) -> Self {
                    if self == Self::MIN && rhs == -1 { crate::panicking::panic("attempt to calculate the remainder with overflow") }
                    self.wrapping_rem(rhs)
                }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn strict_rem_euclid(self, rhs: Self) -> Self {
                    if self == Self::MIN && rhs == -1 { crate::panicking::panic("attempt to calculate the remainder with overflow") }
                    self.wrapping_rem_euclid(rhs)
                }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn strict_abs(self) -> Self {
                    match self.checked_abs() { Some(v) => v, None => crate::panicking::panic("attempt to negate with overflow") }
                }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn strict_add_unsigned(self, rhs: $u) -> Self {
                    match self.checked_add_unsigned(rhs) { Some(v) => v, None => crate::panicking::panic("attempt to add with overflow") }
                }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn strict_sub_unsigned(self, rhs: $u) -> Self {
                    match self.checked_sub_unsigned(rhs) { Some(v) => v, None => crate::panicking::panic("attempt to subtract with overflow") }
                }
                #[inline] pub const fn unbounded_shr(self, rhs: u32) -> Self {
                    if rhs < ($bits as u32) { self >> rhs } else { self >> ($bits - 1) }
                }
                #[inline] pub const fn cast_unsigned(self) -> $u { self as $u }
                #[inline] pub const unsafe fn unchecked_neg(self) -> Self { self.wrapping_neg() }
                #[inline] pub const fn overflowing_abs(self) -> (Self, bool) { (self.wrapping_abs(), self == Self::MIN) }
                #[inline] pub const fn overflowing_add_unsigned(self, rhs: $u) -> (Self, bool) {
                    let r = rhs as Self;
                    let (v, ov) = self.overflowing_add(r);
                    (v, ov ^ (r < 0))
                }
                #[inline] pub const fn overflowing_sub_unsigned(self, rhs: $u) -> (Self, bool) {
                    let r = rhs as Self;
                    let (v, ov) = self.overflowing_sub(r);
                    (v, ov ^ (r < 0))
                }
                #[inline] pub const fn checked_add_unsigned(self, rhs: $u) -> Option<Self> {
                    let (v, ov) = self.overflowing_add_unsigned(rhs);
                    if ov { None } else { Some(v) }
                }
                #[inline] pub const fn checked_sub_unsigned(self, rhs: $u) -> Option<Self> {
                    let (v, ov) = self.overflowing_sub_unsigned(rhs);
                    if ov { None } else { Some(v) }
                }
                #[inline] pub const fn saturating_add_unsigned(self, rhs: $u) -> Self {
                    match self.checked_add_unsigned(rhs) { Some(v) => v, None => Self::MAX }
                }
                #[inline] pub const fn saturating_sub_unsigned(self, rhs: $u) -> Self {
                    match self.checked_sub_unsigned(rhs) { Some(v) => v, None => Self::MIN }
                }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn overflowing_div_euclid(self, rhs: Self) -> (Self, bool) {
                    if self == Self::MIN && rhs == -1 { (self, true) } else { (self.div_euclid(rhs), false) }
                }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn overflowing_rem_euclid(self, rhs: Self) -> (Self, bool) {
                    if rhs == -1 { (0, self == Self::MIN) } else { (self.rem_euclid(rhs), false) }
                }
                #[inline] pub const fn midpoint(self, rhs: Self) -> Self {
                    // The floor of the mean, moved up by one when a negative sum was odd: rounds towards zero.
                    let t = ((self ^ rhs) >> 1) + (self & rhs);
                    if t < 0 && ((self ^ rhs) & 1) != 0 { t + 1 } else { t }
                }
                #[inline] pub const fn to_le(self) -> Self { (self as $u).to_le() as Self }
                #[inline] pub const fn to_be(self) -> Self { (self as $u).to_be() as Self }
                #[inline] pub const fn from_le(x: Self) -> Self { x.to_le() }
                #[inline] pub const fn from_be(x: Self) -> Self { x.to_be() }
                #[inline] pub const fn to_le_bytes(self) -> [u8; $bytes] { (self as $u).to_le_bytes() }
                #[inline] pub const fn to_be_bytes(self) -> [u8; $bytes] { (self as $u).to_be_bytes() }
                #[inline] pub const fn to_ne_bytes(self) -> [u8; $bytes] { (self as $u).to_ne_bytes() }
                #[inline] pub const fn from_le_bytes(bytes: [u8; $bytes]) -> Self { <$u>::from_le_bytes(bytes) as Self }
                #[inline] pub const fn from_be_bytes(bytes: [u8; $bytes]) -> Self { <$u>::from_be_bytes(bytes) as Self }
                #[inline] pub const fn from_ne_bytes(bytes: [u8; $bytes]) -> Self { <$u>::from_ne_bytes(bytes) as Self }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn div_euclid(self, rhs: Self) -> Self {
                    let q = self / rhs;
                    if self % rhs < 0 {
                        if rhs > 0 { q - 1 } else { q + 1 }
                    } else { q }
                }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn rem_euclid(self, rhs: Self) -> Self {
                    let r = self % rhs;
                    if r < 0 {
                        if rhs < 0 { r - rhs } else { r + rhs }
                    } else { r }
                }
                #[inline] pub const fn checked_div_euclid(self, rhs: Self) -> Option<Self> {
                    if rhs == 0 || (self == Self::MIN && rhs == -1) { None } else { Some(self.div_euclid(rhs)) }
                }
                #[inline] pub const fn checked_rem_euclid(self, rhs: Self) -> Option<Self> {
                    if rhs == 0 || (self == Self::MIN && rhs == -1) { None } else { Some(self.rem_euclid(rhs)) }
                }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn wrapping_div_euclid(self, rhs: Self) -> Self {
                    if self == Self::MIN && rhs == -1 { Self::MIN } else { self.div_euclid(rhs) }
                }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn wrapping_rem_euclid(self, rhs: Self) -> Self {
                    if self == Self::MIN && rhs == -1 { 0 } else { self.rem_euclid(rhs) }
                }
                #[inline] pub const fn checked_pow(self, mut exp: u32) -> Option<Self> {
                    if exp == 0 { return Some(1); }
                    let mut base = self;
                    let mut acc: Self = 1;
                    loop {
                        if (exp & 1) == 1 {
                            acc = match acc.checked_mul(base) { Some(v) => v, None => return None };
                            if exp == 1 { return Some(acc); }
                        }
                        exp /= 2;
                        base = match base.checked_mul(base) { Some(v) => v, None => return None };
                    }
                }
                #[inline] pub const fn overflowing_pow(self, mut exp: u32) -> (Self, bool) {
                    if exp == 0 { return (1, false); }
                    let mut base = self;
                    let mut acc: Self = 1;
                    let mut overflown = false;
                    loop {
                        if (exp & 1) == 1 {
                            let r = acc.overflowing_mul(base);
                            acc = r.0;
                            overflown |= r.1;
                            if exp == 1 { return (acc, overflown); }
                        }
                        exp /= 2;
                        let r = base.overflowing_mul(base);
                        base = r.0;
                        overflown |= r.1;
                    }
                }
                #[inline] pub const fn wrapping_pow(self, exp: u32) -> Self { self.overflowing_pow(exp).0 }
                #[inline] pub const fn saturating_pow(self, exp: u32) -> Self {
                    match self.checked_pow(exp) {
                        Some(v) => v,
                        None => if self < 0 && exp % 2 == 1 { Self::MIN } else { Self::MAX },
                    }
                }
                #[cfg_attr(silk_rustc, rustc_inherit_overflow_checks)]
                #[cfg_attr(silk_rustc, track_caller)]
                #[inline] pub const fn pow(self, exp: u32) -> Self {
                    if intrinsics::overflow_checks() {
                        match self.checked_pow(exp) {
                            Some(v) => v,
                            None => crate::panicking::panic("attempt to exponentiate with overflow"),
                        }
                    } else {
                        self.wrapping_pow(exp)
                    }
                }
                #[inline] pub const fn checked_isqrt(self) -> Option<Self> {
                    if self < 0 { None } else { Some((self as $u).isqrt() as Self) }
                }
                #[cfg_attr(silk_rustc, track_caller)] #[inline] pub const fn isqrt(self) -> Self {
                    match self.checked_isqrt() {
                        Some(v) => v,
                        None => crate::panicking::panic("argument of integer square root cannot be negative"),
                    }
                }
            }
        };
    }

    impl_uint_methods!(u8, i8, 8, 1);
    impl_uint_methods!(u16, i16, 16, 2);
    impl_uint_methods!(u32, i32, 32, 4);
    impl_uint_methods!(u64, i64, 64, 8);
    impl_uint_methods!(u128, i128, 128, 16);
    #[cfg(target_pointer_width = "64")]
    impl_uint_methods!(usize, isize, 64, 8);
    #[cfg(target_pointer_width = "32")]
    impl_uint_methods!(usize, isize, 32, 4);

    impl_int_methods!(i8, u8, 8, 1);
    impl_int_methods!(i16, u16, 16, 2);
    impl_int_methods!(i32, u32, 32, 4);
    impl_int_methods!(i64, u64, 64, 8);
    impl_int_methods!(i128, u128, 128, 16);
    #[cfg(target_pointer_width = "64")]
    impl_int_methods!(isize, usize, 64, 8);
    #[cfg(target_pointer_width = "32")]
    impl_int_methods!(isize, usize, 32, 4);

    // Byte slice `[u8]` ASCII convenience methods
    impl [u8] {
        #[inline]
        pub const fn is_ascii(&self) -> bool {
            let mut i = 0;
            while i < self.len() {
                if self[i] >= 0x80 { return false; }
                i += 1;
            }
            true
        }
        #[inline]
        pub const fn eq_ignore_ascii_case(&self, other: &[u8]) -> bool {
            if self.len() != other.len() { return false; }
            let mut i = 0;
            while i < self.len() {
                if self[i].to_ascii_lowercase() != other[i].to_ascii_lowercase() { return false; }
                i += 1;
            }
            true
        }
    }

    impl u8 {
        #[inline] pub const fn is_ascii(&self) -> bool { *self <= 0x7f }
        #[inline] pub const fn is_ascii_alphabetic(&self) -> bool {
            (*self >= b'a' && *self <= b'z') || (*self >= b'A' && *self <= b'Z')
        }
        #[inline] pub const fn is_ascii_lowercase(&self) -> bool { *self >= b'a' && *self <= b'z' }
        #[inline] pub const fn is_ascii_uppercase(&self) -> bool { *self >= b'A' && *self <= b'Z' }
        #[inline] pub const fn is_ascii_digit(&self) -> bool { *self >= b'0' && *self <= b'9' }
        #[inline] pub const fn is_ascii_alphanumeric(&self) -> bool {
            self.is_ascii_alphabetic() || self.is_ascii_digit()
        }
        #[inline] pub const fn is_ascii_hexdigit(&self) -> bool {
            (*self >= b'0' && *self <= b'9')
                || (*self >= b'a' && *self <= b'f')
                || (*self >= b'A' && *self <= b'F')
        }
        #[inline] pub const fn is_ascii_whitespace(&self) -> bool {
            matches!(*self, b' ' | b'\t' | b'\n' | b'\r' | 0x0c)
        }
        #[inline] pub const fn is_ascii_control(&self) -> bool { *self < 0x20 || *self == 0x7f }
        #[inline] pub const fn to_ascii_lowercase(&self) -> u8 {
            if *self >= b'A' && *self <= b'Z' { *self + 32 } else { *self }
        }
        #[inline] pub const fn to_ascii_uppercase(&self) -> u8 {
            if *self >= b'a' && *self <= b'z' { *self - 32 } else { *self }
        }
        #[inline] pub const fn is_ascii_punctuation(&self) -> bool {
            self.is_ascii_graphic() && !self.is_ascii_alphanumeric()
        }
        #[inline] pub const fn is_ascii_graphic(&self) -> bool { *self > b' ' && *self < 0x7f }
        #[inline] pub fn escape_ascii(self) -> crate::ascii::EscapeDefault { crate::ascii::escape_default(self) }
        #[inline] pub const fn make_ascii_lowercase(&mut self) { *self = self.to_ascii_lowercase(); }
        #[inline] pub const fn make_ascii_uppercase(&mut self) { *self = self.to_ascii_uppercase(); }
        #[inline] pub const fn eq_ignore_ascii_case(&self, other: &u8) -> bool {
            self.to_ascii_lowercase() == other.to_ascii_lowercase()
        }
    }

    // Float inherent methods & trait impls
    impl Copy for f32 {}
    impl Clone for f32 { #[inline] fn clone(&self) -> Self { *self } }
    impl Default for f32 { #[inline] fn default() -> Self { 0.0 } }
    impl PartialEq for f32 { #[inline] fn eq(&self, other: &f32) -> bool { *self == *other } }
    impl PartialOrd for f32 {
        #[inline]
        fn partial_cmp(&self, other: &f32) -> Option<Ordering> {
            if *self < *other { Some(Ordering::Less) }
            else if *self > *other { Some(Ordering::Greater) }
            else if *self == *other { Some(Ordering::Equal) }
            else { None }
        }
    }
    impl Add for f32 { type Output = f32; #[inline] fn add(self, r: f32) -> f32 { self + r } }
    impl Sub for f32 { type Output = f32; #[inline] fn sub(self, r: f32) -> f32 { self - r } }
    impl Mul for f32 { type Output = f32; #[inline] fn mul(self, r: f32) -> f32 { self * r } }
    impl Div for f32 { type Output = f32; #[inline] fn div(self, r: f32) -> f32 { self / r } }
    impl Rem for f32 { type Output = f32; #[inline] fn rem(self, r: f32) -> f32 { self % r } }
    impl Neg for f32 { type Output = f32; #[inline] fn neg(self) -> f32 { -self } }
    impl AddAssign for f32 { #[inline] fn add_assign(&mut self, r: f32) { *self += r; } }
    impl SubAssign for f32 { #[inline] fn sub_assign(&mut self, r: f32) { *self -= r; } }
    impl MulAssign for f32 { #[inline] fn mul_assign(&mut self, r: f32) { *self *= r; } }
    impl DivAssign for f32 { #[inline] fn div_assign(&mut self, r: f32) { *self /= r; } }
    impl RemAssign for f32 { #[inline] fn rem_assign(&mut self, r: f32) { *self %= r; } }

    impl f32 {
        pub const NAN: f32 = super::f32::NAN;
        pub const INFINITY: f32 = super::f32::INFINITY;
        pub const NEG_INFINITY: f32 = super::f32::NEG_INFINITY;
        pub const MIN: f32 = super::f32::MIN;
        pub const MAX: f32 = super::f32::MAX;
        pub const MIN_POSITIVE: f32 = super::f32::MIN_POSITIVE;
        pub const EPSILON: f32 = super::f32::EPSILON;
        pub const RADIX: u32 = 2;
        pub const MANTISSA_DIGITS: u32 = 24;
        pub const DIGITS: u32 = 6;
        pub const MIN_EXP: i32 = -125;
        pub const MAX_EXP: i32 = 128;
        pub const MIN_10_EXP: i32 = -37;
        pub const MAX_10_EXP: i32 = 38;

        #[inline] pub const fn next_up(self) -> f32 {
            let bits = self.to_bits();
            if self.is_nan() || bits == Self::INFINITY.to_bits() { return self; }
            if self == 0.0 { return Self::from_bits(1); }
            Self::from_bits(if self > 0.0 { bits + 1 } else { bits - 1 })
        }
        #[inline] pub const fn next_down(self) -> f32 { -((-self).next_up()) }
        #[inline] pub const fn midpoint(self, other: f32) -> f32 { ((self as f64 + other as f64) / 2.0) as f32 }
        #[inline] pub const fn algebraic_add(self, rhs: f32) -> f32 { self + rhs }
        #[inline] pub const fn algebraic_sub(self, rhs: f32) -> f32 { self - rhs }
        #[inline] pub const fn algebraic_mul(self, rhs: f32) -> f32 { self * rhs }
        #[inline] pub const fn algebraic_div(self, rhs: f32) -> f32 { self / rhs }
        #[inline] pub const fn algebraic_rem(self, rhs: f32) -> f32 { self % rhs }

        #[inline] pub const fn to_bits(self) -> u32 { unsafe { mem::transmute(self) } }
        #[inline]
        pub unsafe fn to_int_unchecked<Int>(self) -> Int
        where
            Self: crate::convert::FloatToInt<Int>,
        {
            unsafe { crate::convert::FloatToInt::<Int>::to_int_unchecked(self) }
        }
        #[inline] pub const fn from_bits(v: u32) -> f32 { unsafe { mem::transmute(v) } }
        #[inline] pub const fn to_le_bytes(self) -> [u8; 4] { self.to_bits().to_le_bytes() }
        #[inline] pub const fn to_be_bytes(self) -> [u8; 4] { self.to_bits().to_be_bytes() }
        #[inline] pub const fn to_ne_bytes(self) -> [u8; 4] { self.to_bits().to_ne_bytes() }
        #[inline] pub const fn from_le_bytes(b: [u8; 4]) -> f32 { Self::from_bits(u32::from_le_bytes(b)) }
        #[inline] pub const fn from_be_bytes(b: [u8; 4]) -> f32 { Self::from_bits(u32::from_be_bytes(b)) }
        #[inline] pub const fn from_ne_bytes(b: [u8; 4]) -> f32 { Self::from_bits(u32::from_ne_bytes(b)) }
        #[inline] pub const fn is_nan(self) -> bool { self != self }
        #[inline] pub const fn is_infinite(self) -> bool { (self.to_bits() & 0x7fff_ffff) == 0x7f80_0000 }
        #[inline] pub const fn is_finite(self) -> bool { (self.to_bits() & 0x7f80_0000) != 0x7f80_0000 }
        #[inline] pub const fn is_subnormal(self) -> bool { matches!(self.classify(), FpCategory::Subnormal) }
        #[inline] pub const fn is_normal(self) -> bool { matches!(self.classify(), FpCategory::Normal) }
        #[inline] pub const fn classify(self) -> FpCategory { f32_classify(self) }
        #[inline] pub const fn is_sign_positive(self) -> bool { (self.to_bits() & 0x8000_0000) == 0 }
        #[inline] pub const fn is_sign_negative(self) -> bool { (self.to_bits() & 0x8000_0000) != 0 }
        #[inline] pub const fn abs(self) -> f32 { f32_abs(self) }
        #[inline] pub const fn signum(self) -> f32 { f32_signum(self) }
        #[inline] pub const fn copysign(self, sign: f32) -> f32 { f32_copysign(self, sign) }
        #[inline] pub const fn floor(self) -> f32 { f32_floor(self) }
        #[inline] pub const fn ceil(self) -> f32 { f32_ceil(self) }
        #[inline] pub const fn trunc(self) -> f32 { f32_trunc(self) }
        #[inline] pub const fn fract(self) -> f32 { self - self.trunc() }
        #[inline] pub const fn round(self) -> f32 { f32_round(self) }
        #[inline] pub const fn round_ties_even(self) -> f32 { f32_round_ties_even(self) }
        #[inline] pub const fn sqrt(self) -> f32 { f32_sqrt(self) }
        #[inline] pub fn powi(self, n: i32) -> f32 { f32_powi(self, n) }
        #[inline] pub const fn min(self, other: f32) -> f32 { if self.is_nan() { other } else if other.is_nan() { self } else if self < other { self } else { other } }
        #[inline] pub const fn max(self, other: f32) -> f32 { if self.is_nan() { other } else if other.is_nan() { self } else if self > other { self } else { other } }
        #[inline] pub const fn clamp(self, min: f32, max: f32) -> f32 {
            if !(min <= max) { crate::panicking::clamp_failed(&min, &max, ", or either was NaN"); }
            if self < min { min } else if self > max { max } else { self }
        }
        #[inline] pub const fn total_cmp(&self, other: &f32) -> Ordering { f32_total_cmp(*self, *other) }
        #[inline] pub const fn to_radians(self) -> f32 { self * (super::f32::consts::PI / 180.0) }
        #[inline] pub const fn to_degrees(self) -> f32 { self * (180.0 / super::f32::consts::PI) }
        #[inline] pub const fn recip(self) -> f32 { 1.0 / self }
    }

    impl Copy for f64 {}
    impl Clone for f64 { #[inline] fn clone(&self) -> Self { *self } }
    impl Default for f64 { #[inline] fn default() -> Self { 0.0 } }
    impl PartialEq for f64 { #[inline] fn eq(&self, other: &f64) -> bool { *self == *other } }
    impl PartialOrd for f64 {
        #[inline]
        fn partial_cmp(&self, other: &f64) -> Option<Ordering> {
            if *self < *other { Some(Ordering::Less) }
            else if *self > *other { Some(Ordering::Greater) }
            else if *self == *other { Some(Ordering::Equal) }
            else { None }
        }
    }
    impl Add for f64 { type Output = f64; #[inline] fn add(self, r: f64) -> f64 { self + r } }
    impl Sub for f64 { type Output = f64; #[inline] fn sub(self, r: f64) -> f64 { self - r } }
    impl Mul for f64 { type Output = f64; #[inline] fn mul(self, r: f64) -> f64 { self * r } }
    impl Div for f64 { type Output = f64; #[inline] fn div(self, r: f64) -> f64 { self / r } }
    impl Rem for f64 { type Output = f64; #[inline] fn rem(self, r: f64) -> f64 { self % r } }
    impl Neg for f64 { type Output = f64; #[inline] fn neg(self) -> f64 { -self } }
    impl AddAssign for f64 { #[inline] fn add_assign(&mut self, r: f64) { *self += r; } }
    impl SubAssign for f64 { #[inline] fn sub_assign(&mut self, r: f64) { *self -= r; } }
    impl MulAssign for f64 { #[inline] fn mul_assign(&mut self, r: f64) { *self *= r; } }
    impl DivAssign for f64 { #[inline] fn div_assign(&mut self, r: f64) { *self /= r; } }
    impl RemAssign for f64 { #[inline] fn rem_assign(&mut self, r: f64) { *self %= r; } }

    impl f64 {
        pub const NAN: f64 = super::f64::NAN;
        pub const INFINITY: f64 = super::f64::INFINITY;
        pub const NEG_INFINITY: f64 = super::f64::NEG_INFINITY;
        pub const MIN: f64 = super::f64::MIN;
        pub const MAX: f64 = super::f64::MAX;
        pub const MIN_POSITIVE: f64 = super::f64::MIN_POSITIVE;
        pub const EPSILON: f64 = super::f64::EPSILON;
        pub const RADIX: u32 = 2;
        pub const MANTISSA_DIGITS: u32 = 53;
        pub const DIGITS: u32 = 15;
        pub const MIN_EXP: i32 = -1021;
        pub const MAX_EXP: i32 = 1024;
        pub const MIN_10_EXP: i32 = -307;
        pub const MAX_10_EXP: i32 = 308;

        #[inline] pub const fn next_up(self) -> f64 {
            let bits = self.to_bits();
            if self.is_nan() || bits == Self::INFINITY.to_bits() { return self; }
            if self == 0.0 { return Self::from_bits(1); }
            Self::from_bits(if self > 0.0 { bits + 1 } else { bits - 1 })
        }
        #[inline] pub const fn next_down(self) -> f64 { -((-self).next_up()) }
        #[inline] pub const fn midpoint(self, other: f64) -> f64 {
            // Halving first loses bits only for subnormal operands; adding first overflows only for huge ones.
            const LO: f64 = f64::MIN_POSITIVE * 2.0;
            const HI: f64 = f64::MAX / 2.0;
            let (a, b) = (self, other);
            if a.abs() <= HI && b.abs() <= HI {
                (a + b) / 2.0
            } else if a.abs() < LO {
                a + b / 2.0
            } else if b.abs() < LO {
                a / 2.0 + b
            } else {
                a / 2.0 + b / 2.0
            }
        }
        #[inline] pub const fn algebraic_add(self, rhs: f64) -> f64 { self + rhs }
        #[inline] pub const fn algebraic_sub(self, rhs: f64) -> f64 { self - rhs }
        #[inline] pub const fn algebraic_mul(self, rhs: f64) -> f64 { self * rhs }
        #[inline] pub const fn algebraic_div(self, rhs: f64) -> f64 { self / rhs }
        #[inline] pub const fn algebraic_rem(self, rhs: f64) -> f64 { self % rhs }

        #[inline] pub const fn to_bits(self) -> u64 { unsafe { mem::transmute(self) } }
        #[inline]
        pub unsafe fn to_int_unchecked<Int>(self) -> Int
        where
            Self: crate::convert::FloatToInt<Int>,
        {
            unsafe { crate::convert::FloatToInt::<Int>::to_int_unchecked(self) }
        }
        #[inline] pub const fn from_bits(v: u64) -> f64 { unsafe { mem::transmute(v) } }
        #[inline] pub const fn to_le_bytes(self) -> [u8; 8] { self.to_bits().to_le_bytes() }
        #[inline] pub const fn to_be_bytes(self) -> [u8; 8] { self.to_bits().to_be_bytes() }
        #[inline] pub const fn to_ne_bytes(self) -> [u8; 8] { self.to_bits().to_ne_bytes() }
        #[inline] pub const fn from_le_bytes(b: [u8; 8]) -> f64 { Self::from_bits(u64::from_le_bytes(b)) }
        #[inline] pub const fn from_be_bytes(b: [u8; 8]) -> f64 { Self::from_bits(u64::from_be_bytes(b)) }
        #[inline] pub const fn from_ne_bytes(b: [u8; 8]) -> f64 { Self::from_bits(u64::from_ne_bytes(b)) }
        #[inline] pub const fn is_nan(self) -> bool { self != self }
        #[inline] pub const fn is_infinite(self) -> bool { (self.to_bits() & 0x7fff_ffff_ffff_ffff) == 0x7ff0_0000_0000_0000 }
        #[inline] pub const fn is_finite(self) -> bool { (self.to_bits() & 0x7ff0_0000_0000_0000) != 0x7ff0_0000_0000_0000 }
        #[inline] pub const fn is_subnormal(self) -> bool { matches!(self.classify(), FpCategory::Subnormal) }
        #[inline] pub const fn is_normal(self) -> bool { matches!(self.classify(), FpCategory::Normal) }
        #[inline] pub const fn classify(self) -> FpCategory { f64_classify(self) }
        #[inline] pub const fn is_sign_positive(self) -> bool { (self.to_bits() & 0x8000_0000_0000_0000) == 0 }
        #[inline] pub const fn is_sign_negative(self) -> bool { (self.to_bits() & 0x8000_0000_0000_0000) != 0 }
        #[inline] pub const fn abs(self) -> f64 { f64_abs(self) }
        #[inline] pub const fn signum(self) -> f64 { f64_signum(self) }
        #[inline] pub const fn copysign(self, sign: f64) -> f64 { f64_copysign(self, sign) }
        #[inline] pub const fn floor(self) -> f64 { f64_floor(self) }
        #[inline] pub const fn ceil(self) -> f64 { f64_ceil(self) }
        #[inline] pub const fn trunc(self) -> f64 { f64_trunc(self) }
        #[inline] pub const fn fract(self) -> f64 { self - self.trunc() }
        #[inline] pub const fn round(self) -> f64 { f64_round(self) }
        #[inline] pub const fn round_ties_even(self) -> f64 { f64_round_ties_even(self) }
        #[inline] pub const fn sqrt(self) -> f64 { f64_sqrt(self) }
        #[inline] pub fn powi(self, n: i32) -> f64 { f64_powi(self, n) }
        #[inline] pub const fn min(self, other: f64) -> f64 { if self.is_nan() { other } else if other.is_nan() { self } else if self < other { self } else { other } }
        #[inline] pub const fn max(self, other: f64) -> f64 { if self.is_nan() { other } else if other.is_nan() { self } else if self > other { self } else { other } }
        #[inline] pub const fn clamp(self, min: f64, max: f64) -> f64 {
            if !(min <= max) { crate::panicking::clamp_failed(&min, &max, ", or either was NaN"); }
            if self < min { min } else if self > max { max } else { self }
        }
        #[inline] pub const fn total_cmp(&self, other: &f64) -> Ordering { f64_total_cmp(*self, *other) }
        #[inline] pub const fn to_radians(self) -> f64 { self * (super::f64::consts::PI / 180.0) }
        #[inline] pub const fn to_degrees(self) -> f64 { self * (180.0 / super::f64::consts::PI) }
        #[inline] pub const fn recip(self) -> f64 { 1.0 / self }
    }

    // Raw pointer inherent methods
    macro_rules! ptr_common_methods {
        (*$m:ident, $set_data:ident, $deref:ident) => {
            impl<T: ?Sized> *$m T {
                #[inline] pub fn expose_provenance(self) -> usize { self as *const u8 as usize }
                #[inline] pub fn with_addr(self, addr: usize) -> Self {
                    let diff = (addr as isize).wrapping_sub(self.addr() as isize);
                    self.wrapping_byte_offset(diff)
                }
                #[inline] pub fn map_addr<F: crate::ops::FnOnce(usize) -> usize>(self, f: F) -> Self { self.with_addr(f(self.addr())) }
                #[inline] pub const unsafe fn byte_offset(self, count: isize) -> Self {
                    crate::ptr::$set_data(self, (self as *$m u8).offset(count))
                }
                #[inline] pub const unsafe fn byte_add(self, count: usize) -> Self { self.byte_offset(count as isize) }
                #[inline] pub const unsafe fn byte_sub(self, count: usize) -> Self { self.byte_offset((count as isize).wrapping_neg()) }
                #[inline] pub const fn wrapping_byte_offset(self, count: isize) -> Self {
                    crate::ptr::$set_data(self, (self as *$m u8).wrapping_offset(count))
                }
                #[inline] pub const fn wrapping_byte_add(self, count: usize) -> Self { self.wrapping_byte_offset(count as isize) }
                #[inline] pub const fn wrapping_byte_sub(self, count: usize) -> Self { self.wrapping_byte_offset((count as isize).wrapping_neg()) }
            }
            impl<T> *$m T {
                #[inline] pub fn align_offset(self, align: usize) -> usize {
                    if !align.is_power_of_two() { crate::panicking::panic("align_offset: align is not a power-of-two"); }
                    crate::ptr::align_offset(self as usize, mem::size_of::<T>(), align)
                }
                #[inline] pub fn is_aligned(self) -> bool { (self as usize) % mem::align_of::<T>() == 0 }
            }
        };
    }
    impl<T: ?Sized> *const T {
        #[inline] pub const fn is_null(self) -> bool { self as *const u8 == 0 as *const u8 }
        #[inline] pub const fn cast<U>(self) -> *const U { self as *const U }
        #[inline] pub const fn cast_mut(self) -> *mut T { self as *mut T }
        #[inline] pub const unsafe fn as_ref<'a>(self) -> Option<&'a T> {
            if self.is_null() { None } else { Some(&*self) }
        }
        #[inline] pub const fn addr(self) -> usize { self as *const u8 as usize }
        #[inline] pub const unsafe fn as_ref_unchecked<'a>(self) -> &'a T { &*self }
        #[inline] pub const unsafe fn byte_offset_from<U: ?Sized>(self, origin: *const U) -> isize {
            (self as *const u8).offset_from(origin as *const u8)
        }
        #[inline] pub const unsafe fn byte_offset_from_unsigned<U: ?Sized>(self, origin: *const U) -> usize {
            self.byte_offset_from(origin) as usize
        }
    }

    ptr_common_methods!(*const, set_data, as_ref_unchecked);

    impl<T> *const [T] {
        #[inline] pub const fn len(self) -> usize { unsafe { (&*self).len() } }
        #[inline] pub const fn is_empty(self) -> bool { self.len() == 0 }
        #[inline] pub const fn as_array<const N: usize>(self) -> Option<*const [T; N]> {
            if self.len() == N { Some(self as *const [T; N]) } else { None }
        }
    }

    impl<T> *const T {
        #[inline] pub const unsafe fn offset(self, count: isize) -> *const T { intrinsics::offset(self, count) }
        #[inline] pub const fn wrapping_offset(self, count: isize) -> *const T {
            unsafe { intrinsics::arith_offset(self, count) }
        }
        #[inline] pub const unsafe fn add(self, count: usize) -> *const T { intrinsics::offset(self, count as isize) }
        #[inline] pub const unsafe fn sub(self, count: usize) -> *const T { intrinsics::offset(self, intrinsics::wrapping_sub(0, count as isize)) }
        #[inline] pub const fn wrapping_add(self, count: usize) -> *const T { self.wrapping_offset(count as isize) }
        #[inline] pub const fn wrapping_sub(self, count: usize) -> *const T { self.wrapping_offset((count as isize).wrapping_neg()) }
        #[inline] pub const unsafe fn read(self) -> T { crate::ptr::read(self) }
        #[inline] pub unsafe fn read_volatile(self) -> T { crate::ptr::read_volatile(self) }
        #[inline] pub const unsafe fn read_unaligned(self) -> T { crate::ptr::read_unaligned(self) }
        #[inline] pub const unsafe fn copy_to(self, dest: *mut T, count: usize) { crate::ptr::copy(self, dest, count); }
        #[inline] pub const unsafe fn copy_to_nonoverlapping(self, dest: *mut T, count: usize) { crate::ptr::copy_nonoverlapping(self, dest, count); }
        #[inline] pub const unsafe fn offset_from(self, origin: *const T) -> isize { intrinsics::ptr_offset_from(self, origin) }
        #[inline] pub const unsafe fn offset_from_unsigned(self, origin: *const T) -> usize { self.offset_from(origin) as usize }
    }

    impl<T: ?Sized> *mut T {
        #[inline] pub const fn is_null(self) -> bool { self as *const u8 == 0 as *const u8 }
        #[inline] pub const fn cast<U>(self) -> *mut U { self as *mut U }
        #[inline] pub const fn cast_const(self) -> *const T { self as *const T }
        #[inline] pub const unsafe fn as_ref<'a>(self) -> Option<&'a T> {
            if self.is_null() { None } else { Some(&*self) }
        }
        #[inline] pub const unsafe fn as_mut<'a>(self) -> Option<&'a mut T> {
            if self.is_null() { None } else { Some(&mut *self) }
        }
        #[inline] pub const fn addr(self) -> usize { self as *const u8 as usize }
        #[inline] pub unsafe fn drop_in_place(self) { crate::ptr::drop_in_place(self); }
        #[inline] pub const unsafe fn as_ref_unchecked<'a>(self) -> &'a T { &*self }
        #[inline] pub const unsafe fn as_mut_unchecked<'a>(self) -> &'a mut T { &mut *self }
        #[inline] pub const unsafe fn byte_offset_from<U: ?Sized>(self, origin: *const U) -> isize {
            (self as *const u8).offset_from(origin as *const u8)
        }
        #[inline] pub const unsafe fn byte_offset_from_unsigned<U: ?Sized>(self, origin: *mut U) -> usize {
            self.byte_offset_from(origin) as usize
        }
    }

    ptr_common_methods!(*mut, set_data_mut, as_mut_unchecked);

    impl<T> *mut [T] {
        #[inline] pub const fn len(self) -> usize { unsafe { (&*self).len() } }
        #[inline] pub const fn is_empty(self) -> bool { self.len() == 0 }
        #[inline] pub const fn as_mut_array<const N: usize>(self) -> Option<*mut [T; N]> {
            if self.len() == N { Some(self as *mut [T; N]) } else { None }
        }
    }

    impl<T> *const [T] {
        #[inline] pub const fn as_ptr(self) -> *const T { self as *const T }
    }

    impl<T> *mut [T] {
        #[inline] pub const fn as_mut_ptr(self) -> *mut T { self as *mut T }
    }

    impl<T> *mut T {
        #[inline] pub const unsafe fn offset(self, count: isize) -> *mut T { intrinsics::offset(self, count) }
        #[inline] pub const fn wrapping_offset(self, count: isize) -> *mut T {
            unsafe { intrinsics::arith_offset(self as *const T, count) as *mut T }
        }
        #[inline] pub const unsafe fn add(self, count: usize) -> *mut T { intrinsics::offset(self, count as isize) }
        #[inline] pub const unsafe fn sub(self, count: usize) -> *mut T { intrinsics::offset(self, intrinsics::wrapping_sub(0, count as isize)) }
        #[inline] pub const fn wrapping_add(self, count: usize) -> *mut T { self.wrapping_offset(count as isize) }
        #[inline] pub const fn wrapping_sub(self, count: usize) -> *mut T { self.wrapping_offset((count as isize).wrapping_neg()) }
        #[inline] pub const unsafe fn offset_from(self, origin: *const T) -> isize { intrinsics::ptr_offset_from(self as *const T, origin) }
        #[inline] pub const unsafe fn offset_from_unsigned(self, origin: *const T) -> usize { self.offset_from(origin) as usize }
        #[inline] pub const unsafe fn read(self) -> T { crate::ptr::read(self) }
        #[inline] pub unsafe fn read_volatile(self) -> T { crate::ptr::read_volatile(self) }
        #[inline] pub const unsafe fn read_unaligned(self) -> T { crate::ptr::read_unaligned(self) }
        #[inline] pub const unsafe fn write(self, val: T) { crate::ptr::write(self, val); }
        #[inline] pub unsafe fn write_volatile(self, val: T) { crate::ptr::write_volatile(self, val); }
        #[inline] pub const unsafe fn write_unaligned(self, val: T) { crate::ptr::write_unaligned(self, val); }
        #[inline] pub const unsafe fn write_bytes(self, val: u8, count: usize) { crate::ptr::write_bytes(self, val, count); }
        #[inline] pub const unsafe fn copy_from(self, src: *const T, count: usize) { crate::ptr::copy(src, self, count); }
        #[inline] pub const unsafe fn copy_from_nonoverlapping(self, src: *const T, count: usize) { crate::ptr::copy_nonoverlapping(src, self, count); }
        #[inline] pub const unsafe fn copy_to(self, dest: *mut T, count: usize) { crate::ptr::copy(self, dest, count); }
        #[inline] pub const unsafe fn copy_to_nonoverlapping(self, dest: *mut T, count: usize) { crate::ptr::copy_nonoverlapping(self, dest, count); }
        #[inline] pub const unsafe fn replace(self, src: T) -> T { crate::ptr::replace(self, src) }
        #[inline] pub const unsafe fn swap(self, with: *mut T) { crate::ptr::swap(self, with); }
    }
}
