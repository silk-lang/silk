//! Exact IEEE-754 floating-point formatting (`Display`, `Debug`, `LowerExp`, `UpperExp`)
//! implemented with stack-allocated Dragon4 arbitrary-precision arithmetic.

use super::{Debug, Display, Formatter, LowerExp, Result, UpperExp};
use crate::option::Option::{self, None, Some};

/// Stack-allocated arbitrary-precision unsigned integer up to `44 * 32 = 1408` bits.
#[derive(Clone, Copy)]
struct BigInt {
    len: usize,
    limbs: [u32; 44],
}

impl BigInt {
    #[inline]
    const fn zero() -> Self {
        BigInt {
            len: 0,
            limbs: [0u32; 44],
        }
    }

    #[inline]
    fn from_u64(v: u64) -> Self {
        let mut b = Self::zero();
        let lo = v as u32;
        let hi = (v >> 32) as u32;
        if hi != 0 {
            b.limbs[0] = lo;
            b.limbs[1] = hi;
            b.len = 2;
        } else if lo != 0 {
            b.limbs[0] = lo;
            b.len = 1;
        }
        b
    }

    #[inline]
    fn is_zero(&self) -> bool {
        self.len == 0
    }

    fn cmp(&self, other: &Self) -> i32 {
        if self.len < other.len {
            return -1;
        }
        if self.len > other.len {
            return 1;
        }
        let mut i = self.len;
        while i > 0 {
            i -= 1;
            if self.limbs[i] < other.limbs[i] {
                return -1;
            }
            if self.limbs[i] > other.limbs[i] {
                return 1;
            }
        }
        0
    }

    fn add(&mut self, other: &Self) {
        let max_len = if self.len > other.len {
            self.len
        } else {
            other.len
        };
        let mut carry: u64 = 0;
        let mut i = 0;
        while i < max_len {
            let a = if i < self.len {
                self.limbs[i] as u64
            } else {
                0
            };
            let b = if i < other.len {
                other.limbs[i] as u64
            } else {
                0
            };
            let sum = a + b + carry;
            self.limbs[i] = sum as u32;
            carry = sum >> 32;
            i += 1;
        }
        self.len = max_len;
        if carry != 0 && self.len < 44 {
            self.limbs[self.len] = carry as u32;
            self.len += 1;
        }
    }

    fn mul_u32(&mut self, m: u32) {
        if self.len == 0 || m == 0 {
            self.len = 0;
            return;
        }
        let mut carry: u64 = 0;
        let m64 = m as u64;
        let mut i = 0;
        while i < self.len {
            let prod = (self.limbs[i] as u64) * m64 + carry;
            self.limbs[i] = prod as u32;
            carry = prod >> 32;
            i += 1;
        }
        if carry != 0 && self.len < 44 {
            self.limbs[self.len] = carry as u32;
            self.len += 1;
        }
    }

    fn mul_pow2(&mut self, shift: u32) {
        if self.len == 0 || shift == 0 {
            return;
        }
        let word_shift = (shift / 32) as usize;
        let bit_shift = shift % 32;
        if word_shift > 0 {
            let new_len = if self.len + word_shift <= 44 {
                self.len + word_shift
            } else {
                44
            };
            let mut i = new_len;
            while i > word_shift {
                i -= 1;
                self.limbs[i] = self.limbs[i - word_shift];
            }
            let mut z = 0;
            while z < word_shift && z < 44 {
                self.limbs[z] = 0;
                z += 1;
            }
            self.len = new_len;
        }
        if bit_shift != 0 {
            let mut carry = 0u32;
            let mut i = word_shift;
            while i < self.len {
                let cur = self.limbs[i];
                self.limbs[i] = (cur << bit_shift) | carry;
                carry = cur >> (32 - bit_shift);
                i += 1;
            }
            if carry != 0 && self.len < 44 {
                self.limbs[self.len] = carry;
                self.len += 1;
            }
        }
    }

    fn pow5(exp: u32) -> Self {
        let mut res = Self::from_u64(1);
        let mut rem = exp;
        // Multiply in chunks of 5^13 = 1_220_703_125 (< 2^31)
        const POW5_13: u32 = 1_220_703_125;
        while rem >= 13 {
            res.mul_u32(POW5_13);
            rem -= 13;
        }
        if rem > 0 {
            let mut factor = 1u32;
            let mut i = 0;
            while i < rem {
                factor *= 5;
                i += 1;
            }
            res.mul_u32(factor);
        }
        res
    }

    fn div_rem_max_9(&mut self, divisor: &Self) -> u32 {
        // Compute integer quotient q in 0..=9 such that *self = q * divisor + rem, updating *self = rem.
        if self.cmp(divisor) < 0 {
            return 0;
        }
        // Binary search or repeated subtraction? Since q <= 9 (max 4 steps of binary trial or 9 subs),
        // binary search over 4 bits (8, 4, 2, 1) is constant-time and fast.
        let mut q = 0u32;
        let mut d8 = *divisor;
        d8.mul_pow2(3);
        let mut d4 = *divisor;
        d4.mul_pow2(2);
        let mut d2 = *divisor;
        d2.mul_pow2(1);

        if self.cmp(&d8) >= 0 {
            self.sub_in_place(&d8);
            q += 8;
        }
        if self.cmp(&d4) >= 0 {
            self.sub_in_place(&d4);
            q += 4;
        }
        if self.cmp(&d2) >= 0 {
            self.sub_in_place(&d2);
            q += 2;
        }
        if self.cmp(divisor) >= 0 {
            self.sub_in_place(divisor);
            q += 1;
        }
        q
    }

    fn sub_in_place(&mut self, other: &Self) {
        let mut borrow: i64 = 0;
        let mut i = 0;
        while i < self.len {
            let a = self.limbs[i] as i64;
            let b = if i < other.len {
                other.limbs[i] as i64
            } else {
                0
            };
            let diff = a - b - borrow;
            if diff < 0 {
                self.limbs[i] = (diff + (1i64 << 32)) as u32;
                borrow = 1;
            } else {
                self.limbs[i] = diff as u32;
                borrow = 0;
            }
            i += 1;
        }
        while self.len > 0 && self.limbs[self.len - 1] == 0 {
            self.len -= 1;
        }
    }
}

#[derive(Clone, Copy)]
enum FloatMode {
    Display,
    Debug,
    LowerExp,
    UpperExp,
}

fn log10_approx_pow2(exp2: i32) -> i32 {
    // floor(exp2 * log10(2)) using fixed-point 0.3010299956639812 * 2^20 ~= 315653
    ((exp2 as i64 * 315_653) >> 20) as i32
}

/// Generates shortest or exact-precision digits for positive finite IEEE-754 float `(mant, exp2, is_even_mant, unequal_margins)`.
/// Returns `(digit_count, first_digit_exp10)` with ASCII digits `'0'..='9'` in `out_digits`.
fn dragon4_shortest(
    mant: u64,
    exp2: i32,
    unequal_margins: bool,
    out_digits: &mut [u8; 32],
) -> (usize, i32) {
    // Number value = mant * 2^exp2.
    // Initialize r / s = mant * 2^exp2, m_plus = 2^(exp2 - 1), m_minus = 2^(exp2 - 1) (or 2^(exp2 - 2) if unequal).
    // Multiply all by 2 (or 4 if unequal) so shifts remain non-negative:
    let mut r_shift = exp2;
    let mut s_shift = 0i32;
    let mut mm_shift = exp2;
    let mut mp_shift = exp2;

    if unequal_margins {
        r_shift += 2;
        s_shift += 2;
        mp_shift += 1;
        // mm stays at exp2
    } else {
        r_shift += 1;
        s_shift += 1;
        // mm, mp stay at exp2
    }

    let min_shift = if s_shift < mm_shift { s_shift } else { mm_shift };
    r_shift -= min_shift;
    s_shift -= min_shift;
    mm_shift -= min_shift;
    mp_shift -= min_shift;

    // Estimate k = ceil(log10((mant + 1/2) * 2^exp2)) - 1
    let hi_bit = 63 - mant.leading_zeros() as i32;
    let mut k = log10_approx_pow2(exp2 + hi_bit) + 1;

    // Represent r / s = (mant * 2^r_shift * 5^max(0, -k)) / (2^s_shift * 5^max(0, k)) * 10^k
    let mut r = BigInt::from_u64(mant);
    let mut s = BigInt::from_u64(1);
    let mut m_minus = BigInt::from_u64(1);
    let mut m_plus = BigInt::from_u64(1);

    if r_shift > 0 {
        r.mul_pow2(r_shift as u32);
    }
    if s_shift > 0 {
        s.mul_pow2(s_shift as u32);
    }
    if mm_shift > 0 {
        m_minus.mul_pow2(mm_shift as u32);
    }
    if mp_shift > 0 {
        m_plus.mul_pow2(mp_shift as u32);
    }

    if k >= 0 {
        let mut s_new = BigInt::pow5(k as u32);
        let total_s_pow2 = (s_shift as u32) + (k as u32);
        s_new.mul_pow2(total_s_pow2);
        s = s_new;
    } else {
        let mut rem = (-k) as u32;
        const POW5_13: u32 = 1_220_703_125;
        while rem >= 13 {
            r.mul_u32(POW5_13);
            m_minus.mul_u32(POW5_13);
            m_plus.mul_u32(POW5_13);
            rem -= 13;
        }
        if rem > 0 {
            let mut f = 1u32;
            let mut i = 0;
            while i < rem {
                f *= 5;
                i += 1;
            }
            r.mul_u32(f);
            m_minus.mul_u32(f);
            m_plus.mul_u32(f);
        }
        r.mul_pow2((-k) as u32);
        m_minus.mul_pow2((-k) as u32);
        m_plus.mul_pow2((-k) as u32);
    }

    // Burger-Dybvig exact scaling:
    // Ensure `r + m_plus < s` (or `<= s` if odd), AND `(r + m_plus) * 10 >= s` (or `> s` if odd).
    let is_even = (mant & 1) == 0;
    loop {
        let mut r_plus = r;
        r_plus.add(&m_plus);
        let too_large = if is_even {
            r_plus.cmp(&s) >= 0
        } else {
            r_plus.cmp(&s) > 0
        };
        if too_large {
            k += 1;
            s.mul_u32(10);
        } else {
            break;
        }
    }
    loop {
        let mut r_plus = r;
        r_plus.add(&m_plus);
        r_plus.mul_u32(10);
        let too_small = if is_even {
            r_plus.cmp(&s) < 0
        } else {
            r_plus.cmp(&s) <= 0
        };
        if too_small {
            k -= 1;
            r.mul_u32(10);
            m_minus.mul_u32(10);
            m_plus.mul_u32(10);
        } else {
            break;
        }
    }

    let first_exp = k - 1;
    let mut count = 0usize;
    loop {
        r.mul_u32(10);
        let digit = r.div_rem_max_9(&s);
        m_minus.mul_u32(10);
        m_plus.mul_u32(10);

        let low = if is_even {
            r.cmp(&m_minus) <= 0
        } else {
            r.cmp(&m_minus) < 0
        };
        let mut r_plus = r;
        r_plus.add(&m_plus);
        let high = if is_even {
            r_plus.cmp(&s) >= 0
        } else {
            r_plus.cmp(&s) > 0
        };

        if !low && !high && count < 30 {
            out_digits[count] = b'0' + (digit as u8);
            count += 1;
            continue;
        }

        let final_digit = if low && !high {
            digit
        } else if high && !low {
            digit + 1
        } else {
            let mut r2 = r;
            r2.mul_pow2(1);
            let cmp = r2.cmp(&s);
            if cmp < 0 {
                digit
            } else if cmp > 0 {
                digit + 1
            } else if (digit & 1) == 0 {
                digit
            } else {
                digit + 1
            }
        };
        out_digits[count] = b'0' + (final_digit as u8);
        count += 1;
        break;
    }

    (count, first_exp)
}

/// Generates exact decimal digits for fixed or scientific precision rounding (`round-half-to-even`).
/// Returns `(digit_count, first_digit_exp10)` where `out_digits` contains up to `out_digits.len()` digits.
fn dragon4_exact_digits(
    mant: u64,
    exp2: i32,
    req_digits_after_dot: Option<usize>,
    scientific: bool,
    out_digits: &mut [u8],
) -> (usize, i32) {
    // Represent mant * 2^exp2 as R / S * 10^first_exp
    let mut r = BigInt::from_u64(mant);
    let mut s = BigInt::from_u64(1);
    if exp2 >= 0 {
        r.mul_pow2(exp2 as u32);
    } else {
        s.mul_pow2((-exp2) as u32);
    }

    let hi_bit = 63 - mant.leading_zeros() as i32;
    let mut k = log10_approx_pow2(exp2 + hi_bit);

    // Scale so S <= R < 10 * S: value = (R / S) * 10^k
    if k >= 0 {
        let mut rem = k as u32;
        while rem > 0 {
            let step = if rem >= 9 { 9 } else { rem };
            let mut m = 1u32;
            let mut j = 0;
            while j < step {
                m *= 10;
                j += 1;
            }
            s.mul_u32(m);
            rem -= step;
        }
    } else {
        let mut rem = (-k) as u32;
        while rem > 0 {
            let step = if rem >= 9 { 9 } else { rem };
            let mut m = 1u32;
            let mut j = 0;
            while j < step {
                m *= 10;
                j += 1;
            }
            r.mul_u32(m);
            rem -= step;
        }
    }

    while r.cmp(&s) < 0 {
        k -= 1;
        r.mul_u32(10);
    }
    loop {
        let mut s10 = s;
        s10.mul_u32(10);
        if r.cmp(&s10) >= 0 {
            k += 1;
            s = s10;
        } else {
            break;
        }
    }

    let first_exp = k;
    let want_count: usize = match req_digits_after_dot {
        Some(prec) => {
            if scientific {
                prec + 1
            } else if first_exp < 0 {
                let leading_zeros = (-first_exp - 1) as usize;
                if prec < leading_zeros {
                    0
                } else if prec == leading_zeros {
                    let digit = r.div_rem_max_9(&s);
                    if digit > 5 || (digit == 5 && !r.is_zero()) {
                        out_digits[0] = b'1';
                        return (1, -(prec as i32));
                    }
                    return (0, 0);
                } else {
                    prec - leading_zeros
                }
            } else {
                (first_exp as usize) + 1 + prec
            }
        }
        None => 24,
    };

    if want_count == 0 {
        return (0, 0);
    }

    let cap = if want_count < out_digits.len() {
        want_count
    } else {
        out_digits.len()
    };

    let mut count = 0usize;
    let mut exact_done = false;
    while count < cap {
        let d = r.div_rem_max_9(&s);
        out_digits[count] = b'0' + (d as u8);
        count += 1;
        if r.is_zero() {
            exact_done = true;
            break;
        }
        r.mul_u32(10);
    }

    if exact_done {
        return (count, first_exp);
    }

    let mut s5 = s;
    s5.mul_u32(5);
    let cmp = r.cmp(&s5);
    let round_up = if cmp > 0 {
        true
    } else if cmp < 0 {
        false
    } else {
        // Exact tie: round half to even!
        ((out_digits[count - 1] - b'0') & 1) != 0
    };

    if round_up {
        let mut idx = count;
        let mut carry = true;
        while idx > 0 && carry {
            idx -= 1;
            if out_digits[idx] < b'9' {
                out_digits[idx] += 1;
                carry = false;
            } else {
                out_digits[idx] = b'0';
            }
        }
        if carry {
            let mut shift = count;
            if shift < out_digits.len() {
                while shift > 0 {
                    out_digits[shift] = out_digits[shift - 1];
                    shift -= 1;
                }
                out_digits[0] = b'1';
                return (count + 1, first_exp + 1);
            } else {
                out_digits[0] = b'1';
                return (count, first_exp + 1);
            }
        }
    }

    (count, first_exp)
}

struct StrWriter<'a> {
    buf: &'a mut [u8],
    len: usize,
}

impl<'a> StrWriter<'a> {
    #[inline]
    fn new(buf: &'a mut [u8]) -> Self {
        StrWriter { buf, len: 0 }
    }
    #[inline]
    fn push_byte(&mut self, b: u8) {
        if self.len < self.buf.len() {
            self.buf[self.len] = b;
            self.len += 1;
        }
    }
    #[inline]
    fn push_bytes(&mut self, s: &[u8]) {
        let mut i = 0;
        while i < s.len() {
            self.push_byte(s[i]);
            i += 1;
        }
    }
    #[inline]
    fn push_zeros(&mut self, n: usize) {
        let mut i = 0;
        while i < n {
            self.push_byte(b'0');
            i += 1;
        }
    }
    #[inline]
    fn push_exp(&mut self, upper: bool, exp: i32) {
        self.push_byte(if upper { b'E' } else { b'e' });
        let mut mag = if exp < 0 {
            self.push_byte(b'-');
            (-exp) as u32
        } else {
            exp as u32
        };
        if mag == 0 {
            self.push_byte(b'0');
            return;
        }
        let mut tmp = [0u8; 12];
        let mut p = 0usize;
        while mag != 0 {
            tmp[p] = b'0' + (mag % 10) as u8;
            mag /= 10;
            p += 1;
        }
        while p > 0 {
            p -= 1;
            self.push_byte(tmp[p]);
        }
    }
    #[inline]
    fn as_str(&self) -> &str {
        unsafe { crate::str::from_utf8_unchecked(&self.buf[..self.len]) }
    }
}

fn fmt_float_bits(
    is_neg: bool,
    is_nan: bool,
    is_inf: bool,
    is_zero: bool,
    mant: u64,
    exp2: i32,
    unequal_margins: bool,
    mode: FloatMode,
    f: &mut Formatter<'_>,
) -> Result {
    if is_nan {
        let saved = f.flags;
        f.flags &= !super::flags::SIGN_PLUS;
        let res = f.pad_integral(true, "", "NaN");
        f.flags = saved;
        return res;
    }
    if is_inf {
        return f.pad_integral(!is_neg, "", "inf");
    }

    let mut out_buf = [0u8; 640];
    let mut w = StrWriter::new(&mut out_buf);

    let prec = f.precision();

    if is_zero {
        match mode {
            FloatMode::Display => match prec {
                None => w.push_byte(b'0'),
                Some(0) => w.push_byte(b'0'),
                Some(p) => {
                    w.push_bytes(b"0.");
                    w.push_zeros(p);
                }
            },
            FloatMode::Debug => match prec {
                None => w.push_bytes(b"0.0"),
                Some(0) => w.push_byte(b'0'),
                Some(p) => {
                    w.push_bytes(b"0.");
                    w.push_zeros(p);
                }
            },
            FloatMode::LowerExp | FloatMode::UpperExp => {
                let upper = matches!(mode, FloatMode::UpperExp);
                match prec {
                    None | Some(0) => {
                        w.push_byte(b'0');
                        w.push_exp(upper, 0);
                    }
                    Some(p) => {
                        w.push_bytes(b"0.");
                        w.push_zeros(p);
                        w.push_exp(upper, 0);
                    }
                }
            }
        }
        return f.pad_integral(!is_neg, "", w.as_str());
    }

    match prec {
        None => {
            let mut digits = [0u8; 32];
            let (dlen, exp10) = dragon4_shortest(mant, exp2, unequal_margins, &mut digits);
            let use_exp = match mode {
                FloatMode::LowerExp | FloatMode::UpperExp => true,
                FloatMode::Debug => exp10 < -4 || exp10 >= 16,
                FloatMode::Display => false,
            };
            if use_exp {
                let upper = matches!(mode, FloatMode::UpperExp);
                w.push_byte(digits[0]);
                if dlen > 1 {
                    w.push_byte(b'.');
                    w.push_bytes(&digits[1..dlen]);
                }
                w.push_exp(upper, exp10);
            } else if exp10 < 0 {
                w.push_bytes(b"0.");
                w.push_zeros((-exp10 - 1) as usize);
                w.push_bytes(&digits[..dlen]);
            } else {
                let int_digits = (exp10 as usize) + 1;
                if dlen <= int_digits {
                    w.push_bytes(&digits[..dlen]);
                    w.push_zeros(int_digits - dlen);
                    if matches!(mode, FloatMode::Debug) {
                        w.push_bytes(b".0");
                    }
                } else {
                    w.push_bytes(&digits[..int_digits]);
                    w.push_byte(b'.');
                    w.push_bytes(&digits[int_digits..dlen]);
                }
            }
        }
        Some(p) => {
            let is_exp = matches!(mode, FloatMode::LowerExp | FloatMode::UpperExp);
            let upper = matches!(mode, FloatMode::UpperExp);
            let mut digits = [0u8; 512];
            let p_clamped = if p > 200 { 200 } else { p };
            let (dlen, exp10) =
                dragon4_exact_digits(mant, exp2, Some(p_clamped), is_exp, &mut digits);
            if is_exp {
                w.push_byte(if dlen > 0 { digits[0] } else { b'0' });
                if p_clamped > 0 {
                    w.push_byte(b'.');
                    let frac_have = if dlen > 1 { dlen - 1 } else { 0 };
                    let take = if frac_have < p_clamped {
                        frac_have
                    } else {
                        p_clamped
                    };
                    if take > 0 {
                        w.push_bytes(&digits[1..1 + take]);
                    }
                    if take < p_clamped {
                        w.push_zeros(p_clamped - take);
                    }
                }
                w.push_exp(upper, exp10);
            } else if dlen == 0 {
                w.push_byte(b'0');
                if p_clamped > 0 {
                    w.push_byte(b'.');
                    w.push_zeros(p_clamped);
                }
            } else if exp10 < 0 {
                w.push_bytes(b"0.");
                let lead_zeros = (-exp10 - 1) as usize;
                let z = if lead_zeros < p_clamped {
                    lead_zeros
                } else {
                    p_clamped
                };
                w.push_zeros(z);
                let rem_p = p_clamped - z;
                let take = if dlen < rem_p { dlen } else { rem_p };
                w.push_bytes(&digits[..take]);
                if take < rem_p {
                    w.push_zeros(rem_p - take);
                }
            } else {
                let int_digits = (exp10 as usize) + 1;
                if dlen <= int_digits {
                    w.push_bytes(&digits[..dlen]);
                    w.push_zeros(int_digits - dlen);
                    if p_clamped > 0 {
                        w.push_byte(b'.');
                        w.push_zeros(p_clamped);
                    }
                } else {
                    w.push_bytes(&digits[..int_digits]);
                    if p_clamped > 0 {
                        w.push_byte(b'.');
                        let frac_have = dlen - int_digits;
                        let take = if frac_have < p_clamped {
                            frac_have
                        } else {
                            p_clamped
                        };
                        w.push_bytes(&digits[int_digits..int_digits + take]);
                        if take < p_clamped {
                            w.push_zeros(p_clamped - take);
                        }
                    }
                }
            }
        }
    }

    f.pad_integral(!is_neg, "", w.as_str())
}

fn fmt_f64(val: f64, mode: FloatMode, f: &mut Formatter<'_>) -> Result {
    let bits = val.to_bits();
    let is_neg = (bits >> 63) != 0;
    let exp_bits = ((bits >> 52) & 0x7ff) as i32;
    let frac_bits = bits & ((1u64 << 52) - 1);

    if exp_bits == 0x7ff {
        return fmt_float_bits(
            is_neg,
            frac_bits != 0,
            frac_bits == 0,
            false,
            0,
            0,
            false,
            mode,
            f,
        );
    }
    if exp_bits == 0 && frac_bits == 0 {
        return fmt_float_bits(is_neg, false, false, true, 0, 0, false, mode, f);
    }
    let (mant, exp2, unequal) = if exp_bits == 0 {
        (frac_bits, 1 - 1023 - 52, false)
    } else {
        (
            (1u64 << 52) | frac_bits,
            exp_bits - 1023 - 52,
            frac_bits == 0 && exp_bits > 1,
        )
    };
    fmt_float_bits(is_neg, false, false, false, mant, exp2, unequal, mode, f)
}

fn fmt_f32(val: f32, mode: FloatMode, f: &mut Formatter<'_>) -> Result {
    let bits = val.to_bits();
    let is_neg = (bits >> 31) != 0;
    let exp_bits = ((bits >> 23) & 0xff) as i32;
    let frac_bits = (bits & ((1u32 << 23) - 1)) as u64;

    if exp_bits == 0xff {
        return fmt_float_bits(
            is_neg,
            frac_bits != 0,
            frac_bits == 0,
            false,
            0,
            0,
            false,
            mode,
            f,
        );
    }
    if exp_bits == 0 && frac_bits == 0 {
        return fmt_float_bits(is_neg, false, false, true, 0, 0, false, mode, f);
    }
    let (mant, exp2, unequal) = if exp_bits == 0 {
        (frac_bits, 1 - 127 - 23, false)
    } else {
        (
            (1u64 << 23) | frac_bits,
            exp_bits - 127 - 23,
            frac_bits == 0 && exp_bits > 1,
        )
    };
    fmt_float_bits(is_neg, false, false, false, mant, exp2, unequal, mode, f)
}

impl Display for f32 {
    #[inline]
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        fmt_f32(*self, FloatMode::Display, f)
    }
}
impl Debug for f32 {
    #[inline]
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        fmt_f32(*self, FloatMode::Debug, f)
    }
}
impl LowerExp for f32 {
    #[inline]
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        fmt_f32(*self, FloatMode::LowerExp, f)
    }
}
impl UpperExp for f32 {
    #[inline]
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        fmt_f32(*self, FloatMode::UpperExp, f)
    }
}

impl Display for f64 {
    #[inline]
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        fmt_f64(*self, FloatMode::Display, f)
    }
}
impl Debug for f64 {
    #[inline]
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        fmt_f64(*self, FloatMode::Debug, f)
    }
}
impl LowerExp for f64 {
    #[inline]
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        fmt_f64(*self, FloatMode::LowerExp, f)
    }
}
impl UpperExp for f64 {
    #[inline]
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        fmt_f64(*self, FloatMode::UpperExp, f)
    }
}
