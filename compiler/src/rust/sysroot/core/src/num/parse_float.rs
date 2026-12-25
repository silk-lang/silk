//! Exact IEEE-754 decimal-to-binary floating-point parsing (`f32::from_str`, `f64::from_str`)
//! using fast path + Eisel-Lemire 128-bit estimation + exact stack-allocated BigInt fallback.

use crate::clone::Clone;
use crate::cmp::{Eq, PartialEq};
use crate::fmt;
use crate::marker::Copy;
use crate::result::Result::{self, Err, Ok};

/// An error which can be returned when parsing a floating-point number.
pub struct ParseFloatError {
    pub(crate) kind: FloatErrorKind,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum FloatErrorKind {
    Empty,
    Invalid,
}

impl Clone for ParseFloatError {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}
impl Copy for ParseFloatError {}
#[automatically_derived]
impl PartialEq for ParseFloatError {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind
    }
}
impl Eq for ParseFloatError {}

impl fmt::Debug for FloatErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            FloatErrorKind::Empty => "Empty",
            FloatErrorKind::Invalid => "Invalid",
        })
    }
}

impl fmt::Debug for ParseFloatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ParseFloatError")
            .field("kind", &self.kind)
            .finish()
    }
}

impl fmt::Display for ParseFloatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            FloatErrorKind::Empty => f.write_str("cannot parse float from empty string"),
            FloatErrorKind::Invalid => f.write_str("invalid float literal"),
        }
    }
}

impl crate::error::Error for ParseFloatError {}

#[inline]
fn eq_ascii_ignore_case(a: &[u8], b_lower: &[u8]) -> bool {
    if a.len() != b_lower.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        let c = if a[i] >= b'A' && a[i] <= b'Z' {
            a[i] + 32
        } else {
            a[i]
        };
        if c != b_lower[i] {
            return false;
        }
        i += 1;
    }
    true
}

struct ParsedDecimal<'a> {
    negative: bool,
    mantissa: u64,
    exp10: i64,
    many_digits: bool,
    int_digits: &'a [u8],
    frac_digits: &'a [u8],
}

enum ParseSpecial<'a> {
    Inf(bool),
    Nan(bool),
    Finite(ParsedDecimal<'a>),
}

fn parse_decimal(src: &str) -> Result<ParseSpecial<'_>, ParseFloatError> {
    let bytes = src.as_bytes();
    if bytes.is_empty() {
        return Err(ParseFloatError {
            kind: FloatErrorKind::Empty,
        });
    }

    let mut pos = 0usize;
    let negative = match bytes[0] {
        b'-' => {
            pos = 1;
            true
        }
        b'+' => {
            pos = 1;
            false
        }
        _ => false,
    };

    let rest = &bytes[pos..];
    if rest.is_empty() {
        return Err(ParseFloatError {
            kind: FloatErrorKind::Invalid,
        });
    }

    if eq_ascii_ignore_case(rest, b"inf") || eq_ascii_ignore_case(rest, b"infinity") {
        return Ok(ParseSpecial::Inf(negative));
    }
    if eq_ascii_ignore_case(rest, b"nan") {
        return Ok(ParseSpecial::Nan(negative));
    }

    let int_start = pos;
    while pos < bytes.len() && bytes[pos] >= b'0' && bytes[pos] <= b'9' {
        pos += 1;
    }
    let int_digits = &bytes[int_start..pos];

    let mut frac_digits: &[u8] = &[];
    if pos < bytes.len() && bytes[pos] == b'.' {
        pos += 1;
        let frac_start = pos;
        while pos < bytes.len() && bytes[pos] >= b'0' && bytes[pos] <= b'9' {
            pos += 1;
        }
        frac_digits = &bytes[frac_start..pos];
    }

    if int_digits.is_empty() && frac_digits.is_empty() {
        return Err(ParseFloatError {
            kind: FloatErrorKind::Invalid,
        });
    }

    let mut exp_parsed: i64 = 0;
    if pos < bytes.len() {
        if bytes[pos] != b'e' && bytes[pos] != b'E' {
            return Err(ParseFloatError {
                kind: FloatErrorKind::Invalid,
            });
        }
        pos += 1;
        if pos >= bytes.len() {
            return Err(ParseFloatError {
                kind: FloatErrorKind::Invalid,
            });
        }
        let exp_neg = match bytes[pos] {
            b'-' => {
                pos += 1;
                true
            }
            b'+' => {
                pos += 1;
                false
            }
            _ => false,
        };
        if pos >= bytes.len() || !(bytes[pos] >= b'0' && bytes[pos] <= b'9') {
            return Err(ParseFloatError {
                kind: FloatErrorKind::Invalid,
            });
        }
        while pos < bytes.len() {
            let b = bytes[pos];
            if b < b'0' || b > b'9' {
                return Err(ParseFloatError {
                    kind: FloatErrorKind::Invalid,
                });
            }
            if exp_parsed < 1_000_000 {
                exp_parsed = exp_parsed * 10 + (b - b'0') as i64;
            }
            pos += 1;
        }
        if exp_neg {
            exp_parsed = -exp_parsed;
        }
    }

    // Build up to 19 significant digits into `mantissa`
    let mut mantissa: u64 = 0;
    let mut sig_digits = 0usize;
    let mut many_digits = false;
    let mut total_frac_for_exp: i64 = 0;
    let mut seen_nonzero = false;
    let mut int_sig_skipped: i64 = 0;

    let mut i = 0;
    while i < int_digits.len() {
        let d = (int_digits[i] - b'0') as u64;
        if d != 0 || seen_nonzero {
            seen_nonzero = true;
            if sig_digits < 19 {
                mantissa = mantissa * 10 + d;
                sig_digits += 1;
            } else {
                int_sig_skipped += 1;
                if d != 0 {
                    many_digits = true;
                }
            }
        }
        i += 1;
    }

    let mut j = 0;
    while j < frac_digits.len() {
        let d = (frac_digits[j] - b'0') as u64;
        if d != 0 || seen_nonzero {
            seen_nonzero = true;
            if sig_digits < 19 {
                mantissa = mantissa * 10 + d;
                sig_digits += 1;
                total_frac_for_exp += 1;
            } else if d != 0 {
                many_digits = true;
            }
        } else {
            total_frac_for_exp += 1;
        }
        j += 1;
    }

    let exp10 = exp_parsed + int_sig_skipped - total_frac_for_exp;

    Ok(ParseSpecial::Finite(ParsedDecimal {
        negative,
        mantissa,
        exp10,
        many_digits,
        int_digits,
        frac_digits,
    }))
}

#[derive(Clone, Copy)]
struct FloatFormat {
    mant_bits: u32,
    exp_bias: i32,
    min_exp: i32,
    max_exp: i32,
}

const F64_FMT: FloatFormat = FloatFormat {
    mant_bits: 52,
    exp_bias: 1023,
    min_exp: -1022,
    max_exp: 1023,
};

const F32_FMT: FloatFormat = FloatFormat {
    mant_bits: 23,
    exp_bias: 127,
    min_exp: -126,
    max_exp: 127,
};

/// Stack-allocated arbitrary-precision unsigned integer up to `48 * 32 = 1536` bits.
#[derive(Clone, Copy)]
struct BigInt {
    len: usize,
    limbs: [u32; 48],
}

impl BigInt {
    #[inline]
    const fn zero() -> Self {
        BigInt {
            len: 0,
            limbs: [0u32; 48],
        }
    }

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
        if carry != 0 && self.len < 48 {
            self.limbs[self.len] = carry as u32;
            self.len += 1;
        }
    }

    fn add_u32(&mut self, add: u32) {
        let mut carry = add as u64;
        let mut i = 0;
        while carry != 0 && i < self.len {
            let sum = (self.limbs[i] as u64) + carry;
            self.limbs[i] = sum as u32;
            carry = sum >> 32;
            i += 1;
        }
        if carry != 0 && self.len < 48 {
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
            let new_len = if self.len + word_shift <= 48 {
                self.len + word_shift
            } else {
                48
            };
            let mut i = new_len;
            while i > word_shift {
                i -= 1;
                self.limbs[i] = self.limbs[i - word_shift];
            }
            let mut z = 0;
            while z < word_shift && z < 48 {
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
            if carry != 0 && self.len < 48 {
                self.limbs[self.len] = carry;
                self.len += 1;
            }
        }
    }

    fn mul_pow5(&mut self, mut exp: u32) {
        const POW5_13: u32 = 1_220_703_125;
        while exp >= 13 {
            self.mul_u32(POW5_13);
            exp -= 13;
        }
        if exp > 0 {
            let mut f = 1u32;
            let mut i = 0;
            while i < exp {
                f *= 5;
                i += 1;
            }
            self.mul_u32(f);
        }
    }
}

/// Computes normalized 128-bit approximation of `5^q` (MSB = 1) along with its base-2 shift.
/// Returns `(mant_128_hi_64, mant_128_lo_64, exact_or_truncated, exp2)`?
/// Even simpler: computes `((hi, lo), exp2)` for `5^q` where `2^127 <= (hi, lo) < 2^128`
/// by binary exponentiation on 128-bit normalized `(u64, u64)`!
fn normalized_pow5(q: i32) -> (u64, u64, i32) {
    // Normalize `5^1` = 5 * 2^0 -> (5 << 125, -125)
    // Wait: for negative q, invert via 256-bit / exact division of 2^N / 5^(-q) or use BigInt!
    // Actually we can compute exact normalized 128-bit `(hi, lo)` + `exp2` via fast binary exponentiation for q >= 0,
    // and via 128-bit reciprocal or BigInt division for q < 0!
    // Even cleaner: compute `5^|q|` in BigInt (or 128-bit square-and-multiply), then extract top 128 bits!
    // Wait: for negative `q` (`q` in `-350..0`), `5^|q|` takes at most 812 bits (26 limbs!).
    // Extracting `(2^(shift) / 5^|q|)` top 128 bits is ALSO tiny (~10 lines of BigInt division)!
    if q >= 0 {
        // Binary exponentiation of normalized (hi, lo) with 128-bit upper product:
        //Wait: since q <= 310, BigInt::pow5(q) is <= 720 bits (23 limbs), takes <100 cycles!
        let mut p = BigInt::from_u64(1);
        p.mul_pow5(q as u32);
        let top_limb = p.limbs[p.len - 1];
        let lz = top_limb.leading_zeros() as i32;
        let total_bits = (p.len as i32) * 32 - lz;
        let exp2 = total_bits - 128;
        // Extract top 128 bits starting at bit (total_bits - 1) down to (total_bits - 128):
        let (hi, lo) = extract_top_128(&p, total_bits);
        (hi, lo, exp2)
    } else {
        // Need top 128 bits of 5^q = 1 / 5^(-q):
        // Scale numerator = 2^N where N = ceil(log2(5^(-q))) + 129, divide by 5^(-q).
        let aq = (-q) as u32;
        let mut denom = BigInt::from_u64(1);
        denom.mul_pow5(aq);
        let d_top = denom.limbs[denom.len - 1];
        let d_bits = (denom.len as i32) * 32 - (d_top.leading_zeros() as i32);
        // Quotient `2^(d_bits + 128) / denom` has ~128..129 bits!
        // Compute 129 quotient bits cleanly by restoring binary division!
        let num_shift = d_bits + 128;
        let mut rem = BigInt::from_u64(1);
        // Start rem at 2^(d_bits - 1), perform 129 steps of compare-subtract!
        rem.mul_pow2((d_bits - 1) as u32);
        let mut q_hi: u64 = 0;
        let mut q_lo: u64 = 0;
        let mut bit = 129usize;
        // Wait: 2^(d_bits - 1) < denom? If d_bits == 1 (denom=1), handled below.
        if denom.len == 1 && denom.limbs[0] == 1 {
            return (1u64 << 63, 0u64, -127);
        }
        // Align first step so rem < denom:
        let mut q_bits_generated = 0usize;
        let mut first_one_seen = false;
        let mut step_exp = -(d_bits - 1);
        let mut total_steps = 0i32;
        let _ = (num_shift, &mut bit);
        while q_bits_generated < 128 {
            rem.mul_pow2(1);
            total_steps += 1;
            let ge = rem.cmp(&denom) >= 0;
            if ge {
                rem.sub_in_place_checked(&denom);
            }
            if ge || first_one_seen {
                if !first_one_seen {
                    first_one_seen = true;
                    step_exp = -(d_bits - 1) - total_steps;
                }
                q_hi = (q_hi << 1) | (q_lo >> 63);
                q_lo = (q_lo << 1) | (if ge { 1 } else { 0 });
                q_bits_generated += 1;
            }
        }
        let exp2 = step_exp - 127;
        (q_hi, q_lo, exp2)
    }
}

impl BigInt {
    fn sub_in_place_checked(&mut self, other: &Self) {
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

fn extract_top_128(p: &BigInt, total_bits: i32) -> (u64, u64) {
    let get_u32 = |idx: i32| -> u32 {
        if idx < 0 || (idx as usize) >= p.len {
            0
        } else {
            p.limbs[idx as usize]
        }
    };
    let top_idx = (total_bits - 1) / 32;
    let bit_in_top = ((total_bits - 1) % 32) as u32; // 0..=31
    let mut words = [0u32; 5];
    let mut k = 0;
    while k < 5 {
        words[k] = get_u32(top_idx - (k as i32));
        k += 1;
    }
    let shift_left = 31 - bit_in_top;
    let w0 = if shift_left == 0 {
        words[0]
    } else {
        (words[0] << shift_left) | (words[1] >> (32 - shift_left))
    };
    let w1 = if shift_left == 0 {
        words[1]
    } else {
        (words[1] << shift_left) | (words[2] >> (32 - shift_left))
    };
    let w2 = if shift_left == 0 {
        words[2]
    } else {
        (words[2] << shift_left) | (words[3] >> (32 - shift_left))
    };
    let w3 = if shift_left == 0 {
        words[3]
    } else {
        (words[3] << shift_left) | (words[4] >> (32 - shift_left))
    };
    let hi = ((w0 as u64) << 32) | (w1 as u64);
    let lo = ((w2 as u64) << 32) | (w3 as u64);
    (hi, lo)
}

#[inline]
fn full_mul_u64(a: u64, b: u64) -> (u64, u64) {
    let p = (a as u128) * (b as u128);
    ((p >> 64) as u64, p as u64)
}

/// Eisel-Lemire algorithm returning `Option<(mantissa, biased_exp)>`.
fn eisel_lemire(mant: u64, exp10: i32, fmt: FloatFormat) -> crate::option::Option<(u64, i32)> {
    use crate::option::Option::{None, Some};
    if exp10 < -342 || exp10 > 308 {
        return None;
    }
    let (pow5_hi, pow5_lo, pow5_exp2) = normalized_pow5(exp10);
    let lz = mant.leading_zeros();
    let w = mant << lz;

    let (ph, pl) = full_mul_u64(w, pow5_hi);
    let mut upper = ph;
    let mut lower = pl;
    if (upper & 0x1ff) == 0x1ff {
        let (lh, _) = full_mul_u64(w, pow5_lo);
        let (sum, ov) = lower.overflowing_add(lh);
        lower = sum;
        if ov {
            upper = upper.wrapping_add(1);
        }
        // Ambiguity check:
        if lower == u64::MAX && (upper & 0x1ff) == 0x1ff {
            return None;
        }
    }

    let upperbit = (upper >> 63) as i32;
    let mant_shift = (64 - fmt.mant_bits as i32 - 3) + upperbit;
    let mut ieee_mant = upper >> (mant_shift as u32);
    let below_mask = (1u64 << (mant_shift as u32)) - 1;
    // Exactness / halfway ambiguity check before rounding:
    if lower == 0 && (upper & below_mask) == 0 && (exp10 < 0 || exp10 > 22) {
        return None;
    }

    // Round to nearest, ties to even:
    let round_bit = (ieee_mant & 1) != 0;
    let is_halfway = round_bit && lower == 0 && (upper & below_mask) == 0;
    if is_halfway {
        return None;
    }

    ieee_mant += ieee_mant & 1;
    ieee_mant >>= 1;

    let mut exp2 = 128 + pow5_exp2 + exp10 - (lz as i32) + 62 + upperbit;

    if ieee_mant >= (1u64 << (fmt.mant_bits + 1)) {
        ieee_mant >>= 1;
        exp2 += 1;
    }

    let biased_exp = exp2 + fmt.exp_bias;
    if biased_exp <= 0 || biased_exp >= 2 * fmt.exp_bias + 1 {
        return None;
    }
    Some((ieee_mant & ((1u64 << fmt.mant_bits) - 1), biased_exp))
}

/// Exact BigInt fallback converting parsed decimal into exact IEEE-754 bits (round-half-to-even).
fn big_decimal_to_ieee_bits(d: &ParsedDecimal<'_>, fmt: FloatFormat) -> u64 {
    let sign_bit = if d.negative {
        1u64 << (if fmt.mant_bits == 52 { 63 } else { 31 })
    } else {
        0u64
    };
    let inf_exp = (fmt.exp_bias * 2 + 1) as u64;
    let inf_bits = sign_bit | (inf_exp << fmt.mant_bits);

    // Quick bound checks for extreme exponents
    if d.mantissa == 0 {
        return sign_bit;
    }

    let mut dec = BigInt::zero();
    let mut truncated_nonzero = false;

    let dec_exp10: i64 = if !d.many_digits {
        dec = BigInt::from_u64(d.mantissa);
        d.exp10
    } else {
        let mut total_sig = 0usize;
        let mut int_sig = 0i64;
        let mut frac_sig = 0i64;
        let mut first19_int_skip = 0i64;
        let mut first19_frac_count = 0i64;
        let mut first19_cnt = 0usize;
        let mut nz = false;

        let mut i = 0;
        while i < d.int_digits.len() {
            let dig = d.int_digits[i] - b'0';
            if dig != 0 || nz {
                nz = true;
                if first19_cnt < 19 {
                    first19_cnt += 1;
                } else {
                    first19_int_skip += 1;
                }
                if total_sig < 360 {
                    dec.mul_u32(10);
                    dec.add_u32(dig as u32);
                    total_sig += 1;
                } else {
                    int_sig += 1;
                    if dig != 0 {
                        truncated_nonzero = true;
                    }
                }
            }
            i += 1;
        }
        let mut j = 0;
        while j < d.frac_digits.len() {
            let dig = d.frac_digits[j] - b'0';
            if dig != 0 || nz {
                nz = true;
                if first19_cnt < 19 {
                    first19_cnt += 1;
                    first19_frac_count += 1;
                }
                if total_sig < 360 {
                    dec.mul_u32(10);
                    dec.add_u32(dig as u32);
                    total_sig += 1;
                    frac_sig += 1;
                } else if dig != 0 {
                    truncated_nonzero = true;
                }
            } else {
                first19_frac_count += 1;
                frac_sig += 1;
            }
            j += 1;
        }
        let exp_parsed = d.exp10 - first19_int_skip + first19_frac_count;
        exp_parsed + int_sig - frac_sig
    };

    if dec_exp10 > 350 {
        return inf_bits;
    }
    if dec_exp10 < -400 {
        return sign_bit;
    }

    // Approximate bit position of MSB of `dec * 10^dec_exp10`:
    let dec_bits = (dec.len as i32) * 32 - (dec.limbs[dec.len - 1].leading_zeros() as i32);
    // log2(dec * 10^dec_exp10) ~= dec_bits + dec_exp10 * 3.321928
    let approx_exp2 = dec_bits + (((dec_exp10 * 3_483_268) >> 20) as i32) - 1;

    if approx_exp2 > fmt.max_exp + 2 {
        return inf_bits;
    }
    if approx_exp2 < fmt.min_exp - (fmt.mant_bits as i32) - 4 {
        return sign_bit;
    }

    // Find exact binary exponent e2 and integer significand m_bin by comparing `dec * 5^|k| * ...` against powers of 2!
    // We want to test candidate IEEE float (m_cand * 2^e_cand) vs dec * 10^dec_exp10.
    // Represent dec * 10^dec_exp10 = num / den:
    // Start by computing exact `e2_min` = fmt.min_exp - fmt.mant_bits.
    // First find `e2` such that `2^e2 <= dec * 10^dec_exp10 < 2^(e2 + 1)`:
    let mut e2 = approx_exp2 - 3;
    loop {
        // Compare dec * 10^dec_exp10 vs 2^(e2 + 1)
        let cmp = compare_dec_vs_pow2(&dec, dec_exp10, truncated_nonzero, 1, e2 + 1);
        if cmp >= 0 {
            e2 += 1;
        } else {
            break;
        }
    }

    if e2 > fmt.max_exp {
        return inf_bits;
    }

    let min_subnormal_e = fmt.min_exp - (fmt.mant_bits as i32);
    if e2 < min_subnormal_e - 1 {
        return sign_bit;
    }

    // Determine target shift and biased exponent
    let (biased_exp, shift_e) = if e2 < fmt.min_exp {
        (0i32, min_subnormal_e)
    } else {
        (e2 + fmt.exp_bias, e2 - (fmt.mant_bits as i32))
    };

    // Binary search m in [0 ..= 2^(mant_bits + 1)] (only mant_bits + 1 iterations = max 54 steps!)
    // Actually we want `m` such that `m * 2^shift_e <= dec_val < (m + 1) * 2^shift_e`:
    let m_hi_bound = 1u64 << (fmt.mant_bits + 1);
    let mut m: u64 = 0;
    let mut bit = 1u64 << fmt.mant_bits;
    while bit > 0 {
        let cand = m | bit;
        if cand < m_hi_bound && compare_dec_vs_pow2(&dec, dec_exp10, truncated_nonzero, cand, shift_e) >= 0
        {
            m = cand;
        }
        bit >>= 1;
    }

    // Compare `dec_val` against midpoint `(2 * m + 1) * 2^(shift_e - 1)` for round-half-to-even!
    let cmp_half =
        compare_dec_vs_pow2(&dec, dec_exp10, truncated_nonzero, 2 * m + 1, shift_e - 1);
    let round_up = if cmp_half > 0 {
        true
    } else if cmp_half < 0 {
        false
    } else {
        (m & 1) != 0
    };

    if round_up {
        m += 1;
    }

    if biased_exp == 0 {
        if m >= (1u64 << fmt.mant_bits) {
            return sign_bit | (1u64 << fmt.mant_bits);
        }
        return sign_bit | m;
    }

    if m >= (1u64 << (fmt.mant_bits + 1)) {
        let next_exp = biased_exp + 1;
        if next_exp >= (fmt.exp_bias * 2 + 1) {
            return inf_bits;
        }
        return sign_bit | ((next_exp as u64) << fmt.mant_bits);
    }

    let frac = m & ((1u64 << fmt.mant_bits) - 1);
    sign_bit | ((biased_exp as u64) << fmt.mant_bits) | frac
}

/// Compares `(dec * 10^dec_exp10 + eps)` against `rhs_mant * 2^rhs_exp2`.
/// Returns -1, 0, or 1.
fn compare_dec_vs_pow2(
    dec: &BigInt,
    dec_exp10: i64,
    has_sticky: bool,
    rhs_mant: u64,
    rhs_exp2: i32,
) -> i32 {
    // Compare `dec * 5^dec_exp10 * 2^dec_exp10` vs `rhs_mant * 2^rhs_exp2`:
    let mut lhs = *dec;
    let mut rhs = BigInt::from_u64(rhs_mant);

    if dec_exp10 >= 0 {
        lhs.mul_pow5(dec_exp10 as u32);
    } else {
        rhs.mul_pow5((-dec_exp10) as u32);
    }

    let lhs_pow2 = dec_exp10;
    let rhs_pow2 = rhs_exp2 as i64;
    if lhs_pow2 > rhs_pow2 {
        lhs.mul_pow2((lhs_pow2 - rhs_pow2) as u32);
    } else if rhs_pow2 > lhs_pow2 {
        rhs.mul_pow2((rhs_pow2 - lhs_pow2) as u32);
    }

    let c = lhs.cmp(&rhs);
    if c == 0 && has_sticky {
        1
    } else {
        c
    }
}

const POW10_F64: [f64; 23] = [
    1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16,
    1e17, 1e18, 1e19, 1e20, 1e21, 1e22,
];

/// Parses an `f64` from decimal string slice with full IEEE-754 exactness.
pub fn parse_f64(src: &str) -> Result<f64, ParseFloatError> {
    let d = match parse_decimal(src) {
        Ok(ParseSpecial::Inf(neg)) => {
            return Ok(if neg { f64::NEG_INFINITY } else { f64::INFINITY })
        }
        Ok(ParseSpecial::Nan(neg)) => {
            let bits = 0x7ff8_0000_0000_0000u64 | if neg { 1u64 << 63 } else { 0 };
            return Ok(f64::from_bits(bits));
        }
        Ok(ParseSpecial::Finite(d)) => d,
        Err(e) => return Err(e),
    };

    if d.mantissa == 0 {
        return Ok(if d.negative { -0.0 } else { 0.0 });
    }

    // Fast path for exact representable mantissa + small power of 10
    if !d.many_digits && d.mantissa <= 9_007_199_254_740_991 && d.exp10 >= -22 && d.exp10 <= 22 {
        let mut val = d.mantissa as f64;
        if d.exp10 < 0 {
            val /= POW10_F64[(-d.exp10) as usize];
        } else if d.exp10 > 0 {
            val *= POW10_F64[d.exp10 as usize];
        }
        return Ok(if d.negative { -val } else { val });
    }

    if !d.many_digits && d.exp10 >= -342 && d.exp10 <= 308 {
        if let crate::option::Option::Some((frac, biased)) =
            eisel_lemire(d.mantissa, d.exp10 as i32, F64_FMT)
        {
            let sign = if d.negative { 1u64 << 63 } else { 0 };
            return Ok(f64::from_bits(sign | ((biased as u64) << 52) | frac));
        }
    }

    Ok(f64::from_bits(big_decimal_to_ieee_bits(&d, F64_FMT)))
}

const POW10_F32: [f32; 11] = [
    1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10,
];

/// Parses an `f32` from decimal string slice with full IEEE-754 exactness.
pub fn parse_f32(src: &str) -> Result<f32, ParseFloatError> {
    let d = match parse_decimal(src) {
        Ok(ParseSpecial::Inf(neg)) => {
            return Ok(if neg { f32::NEG_INFINITY } else { f32::INFINITY })
        }
        Ok(ParseSpecial::Nan(neg)) => {
            let bits = 0x7fc0_0000u32 | if neg { 1u32 << 31 } else { 0 };
            return Ok(f32::from_bits(bits));
        }
        Ok(ParseSpecial::Finite(d)) => d,
        Err(e) => return Err(e),
    };

    if d.mantissa == 0 {
        return Ok(if d.negative { -0.0 } else { 0.0 });
    }

    if !d.many_digits && d.mantissa <= 16_777_215 && d.exp10 >= -10 && d.exp10 <= 10 {
        let mut val = d.mantissa as f32;
        if d.exp10 < 0 {
            val /= POW10_F32[(-d.exp10) as usize];
        } else if d.exp10 > 0 {
            val *= POW10_F32[d.exp10 as usize];
        }
        return Ok(if d.negative { -val } else { val });
    }

    if !d.many_digits && d.exp10 >= -65 && d.exp10 <= 45 {
        if let crate::option::Option::Some((frac, biased)) =
            eisel_lemire(d.mantissa, d.exp10 as i32, F32_FMT)
        {
            let sign = if d.negative { 1u32 << 31 } else { 0 };
            return Ok(f32::from_bits(sign | ((biased as u32) << 23) | (frac as u32)));
        }
    }

    Ok(f32::from_bits(big_decimal_to_ieee_bits(&d, F32_FMT) as u32))
}
