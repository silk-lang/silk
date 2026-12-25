//! Integer and pointer formatting implementations for `core::fmt`.

use super::{
    Alignment, Binary, Debug, Display, Formatter, LowerExp, LowerHex, Octal, Result, UpperExp, UpperHex,
};

use crate::mem;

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
    let mut flags = f.flags() | super::flags::ALTERNATE;
    let mut width = f.width();
    if f.alternate() {
        flags |= super::flags::SIGN_AWARE_ZERO_PAD;
        if width.is_none() {
            width = Some(2 + usize::BITS as usize / 4);
        }
    }
    let mut old_f = Formatter {
        flags,
        fill: f.fill(),
        align: f.align(),
        width,
        precision: f.precision(),
        buf: f,
    };
    old_f.pad_integral(true, "0x", body)
}

const DIGIT_PAIRS: &[u8; 200] = b"\
    0001020304050607080910111213141516171819\
    2021222324252627282930313233343536373839\
    4041424344454647484950515253545556575859\
    6061626364656667686970717273747576777879\
    8081828384858687888990919293949596979899";

/// Writes the digits of `n` in front of `pos` and returns where they start.
fn put_decimal(mut n: u64, buf: &mut [u8; 40], mut pos: usize) -> usize {
    while n >= 100 {
        let pair = (n % 100) as usize * 2;
        n /= 100;
        pos -= 2;
        buf[pos] = DIGIT_PAIRS[pair];
        buf[pos + 1] = DIGIT_PAIRS[pair + 1];
    }
    if n >= 10 {
        let pair = n as usize * 2;
        pos -= 2;
        buf[pos] = DIGIT_PAIRS[pair];
        buf[pos + 1] = DIGIT_PAIRS[pair + 1];
    } else {
        pos -= 1;
        buf[pos] = b'0' + n as u8;
    }
    pos
}

fn fmt_decimal(buf: &mut [u8; 40], mut pos: usize, is_nonnegative: bool, f: &mut Formatter<'_>) -> Result {
    if f.width.is_none() && !f.sign_plus() {
        if !is_nonnegative {
            pos -= 1;
            buf[pos] = b'-';
        }
        return f.buf.write_str(unsafe { crate::str::from_utf8_unchecked(&buf[pos..]) });
    }
    f.pad_integral(is_nonnegative, "", unsafe { crate::str::from_utf8_unchecked(&buf[pos..]) })
}

fn fmt_u64(n: u64, is_nonnegative: bool, f: &mut Formatter<'_>) -> Result {
    let mut buf = [0u8; 40];
    let pos = put_decimal(n, &mut buf, 40);
    fmt_decimal(&mut buf, pos, is_nonnegative, f)
}

fn fmt_u128(mut n: u128, is_nonnegative: bool, f: &mut Formatter<'_>) -> Result {
    const CHUNK: u128 = 10_000_000_000_000_000_000;
    let mut buf = [b'0'; 40];
    let mut pos = 40;
    let mut end = 40;
    while n > u64::MAX as u128 {
        put_decimal((n % CHUNK) as u64, &mut buf, end);
        n /= CHUNK;
        end -= 19;
        pos = end;
    }
    if n != 0 || end == 40 {
        pos = put_decimal(n as u64, &mut buf, end);
    }
    fmt_decimal(&mut buf, pos, is_nonnegative, f)
}

/// Writes `n` with digits of `shift` bits each.
fn fmt_bits(n: u128, shift: u32, upper: bool, prefix: &str, f: &mut Formatter<'_>) -> Result {
    let digits = if upper { UPPER_DIGITS } else { LOWER_DIGITS };
    let mask = (1u32 << shift) - 1;
    let mut buf = [0u8; 128];
    let mut pos = 128usize;
    let mut wide = n;
    while wide > u64::MAX as u128 {
        pos -= 1;
        buf[pos] = digits[(wide as u32 & mask) as usize];
        wide >>= shift;
    }
    let mut n = wide as u64;
    loop {
        pos -= 1;
        buf[pos] = digits[(n as u32 & mask) as usize];
        n >>= shift;
        if n == 0 {
            break;
        }
    }
    f.pad_integral(true, prefix, unsafe { crate::str::from_utf8_unchecked(&buf[pos..]) })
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
    let mut exp = len - 1;
    while len > 1 && digits[len - 1] == b'0' {
        len -= 1;
    }
    let mut zeros = 0;
    if let Some(precision) = f.precision() {
        let keep = precision.saturating_add(1);
        if len > keep {
            // Half rounds to even; what follows the dropped digit is not zero.
            let last = digits[keep];
            let mut up = last > b'5' || last == b'5' && (len > keep + 1 || (digits[keep - 1] - b'0') % 2 == 1);
            len = keep;
            let mut k = keep;
            while up && k > 0 {
                k -= 1;
                up = digits[k] == b'9';
                digits[k] = if up { b'0' } else { digits[k] + 1 };
            }
            if up {
                digits[0] = b'1';
                exp += 1;
            }
        } else {
            zeros = keep - len;
        }
    }

    let mut out = [0u8; 64];
    let mut p = 0usize;
    out[p] = digits[0];
    p += 1;
    if len > 1 || zeros > 0 {
        out[p] = b'.';
        p += 1;
        let mut k = 1;
        while k < len {
            out[p] = digits[k];
            p += 1;
            k += 1;
        }
    }
    let mantissa = p;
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
    let mantissa = unsafe { crate::str::from_utf8_unchecked(&out[..mantissa]) };
    let exponent = unsafe { crate::str::from_utf8_unchecked(&out[mantissa.len()..p]) };
    let sign = if !is_nonnegative { "-" } else if f.sign_plus() { "+" } else { "" };
    let missing = f.width().unwrap_or(0).saturating_sub(sign.len() + p + zeros);
    let (before, after) = match f.align() {
        _ if f.sign_aware_zero_pad() => (0, 0),
        Some(Alignment::Left) => (0, missing),
        Some(Alignment::Center) => (missing / 2, (missing + 1) / 2),
        _ => (missing, 0),
    };
    let fill = f.fill();
    try_res!(f.write_padding(before, fill));
    try_res!(f.write_str(sign));
    if f.sign_aware_zero_pad() {
        try_res!(f.write_padding(missing, '0'));
    }
    try_res!(f.write_str(mantissa));
    try_res!(f.write_padding(zeros, '0'));
    try_res!(f.write_str(exponent));
    f.write_padding(after, fill)
}

macro_rules! impl_fmt_unsigned {
    ($($t:ty),*) => {
        $(
            impl Display for $t {
                #[inline]
                fn fmt(&self, f: &mut Formatter<'_>) -> Result {
                    if mem::size_of::<$t>() <= 8 {
                        return fmt_u64(*self as u64, true, f);
                    }
                    fmt_u128(*self as u128, true, f)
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
                    fmt_bits(*self as u128, 3, false, "0o", f)
                }
            }
            impl Binary for $t {
                #[inline]
                fn fmt(&self, f: &mut Formatter<'_>) -> Result {
                    fmt_bits(*self as u128, 1, false, "0b", f)
                }
            }
            impl LowerHex for $t {
                #[inline]
                fn fmt(&self, f: &mut Formatter<'_>) -> Result {
                    fmt_bits(*self as u128, 4, false, "0x", f)
                }
            }
            impl UpperHex for $t {
                #[inline]
                fn fmt(&self, f: &mut Formatter<'_>) -> Result {
                    fmt_bits(*self as u128, 4, true, "0x", f)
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
                    let mag = if is_nonneg { *self as $u } else { (*self as $u).wrapping_neg() };
                    if mem::size_of::<$t>() <= 8 {
                        return fmt_u64(mag as u64, is_nonneg, f);
                    }
                    fmt_u128(mag as u128, is_nonneg, f)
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
                    fmt_bits((*self as $u) as u128, 3, false, "0o", f)
                }
            }
            impl Binary for $t {
                #[inline]
                fn fmt(&self, f: &mut Formatter<'_>) -> Result {
                    fmt_bits((*self as $u) as u128, 1, false, "0b", f)
                }
            }
            impl LowerHex for $t {
                #[inline]
                fn fmt(&self, f: &mut Formatter<'_>) -> Result {
                    fmt_bits((*self as $u) as u128, 4, false, "0x", f)
                }
            }
            impl UpperHex for $t {
                #[inline]
                fn fmt(&self, f: &mut Formatter<'_>) -> Result {
                    fmt_bits((*self as $u) as u128, 4, true, "0x", f)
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
