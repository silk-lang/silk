//! Integer and pointer formatting implementations for `core::fmt`.

use super::{
    Binary, Debug, Display, Formatter, LowerExp, LowerHex, Octal, Result, UpperExp, UpperHex,
};

const LOWER_DIGITS: &[u8; 16] = b"0123456789abcdef";
const UPPER_DIGITS: &[u8; 16] = b"0123456789ABCDEF";

pub(crate) fn write_u32_hex(mut val: u32, upper: bool, f: &mut Formatter<'_>) -> Result {
    let digits = if upper { UPPER_DIGITS } else { LOWER_DIGITS };
    let mut buf = [0u8; 8];
    let mut pos = 8usize;
    if val == 0 {
        return f.write_str("0");
    }
    while val != 0 {
        pos -= 1;
        buf[pos] = digits[(val & 0xf) as usize];
        val >>= 4;
    }
    let s = unsafe { crate::str::from_utf8_unchecked(&buf[pos..]) };
    f.write_str(s)
}

pub(crate) fn fmt_ptr_addr(addr: usize, f: &mut Formatter<'_>) -> Result {
    let mut buf = [0u8; 18];
    let mut pos = 18usize;
    let mut v = addr as u64;
    if v == 0 {
        pos -= 1;
        buf[pos] = b'0';
    } else {
        while v != 0 {
            pos -= 1;
            buf[pos] = LOWER_DIGITS[(v & 0xf) as usize];
            v >>= 4;
        }
    }
    let body = unsafe { crate::str::from_utf8_unchecked(&buf[pos..]) };
    // `Pointer` always emits `0x...` unless alternate/width changes it: in Rust `{:p}` always writes `0x`.
    let mut old_f = Formatter {
        flags: f.flags() | super::flags::ALTERNATE,
        fill: f.fill(),
        align: match f.align() {
            crate::option::Option::Some(a) => a,
            crate::option::Option::None => super::Alignment::Unknown,
        },
        width: f.width(),
        precision: f.precision(),
        buf: f,
    };
    old_f.pad_integral(true, "0x", body)
}

fn fmt_u128_radix(
    mut n: u128,
    radix: u32,
    upper: bool,
    is_nonnegative: bool,
    prefix: &str,
    f: &mut Formatter<'_>,
) -> Result {
    let digits = if upper { UPPER_DIGITS } else { LOWER_DIGITS };
    let mut buf = [0u8; 128];
    let mut pos = 128usize;
    if n == 0 {
        pos -= 1;
        buf[pos] = b'0';
    } else {
        let r = radix as u128;
        while n != 0 {
            pos -= 1;
            buf[pos] = digits[(n % r) as usize];
            n /= r;
        }
    }
    let s = unsafe { crate::str::from_utf8_unchecked(&buf[pos..]) };
    f.pad_integral(is_nonnegative, prefix, s)
}

fn fmt_u128_exp(mut n: u128, is_nonnegative: bool, upper: bool, f: &mut Formatter<'_>) -> Result {
    let mut digits = [0u8; 40];
    let mut len = 0usize;
    if n == 0 {
        digits[0] = b'0';
        len = 1;
    } else {
        let mut rev = [0u8; 40];
        let mut rlen = 0usize;
        while n != 0 {
            rev[rlen] = b'0' + (n % 10) as u8;
            n /= 10;
            rlen += 1;
        }
        while len < rlen {
            digits[len] = rev[rlen - 1 - len];
            len += 1;
        }
    }
    let exp = if len > 0 { len - 1 } else { 0 };
    while len > 1 && digits[len - 1] == b'0' {
        len -= 1;
    }

    let mut out = [0u8; 64];
    let mut p = 0usize;
    out[p] = digits[0];
    p += 1;
    if len > 1 {
        out[p] = b'.';
        p += 1;
        let mut k = 1;
        while k < len {
            out[p] = digits[k];
            p += 1;
            k += 1;
        }
    }
    out[p] = if upper { b'E' } else { b'e' };
    p += 1;
    if exp == 0 {
        out[p] = b'0';
        p += 1;
    } else {
        let mut e = exp;
        let mut ebuf = [0u8; 16];
        let mut ep = 0usize;
        while e != 0 {
            ebuf[ep] = b'0' + (e % 10) as u8;
            e /= 10;
            ep += 1;
        }
        while ep > 0 {
            ep -= 1;
            out[p] = ebuf[ep];
            p += 1;
        }
    }
    let s = unsafe { crate::str::from_utf8_unchecked(&out[..p]) };
    f.pad_integral(is_nonnegative, "", s)
}

macro_rules! impl_fmt_unsigned {
    ($($t:ty),*) => {
        $(
            impl Display for $t {
                #[inline]
                fn fmt(&self, f: &mut Formatter<'_>) -> Result {
                    fmt_u128_radix(*self as u128, 10, false, true, "", f)
                }
            }
            impl Debug for $t {
                #[inline]
                fn fmt(&self, f: &mut Formatter<'_>) -> Result {
                    if f.debug_lower_hex() {
                        LowerHex::fmt(self, f)
                    } else if f.debug_upper_hex() {
                        UpperHex::fmt(self, f)
                    } else {
                        Display::fmt(self, f)
                    }
                }
            }
            impl Octal for $t {
                #[inline]
                fn fmt(&self, f: &mut Formatter<'_>) -> Result {
                    fmt_u128_radix(*self as u128, 8, false, true, "0o", f)
                }
            }
            impl Binary for $t {
                #[inline]
                fn fmt(&self, f: &mut Formatter<'_>) -> Result {
                    fmt_u128_radix(*self as u128, 2, false, true, "0b", f)
                }
            }
            impl LowerHex for $t {
                #[inline]
                fn fmt(&self, f: &mut Formatter<'_>) -> Result {
                    fmt_u128_radix(*self as u128, 16, false, true, "0x", f)
                }
            }
            impl UpperHex for $t {
                #[inline]
                fn fmt(&self, f: &mut Formatter<'_>) -> Result {
                    fmt_u128_radix(*self as u128, 16, true, true, "0x", f)
                }
            }
            impl LowerExp for $t {
                #[inline]
                fn fmt(&self, f: &mut Formatter<'_>) -> Result {
                    fmt_u128_exp(*self as u128, true, false, f)
                }
            }
            impl UpperExp for $t {
                #[inline]
                fn fmt(&self, f: &mut Formatter<'_>) -> Result {
                    fmt_u128_exp(*self as u128, true, true, f)
                }
            }
        )*
    };
}

macro_rules! impl_fmt_signed {
    ($($t:ty => $u:ty),*) => {
        $(
            impl Display for $t {
                #[inline]
                fn fmt(&self, f: &mut Formatter<'_>) -> Result {
                    let is_nonneg = *self >= 0;
                    let mag = if is_nonneg {
                        *self as u128
                    } else {
                        ((0 as $u).wrapping_sub(*self as $u)) as u128
                    };
                    fmt_u128_radix(mag, 10, false, is_nonneg, "", f)
                }
            }
            impl Debug for $t {
                #[inline]
                fn fmt(&self, f: &mut Formatter<'_>) -> Result {
                    if f.debug_lower_hex() {
                        LowerHex::fmt(self, f)
                    } else if f.debug_upper_hex() {
                        UpperHex::fmt(self, f)
                    } else {
                        Display::fmt(self, f)
                    }
                }
            }
            impl Octal for $t {
                #[inline]
                fn fmt(&self, f: &mut Formatter<'_>) -> Result {
                    fmt_u128_radix((*self as $u) as u128, 8, false, true, "0o", f)
                }
            }
            impl Binary for $t {
                #[inline]
                fn fmt(&self, f: &mut Formatter<'_>) -> Result {
                    fmt_u128_radix((*self as $u) as u128, 2, false, true, "0b", f)
                }
            }
            impl LowerHex for $t {
                #[inline]
                fn fmt(&self, f: &mut Formatter<'_>) -> Result {
                    fmt_u128_radix((*self as $u) as u128, 16, false, true, "0x", f)
                }
            }
            impl UpperHex for $t {
                #[inline]
                fn fmt(&self, f: &mut Formatter<'_>) -> Result {
                    fmt_u128_radix((*self as $u) as u128, 16, true, true, "0x", f)
                }
            }
            impl LowerExp for $t {
                #[inline]
                fn fmt(&self, f: &mut Formatter<'_>) -> Result {
                    let is_nonneg = *self >= 0;
                    let mag = if is_nonneg {
                        *self as u128
                    } else {
                        ((0 as $u).wrapping_sub(*self as $u)) as u128
                    };
                    fmt_u128_exp(mag, is_nonneg, false, f)
                }
            }
            impl UpperExp for $t {
                #[inline]
                fn fmt(&self, f: &mut Formatter<'_>) -> Result {
                    let is_nonneg = *self >= 0;
                    let mag = if is_nonneg {
                        *self as u128
                    } else {
                        ((0 as $u).wrapping_sub(*self as $u)) as u128
                    };
                    fmt_u128_exp(mag, is_nonneg, true, f)
                }
            }
        )*
    };
}

impl_fmt_unsigned!(u8, u16, u32, u64, u128, usize);
impl_fmt_signed!(i8 => u8, i16 => u16, i32 => u32, i64 => u64, i128 => u128, isize => usize);
