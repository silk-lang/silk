/*
 * Silk C Runtime Support Library: Floating-Point & Complex Helpers (`RT-2`, §9.15)
 *
 * Freestanding IEEE-754 round-to-nearest-even (RNE) implementations of:
 *   1. Soft binary16 (`__extendhfsf2`, `__truncsfhf2`, `__truncdfhf2`)
 *   2. Soft binary128 (`__addtf3`, `__subtf3`, `__multf3`, `__divtf3`,
 *      `__eqtf2`..`__unordtf2`, and f32/f64/i32/u32/i64/u64/i128/u128 conversions)
 *   3. Soft x87 80-bit extended (`__addxf3`, `__subxf3`, `__mulxf3`, `__divxf3`,
 *      `__eqxf2`..`__unordxf2`, and f32/f64/i32/u32/i64/u64 conversions)
 *   4. ISO C23 Annex G.5.1 complex multiply & divide
 *      (`__mulsc3`, `__muldc3`, `__mulxc3`, `__multc3`,
 *       `__divsc3`, `__divdc3`, `__divxc3`, `__divtc3`)
 *
 * Uses `SILK_RT_PREFIX(name)` for conflict-free differential parity testing.
 * Compiles cleanly with `-std=c11 -nostdinc -I compiler/headers/c -Wall -Wextra -Werror -pedantic-errors`.
 */

#define SILK_RUNTIME 1
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifndef SILK_RT_PREFIX
#define SILK_RT_PREFIX(name) name
#endif

__extension__ typedef __int128 silk_i128;
__extension__ typedef unsigned __int128 silk_u128;

#if defined(__SIZEOF_FLOAT128__)
__extension__ typedef __float128 silk_f128;
#elif defined(__aarch64__)
typedef _Float128 silk_f128;
#elif defined(__LDBL_MANT_DIG__) && __LDBL_MANT_DIG__ == 113
typedef long double silk_f128;
#else
typedef struct {
  uint64_t lo;
  uint64_t hi;
} silk_f128;
#endif

#if defined(__LDBL_MANT_DIG__) && __LDBL_MANT_DIG__ == 64
typedef long double silk_xf80;
#else
typedef struct {
  uint64_t sig;
  uint16_t sign_exp;
  uint16_t pad[3];
} silk_xf80;
#endif

#if defined(__LDBL_MANT_DIG__) && __LDBL_MANT_DIG__ == 64
/* A record of two comes back in memory, and this in two registers of the x87 unit. */
typedef _Complex long double silk_cxdouble;
#else
typedef struct {
  silk_xf80 re;
  silk_xf80 im;
} silk_cxdouble;
#endif

/* What a comparison of binary128 gives. On x86-64 callers from other compilers test all 64 bits of it. */
#if defined(__wasm__)
typedef int silk_cmp;
#else
typedef long silk_cmp;
#endif

typedef struct {
  silk_f128 re;
  silk_f128 im;
} silk_cf128;

/* ============================================================================
 * Internal byte-copy & 128-bit unsigned arithmetic helpers (zero libc deps)
 * ============================================================================ */

static void silk_rt_memcpy(void *dst, const void *src, size_t n) {
  unsigned char *d = (unsigned char *)dst;
  const unsigned char *s = (const unsigned char *)src;
  for (size_t i = 0; i < n; i++) {
    d[i] = s[i];
  }
}

static uint32_t f32_to_u32(float x) {
  uint32_t u;
  silk_rt_memcpy(&u, &x, 4u);
  return u;
}

static float u32_to_f32(uint32_t u) {
  float x;
  silk_rt_memcpy(&x, &u, 4u);
  return x;
}

static uint64_t f64_to_u64(double x) {
  uint64_t u;
  silk_rt_memcpy(&u, &x, 8u);
  return u;
}

static double u64_to_f64(uint64_t u) {
  double x;
  silk_rt_memcpy(&x, &u, 8u);
  return x;
}

typedef struct {
  uint64_t lo;
  uint64_t hi;
} u128_p;

typedef struct {
  uint64_t w[4];
} u256_p;

static u128_p f128_to_bits(silk_f128 x) {
  u128_p b;
  silk_rt_memcpy(&b, &x, 16u);
  return b;
}

static silk_f128 bits_to_f128(u128_p b) {
  silk_f128 x;
  silk_rt_memcpy(&x, &b, 16u);
  return x;
}

static int u64_clz(uint64_t v) {
  return v == 0ULL ? 64 : __builtin_clzll(v);
}

static int u128_clz(u128_p a) {
  if (a.hi != 0ULL) { return u64_clz(a.hi); }
  return 64 + u64_clz(a.lo);
}

static bool u128_is_zero(u128_p a) {
  return a.hi == 0ULL && a.lo == 0ULL;
}

static int u128_cmp(u128_p a, u128_p b) {
  if (a.hi != b.hi) { return a.hi < b.hi ? -1 : 1; }
  if (a.lo != b.lo) { return a.lo < b.lo ? -1 : 1; }
  return 0;
}

static u128_p u128_add(u128_p a, u128_p b) {
  u128_p r;
  r.lo = a.lo + b.lo;
  r.hi = a.hi + b.hi + (r.lo < a.lo ? 1ULL : 0ULL);
  return r;
}

static u128_p u128_sub(u128_p a, u128_p b) {
  u128_p r;
  r.lo = a.lo - b.lo;
  r.hi = a.hi - b.hi - (a.lo < b.lo ? 1ULL : 0ULL);
  return r;
}

static u128_p u128_shl(u128_p a, int s) {
  u128_p r = { 0ULL, 0ULL };
  if (s <= 0) { return a; }
  if (s >= 128) { return r; }
  if (s >= 64) {
    r.hi = a.lo << (s - 64);
    r.lo = 0ULL;
  } else {
    r.hi = (a.hi << s) | (a.lo >> (64 - s));
    r.lo = a.lo << s;
  }
  return r;
}

static u128_p u128_shr(u128_p a, int s) {
  u128_p r = { 0ULL, 0ULL };
  if (s <= 0) { return a; }
  if (s >= 128) { return r; }
  if (s >= 64) {
    r.lo = a.hi >> (s - 64);
    r.hi = 0ULL;
  } else {
    r.lo = (a.lo >> s) | (a.hi << (64 - s));
    r.hi = a.hi >> s;
  }
  return r;
}

static u128_p u128_shr_sticky(u128_p a, int s) {
  if (s <= 0) { return a; }
  if (s >= 128) {
    u128_p r = { u128_is_zero(a) ? 0ULL : 1ULL, 0ULL };
    return r;
  }
  u128_p r = u128_shr(a, s);
  uint64_t lost = 0ULL;
  if (s >= 64) {
    lost = a.lo;
    int rem = s - 64;
    if (rem > 0) {
      lost |= (a.hi & ((1ULL << rem) - 1ULL));
    }
  } else {
    lost = a.lo & ((1ULL << s) - 1ULL);
  }
  if (lost != 0ULL) {
    r.lo |= 1ULL;
  }
  return r;
}

static u128_p u64_mul_wide(uint64_t a, uint64_t b) {
  silk_u128 p = (silk_u128)a * (silk_u128)b;
  u128_p r;
  r.lo = (uint64_t)p;
  r.hi = (uint64_t)(p >> 64);
  return r;
}

static u256_p u128_mul_wide(u128_p a, u128_p b) {
  u128_p ll = u64_mul_wide(a.lo, b.lo);
  u128_p lh = u64_mul_wide(a.lo, b.hi);
  u128_p hl = u64_mul_wide(a.hi, b.lo);
  u128_p hh = u64_mul_wide(a.hi, b.hi);

  u256_p out;
  out.w[0] = ll.lo;

  uint64_t c1 = 0ULL;
  uint64_t s1 = ll.hi + lh.lo;
  if (s1 < ll.hi) { c1++; }
  uint64_t s1b = s1 + hl.lo;
  if (s1b < s1) { c1++; }
  out.w[1] = s1b;

  uint64_t c2 = 0ULL;
  uint64_t s2 = hh.lo + lh.hi;
  if (s2 < hh.lo) { c2++; }
  uint64_t s2b = s2 + hl.hi;
  if (s2b < s2) { c2++; }
  uint64_t s2c = s2b + c1;
  if (s2c < s2b) { c2++; }
  out.w[2] = s2c;
  out.w[3] = hh.hi + c2;
  return out;
}

/* The C ABIs below pass a binary16 number in a register for floating-point numbers. */
#if defined(__x86_64__) || defined(__aarch64__)
typedef _Float16 silk_f16;
#else
typedef uint16_t silk_f16;
#endif

static uint16_t f16_to_bits(silk_f16 x) {
  union { silk_f16 f; uint16_t u; } v;
  v.f = x;
  return v.u;
}

static silk_f16 bits_to_f16(uint16_t u) {
  union { uint16_t u; silk_f16 f; } v;
  v.u = u;
  return v.f;
}

/* ============================================================================
 * 1. IEEE-754 binary16 (half precision: 1-5-10, bias 15)
 * ============================================================================ */

static float half_bits_to_f32(uint16_t a) {
  uint32_t sign = (uint32_t)(a >> 15) << 31;
  uint32_t exp = (uint32_t)((a >> 10) & 0x1Fu);
  uint32_t frac = (uint32_t)(a & 0x3FFu);
  if (exp == 0u) {
    if (frac == 0u) {
      return u32_to_f32(sign);
    }
    int32_t e = 127 - 14;
    while ((frac & 0x400u) == 0u) {
      frac <<= 1;
      e--;
    }
    frac &= 0x3FFu;
    return u32_to_f32(sign | ((uint32_t)e << 23) | (frac << 13));
  }
  if (exp == 31u) {
    if (frac == 0u) {
      return u32_to_f32(sign | 0x7F800000u);
    }
    return u32_to_f32(sign | 0x7FC00000u | (frac << 13));
  }
  uint32_t f_exp = exp + (127u - 15u);
  return u32_to_f32(sign | (f_exp << 23) | (frac << 13));
}

static uint16_t f32_to_half_bits(float a) {
  uint32_t u = f32_to_u32(a);
  uint16_t sign = (uint16_t)((u >> 16) & 0x8000u);
  uint32_t exp = (u >> 23) & 0xFFu;
  uint32_t frac = u & 0x7FFFFFu;

  if (exp == 255u) {
    if (frac == 0u) {
      return (uint16_t)(sign | 0x7C00u);
    }
    return (uint16_t)(sign | 0x7E00u | (uint16_t)(frac >> 13));
  }
  if (exp == 0u) {
    return sign;
  }
  int32_t unbiased = (int32_t)exp - 127;
  if (unbiased > 15) {
    return (uint16_t)(sign | 0x7C00u);
  }
  if (unbiased >= -14) {
    uint32_t h_exp = (uint32_t)(unbiased + 15);
    uint32_t top = frac >> 13;
    uint32_t round_bit = (frac >> 12) & 1u;
    uint32_t sticky = (frac & 0xFFFu) != 0u ? 1u : 0u;
    if (round_bit && (sticky || (top & 1u))) {
      top++;
      if (top == 0x400u) {
        top = 0u;
        h_exp++;
      }
    }
    if (h_exp >= 31u) {
      return (uint16_t)(sign | 0x7C00u);
    }
    return (uint16_t)(sign | (uint16_t)(h_exp << 10) | (uint16_t)top);
  }
  int32_t shift = (-14 - unbiased) + 13;
  if (shift > 25) {
    return sign;
  }
  uint32_t sig = 0x800000u | frac;
  uint32_t top = (shift < 32) ? (sig >> shift) : 0u;
  uint32_t round_bit = (sig >> (shift - 1)) & 1u;
  uint32_t sticky = (sig & ((1u << (shift - 1)) - 1u)) != 0u ? 1u : 0u;
  if (round_bit && (sticky || (top & 1u))) {
    top++;
  }
  return (uint16_t)(sign | (uint16_t)top);
}

static uint16_t f64_to_half_bits(double a) {
  uint64_t u = f64_to_u64(a);
  uint16_t sign = (uint16_t)((u >> 48) & 0x8000u);
  uint32_t exp = (uint32_t)((u >> 52) & 0x7FFu);
  uint64_t frac = u & 0x000FFFFFFFFFFFFFULL;

  if (exp == 2047u) {
    if (frac == 0ULL) {
      return (uint16_t)(sign | 0x7C00u);
    }
    return (uint16_t)(sign | 0x7E00u | (uint16_t)(frac >> 42));
  }
  if (exp == 0u) {
    return sign;
  }
  int32_t unbiased = (int32_t)exp - 1023;
  if (unbiased > 15) {
    return (uint16_t)(sign | 0x7C00u);
  }
  if (unbiased >= -14) {
    uint32_t h_exp = (uint32_t)(unbiased + 15);
    uint32_t top = (uint32_t)(frac >> 42);
    uint32_t round_bit = (uint32_t)((frac >> 41) & 1ULL);
    uint32_t sticky = (frac & ((1ULL << 41) - 1ULL)) != 0ULL ? 1u : 0u;
    if (round_bit && (sticky || (top & 1u))) {
      top++;
      if (top == 0x400u) {
        top = 0u;
        h_exp++;
      }
    }
    if (h_exp >= 31u) {
      return (uint16_t)(sign | 0x7C00u);
    }
    return (uint16_t)(sign | (uint16_t)(h_exp << 10) | (uint16_t)top);
  }
  int32_t shift = (-14 - unbiased) + 42;
  if (shift > 54) {
    return sign;
  }
  uint64_t sig = (1ULL << 52) | frac;
  uint32_t top = (uint32_t)(sig >> shift);
  uint32_t round_bit = (uint32_t)((sig >> (shift - 1)) & 1ULL);
  uint32_t sticky = (sig & ((1ULL << (shift - 1)) - 1ULL)) != 0ULL ? 1u : 0u;
  if (round_bit && (sticky || (top & 1u))) {
    top++;
  }
  return (uint16_t)(sign | (uint16_t)top);
}

float SILK_RT_PREFIX(__extendhfsf2)(silk_f16 a) {
  return half_bits_to_f32(f16_to_bits(a));
}

silk_f16 SILK_RT_PREFIX(__truncsfhf2)(float a) {
  return bits_to_f16(f32_to_half_bits(a));
}

silk_f16 SILK_RT_PREFIX(__truncdfhf2)(double a) {
  return bits_to_f16(f64_to_half_bits(a));
}

/* ============================================================================
 * 2. IEEE-754 binary128 (quad precision: 1-15-112, bias 16383)
 * ============================================================================ */

#define F128_EXP_MASK   0x7FFFu
#define F128_FRAC_HI    0x0000FFFFFFFFFFFFULL
#define F128_IMP_BIT_HI 0x0001000000000000ULL
#define F128_QNAN_HI    0x7FFF800000000000ULL

static u128_p f128_make_inf(uint32_t sign) {
  u128_p r = { 0ULL, ((uint64_t)sign << 63) | 0x7FFF000000000000ULL };
  return r;
}

static u128_p f128_make_zero(uint32_t sign) {
  u128_p r = { 0ULL, (uint64_t)sign << 63 };
  return r;
}

static u128_p f128_make_qnan(void) {
  u128_p r = { 0ULL, F128_QNAN_HI };
  return r;
}

static bool f128_is_nan_b(u128_p a) {
  uint32_t exp = (uint32_t)((a.hi >> 48) & F128_EXP_MASK);
  return exp == F128_EXP_MASK && (((a.hi & F128_FRAC_HI) != 0ULL) || a.lo != 0ULL);
}

static bool f128_is_inf_b(u128_p a) {
  uint32_t exp = (uint32_t)((a.hi >> 48) & F128_EXP_MASK);
  return exp == F128_EXP_MASK && (a.hi & F128_FRAC_HI) == 0ULL && a.lo == 0ULL;
}

static bool f128_is_zero_b(u128_p a) {
  return ((a.hi & 0x7FFFFFFFFFFFFFFFULL) == 0ULL) && (a.lo == 0ULL);
}

static u128_p f128_quiet_nan(u128_p a) {
  a.hi |= F128_QNAN_HI;
  return a;
}

/* Pack normalized sig with implicit 1 at bit 115 (3 guard/round/sticky bits in lo[2:0]). */
static u128_p f128_round_pack(uint32_t sign, int32_t exp, u128_p sig) {
  if (exp <= 0) {
    int32_t shift = 1 - exp;
    sig = u128_shr_sticky(sig, shift);
    exp = 0;
  }
  uint64_t grs = sig.lo & 7ULL;
  uint64_t lsb = (sig.lo >> 3) & 1ULL;
  sig = u128_shr(sig, 3);
  if (grs > 4ULL || (grs == 4ULL && lsb != 0ULL)) {
    u128_p one = { 1ULL, 0ULL };
    sig = u128_add(sig, one);
  }
  if (exp == 0) {
    if ((sig.hi & F128_IMP_BIT_HI) != 0ULL) {
      exp = 1;
    }
  } else if ((sig.hi & (F128_IMP_BIT_HI << 1)) != 0ULL) {
    sig = u128_shr(sig, 1);
    exp++;
  }
  if (exp >= 0x7FFF) {
    return f128_make_inf(sign);
  }
  u128_p out;
  out.lo = sig.lo;
  out.hi = ((uint64_t)sign << 63) | ((uint64_t)(uint32_t)exp << 48) | (sig.hi & F128_FRAC_HI);
  return out;
}

/* Unpack finite non-zero binary128 into normalized sig with implicit 1 at bit 112. */
static void f128_unpack_norm112(u128_p a, uint32_t *sign, int32_t *exp, u128_p *sig) {
  *sign = (uint32_t)(a.hi >> 63);
  int32_t raw_exp = (int32_t)((a.hi >> 48) & F128_EXP_MASK);
  u128_p m = { a.lo, a.hi & F128_FRAC_HI };
  if (raw_exp == 0) {
    int lz = u128_clz(m);
    int shift = lz - 15;
    *sig = u128_shl(m, shift);
    *exp = 1 - shift;
  } else {
    m.hi |= F128_IMP_BIT_HI;
    *sig = m;
    *exp = raw_exp;
  }
}

static u128_p f128_add_core(u128_p a, u128_p b, bool sub_b) {
  if (sub_b) {
    b.hi ^= 0x8000000000000000ULL;
  }
  if (f128_is_nan_b(a)) { return f128_quiet_nan(a); }
  if (f128_is_nan_b(b)) { return f128_quiet_nan(b); }

  uint32_t sa = (uint32_t)(a.hi >> 63);
  uint32_t sb = (uint32_t)(b.hi >> 63);
  bool a_inf = f128_is_inf_b(a);
  bool b_inf = f128_is_inf_b(b);
  if (a_inf || b_inf) {
    if (a_inf && b_inf && sa != sb) { return f128_make_qnan(); }
    return a_inf ? a : b;
  }
  if (f128_is_zero_b(a)) {
    if (f128_is_zero_b(b)) { return f128_make_zero(sa & sb); }
    return b;
  }
  if (f128_is_zero_b(b)) {
    return a;
  }

  int32_t ea, eb;
  u128_p ma, mb;
  f128_unpack_norm112(a, &sa, &ea, &ma);
  f128_unpack_norm112(b, &sb, &eb, &mb);

  /* Ensure |a| >= |b|. */
  if (ea < eb || (ea == eb && u128_cmp(ma, mb) < 0)) {
    uint32_t ts = sa; sa = sb; sb = ts;
    int32_t te = ea; ea = eb; eb = te;
    u128_p tm = ma; ma = mb; mb = tm;
  }

  /* Shift to bit 115 (3 guard/round/sticky bits). */
  ma = u128_shl(ma, 3);
  mb = u128_shl(mb, 3);
  int32_t diff = ea - eb;
  if (diff > 0) {
    mb = u128_shr_sticky(mb, diff);
  }

  if (sa == sb) {
    u128_p sum = u128_add(ma, mb);
    if ((sum.hi & (F128_IMP_BIT_HI << 4)) != 0ULL) {
      sum = u128_shr_sticky(sum, 1);
      ea++;
    }
    return f128_round_pack(sa, ea, sum);
  }

  u128_p res = u128_sub(ma, mb);
  if (u128_is_zero(res)) {
    return f128_make_zero(0u);
  }
  int lz = u128_clz(res);
  int shift = lz - 12; /* target MSB at bit 115 => 12 leading zeros */
  if (shift > 0) {
    res = u128_shl(res, shift);
    ea -= shift;
  } else if (shift < 0) {
    res = u128_shr_sticky(res, -shift);
    ea += -shift;
  }
  return f128_round_pack(sa, ea, res);
}

silk_f128 SILK_RT_PREFIX(__addtf3)(silk_f128 a, silk_f128 b) {
  return bits_to_f128(f128_add_core(f128_to_bits(a), f128_to_bits(b), false));
}

silk_f128 SILK_RT_PREFIX(__subtf3)(silk_f128 a, silk_f128 b) {
  return bits_to_f128(f128_add_core(f128_to_bits(a), f128_to_bits(b), true));
}

silk_f128 SILK_RT_PREFIX(__multf3)(silk_f128 a_in, silk_f128 b_in) {
  u128_p a = f128_to_bits(a_in);
  u128_p b = f128_to_bits(b_in);
  if (f128_is_nan_b(a)) { return bits_to_f128(f128_quiet_nan(a)); }
  if (f128_is_nan_b(b)) { return bits_to_f128(f128_quiet_nan(b)); }
  uint32_t sign = (uint32_t)((a.hi ^ b.hi) >> 63);
  bool a_inf = f128_is_inf_b(a), b_inf = f128_is_inf_b(b);
  bool a_zero = f128_is_zero_b(a), b_zero = f128_is_zero_b(b);
  if (a_inf || b_inf) {
    if (a_zero || b_zero) { return bits_to_f128(f128_make_qnan()); }
    return bits_to_f128(f128_make_inf(sign));
  }
  if (a_zero || b_zero) {
    return bits_to_f128(f128_make_zero(sign));
  }

  uint32_t sa, sb;
  int32_t ea, eb;
  u128_p ma, mb;
  f128_unpack_norm112(a, &sa, &ea, &ma);
  f128_unpack_norm112(b, &sb, &eb, &mb);

  int32_t exp = ea + eb - 16383;
  u256_p p = u128_mul_wide(ma, mb);

  /* Product of two 113-bit values has MSB at bit 224 or bit 225. */
  int shift_out = 109; /* maps bit 224 -> bit 115 */
  if ((p.w[3] & (1ULL << 33)) != 0ULL) {
    shift_out = 110;   /* maps bit 225 -> bit 115 */
    exp++;
  }
  /* Extract bits [shift_out .. shift_out+115] from p (shift_out is 109 or 110: in w[1..3]). */
  int k = shift_out - 64; /* 45 or 46 */
  u128_p sig;
  sig.lo = (p.w[1] >> k) | (p.w[2] << (64 - k));
  sig.hi = (p.w[2] >> k) | (p.w[3] << (64 - k));
  uint64_t sticky = p.w[0] | (p.w[1] & ((1ULL << k) - 1ULL));
  if (sticky != 0ULL) {
    sig.lo |= 1ULL;
  }
  return bits_to_f128(f128_round_pack(sign, exp, sig));
}

silk_f128 SILK_RT_PREFIX(__divtf3)(silk_f128 a_in, silk_f128 b_in) {
  u128_p a = f128_to_bits(a_in);
  u128_p b = f128_to_bits(b_in);
  if (f128_is_nan_b(a)) { return bits_to_f128(f128_quiet_nan(a)); }
  if (f128_is_nan_b(b)) { return bits_to_f128(f128_quiet_nan(b)); }
  uint32_t sign = (uint32_t)((a.hi ^ b.hi) >> 63);
  bool a_inf = f128_is_inf_b(a), b_inf = f128_is_inf_b(b);
  bool a_zero = f128_is_zero_b(a), b_zero = f128_is_zero_b(b);
  if (a_inf) {
    if (b_inf) { return bits_to_f128(f128_make_qnan()); }
    return bits_to_f128(f128_make_inf(sign));
  }
  if (b_inf) {
    return bits_to_f128(f128_make_zero(sign));
  }
  if (b_zero) {
    if (a_zero) { return bits_to_f128(f128_make_qnan()); }
    return bits_to_f128(f128_make_inf(sign));
  }
  if (a_zero) {
    return bits_to_f128(f128_make_zero(sign));
  }

  uint32_t sa, sb;
  int32_t ea, eb;
  u128_p ma, mb;
  f128_unpack_norm112(a, &sa, &ea, &ma);
  f128_unpack_norm112(b, &sb, &eb, &mb);

  int32_t exp = ea - eb + 16383;
  if (u128_cmp(ma, mb) < 0) {
    ma = u128_shl(ma, 1);
    exp--;
  }

  u128_p rem = ma;
  u128_p q = { 0ULL, 0ULL };
  for (int bit = 115; bit >= 1; bit--) {
    if (u128_cmp(rem, mb) >= 0) {
      rem = u128_sub(rem, mb);
      if (bit >= 64) {
        q.hi |= (1ULL << (bit - 64));
      } else {
        q.lo |= (1ULL << bit);
      }
    }
    rem = u128_shl(rem, 1);
  }
  if (!u128_is_zero(rem)) {
    q.lo |= 1ULL;
  }
  return bits_to_f128(f128_round_pack(sign, exp, q));
}

static int f128_cmp_ordered(u128_p a, u128_p b) {
  if (f128_is_zero_b(a) && f128_is_zero_b(b)) { return 0; }
  uint32_t sa = (uint32_t)(a.hi >> 63);
  uint32_t sb = (uint32_t)(b.hi >> 63);
  if (sa != sb) { return sa ? -1 : 1; }
  u128_p ma = { a.lo, a.hi & 0x7FFFFFFFFFFFFFFFULL };
  u128_p mb = { b.lo, b.hi & 0x7FFFFFFFFFFFFFFFULL };
  int c = u128_cmp(ma, mb);
  return sa ? -c : c;
}

silk_cmp SILK_RT_PREFIX(__unordtf2)(silk_f128 a, silk_f128 b) {
  return (f128_is_nan_b(f128_to_bits(a)) || f128_is_nan_b(f128_to_bits(b))) ? 1 : 0;
}

silk_cmp SILK_RT_PREFIX(__eqtf2)(silk_f128 a, silk_f128 b) {
  u128_p ba = f128_to_bits(a), bb = f128_to_bits(b);
  if (f128_is_nan_b(ba) || f128_is_nan_b(bb)) { return 1; }
  return f128_cmp_ordered(ba, bb);
}

silk_cmp SILK_RT_PREFIX(__netf2)(silk_f128 a, silk_f128 b) {
  return SILK_RT_PREFIX(__eqtf2)(a, b);
}

silk_cmp SILK_RT_PREFIX(__lttf2)(silk_f128 a, silk_f128 b) {
  u128_p ba = f128_to_bits(a), bb = f128_to_bits(b);
  if (f128_is_nan_b(ba) || f128_is_nan_b(bb)) { return 1; }
  return f128_cmp_ordered(ba, bb);
}

silk_cmp SILK_RT_PREFIX(__letf2)(silk_f128 a, silk_f128 b) {
  return SILK_RT_PREFIX(__lttf2)(a, b);
}

silk_cmp SILK_RT_PREFIX(__gttf2)(silk_f128 a, silk_f128 b) {
  u128_p ba = f128_to_bits(a), bb = f128_to_bits(b);
  if (f128_is_nan_b(ba) || f128_is_nan_b(bb)) { return -1; }
  return f128_cmp_ordered(ba, bb);
}

silk_cmp SILK_RT_PREFIX(__getf2)(silk_f128 a, silk_f128 b) {
  return SILK_RT_PREFIX(__gttf2)(a, b);
}

/* binary128 <-> f32 / f64 / int / u128 / i128 conversions */

silk_f128 SILK_RT_PREFIX(__extendsftf2)(float a) {
  uint32_t u = f32_to_u32(a);
  uint32_t sign = u >> 31;
  uint32_t exp = (u >> 23) & 0xFFu;
  uint32_t frac = u & 0x7FFFFFu;
  if (exp == 255u) {
    if (frac == 0u) { return bits_to_f128(f128_make_inf(sign)); }
    u128_p nan = { 0ULL, ((uint64_t)sign << 63) | F128_QNAN_HI | ((uint64_t)frac << 25) };
    return bits_to_f128(nan);
  }
  if (exp == 0u) {
    if (frac == 0u) { return bits_to_f128(f128_make_zero(sign)); }
    int32_t e = 16383 - 126;
    while ((frac & 0x800000u) == 0u) {
      frac <<= 1;
      e--;
    }
    frac &= 0x7FFFFFu;
    u128_p out = { 0ULL, ((uint64_t)sign << 63) | ((uint64_t)(uint32_t)e << 48) | ((uint64_t)frac << 25) };
    return bits_to_f128(out);
  }
  uint64_t qexp = (uint64_t)exp + (16383ULL - 127ULL);
  u128_p out = { 0ULL, ((uint64_t)sign << 63) | (qexp << 48) | ((uint64_t)frac << 25) };
  return bits_to_f128(out);
}

silk_f128 SILK_RT_PREFIX(__extenddftf2)(double a) {
  uint64_t u = f64_to_u64(a);
  uint32_t sign = (uint32_t)(u >> 63);
  uint32_t exp = (uint32_t)((u >> 52) & 0x7FFu);
  uint64_t frac = u & 0x000FFFFFFFFFFFFFULL;
  if (exp == 2047u) {
    if (frac == 0ULL) { return bits_to_f128(f128_make_inf(sign)); }
    u128_p nan = { frac << 60, ((uint64_t)sign << 63) | F128_QNAN_HI | (frac >> 4) };
    return bits_to_f128(nan);
  }
  if (exp == 0u) {
    if (frac == 0ULL) { return bits_to_f128(f128_make_zero(sign)); }
    int32_t e = 16383 - 1022;
    while ((frac & (1ULL << 52)) == 0ULL) {
      frac <<= 1;
      e--;
    }
    frac &= 0x000FFFFFFFFFFFFFULL;
    u128_p out = { frac << 60, ((uint64_t)sign << 63) | ((uint64_t)(uint32_t)e << 48) | (frac >> 4) };
    return bits_to_f128(out);
  }
  uint64_t qexp = (uint64_t)exp + (16383ULL - 1023ULL);
  u128_p out = { frac << 60, ((uint64_t)sign << 63) | (qexp << 48) | (frac >> 4) };
  return bits_to_f128(out);
}

float SILK_RT_PREFIX(__trunctfsf2)(silk_f128 a_in) {
  u128_p a = f128_to_bits(a_in);
  uint32_t sign = (uint32_t)(a.hi >> 63) << 31;
  if (f128_is_nan_b(a)) {
    return u32_to_f32(sign | 0x7FC00000u | (uint32_t)((a.hi & F128_FRAC_HI) >> 25));
  }
  if (f128_is_inf_b(a)) {
    return u32_to_f32(sign | 0x7F800000u);
  }
  if (f128_is_zero_b(a)) {
    return u32_to_f32(sign);
  }
  uint32_t s_unused;
  int32_t ea;
  u128_p ma;
  f128_unpack_norm112(a, &s_unused, &ea, &ma);
  int32_t unbiased = ea - 16383;
  if (unbiased > 127) {
    return u32_to_f32(sign | 0x7F800000u);
  }
  int32_t shift = 112 - 23; /* 89 */
  int32_t f_exp = unbiased + 127;
  if (f_exp <= 0) {
    shift += 1 - f_exp;
    f_exp = 0;
  }
  /* Shift so bit 26 is implicit 1 (3 grs bits in bits 2..0). */
  u128_p shifted = u128_shr_sticky(ma, shift - 3);
  uint32_t grs = (uint32_t)(shifted.lo & 7ULL);
  uint32_t sig = (uint32_t)(shifted.lo >> 3);
  if (grs > 4u || (grs == 4u && (sig & 1u) != 0u)) {
    sig++;
  }
  if (f_exp == 0) {
    if ((sig & 0x800000u) != 0u) { f_exp = 1; }
  } else if ((sig & 0x1000000u) != 0u) {
    sig >>= 1;
    f_exp++;
  }
  if (f_exp >= 255) {
    return u32_to_f32(sign | 0x7F800000u);
  }
  return u32_to_f32(sign | ((uint32_t)f_exp << 23) | (sig & 0x7FFFFFu));
}

double SILK_RT_PREFIX(__trunctfdf2)(silk_f128 a_in) {
  u128_p a = f128_to_bits(a_in);
  uint64_t sign = a.hi & 0x8000000000000000ULL;
  if (f128_is_nan_b(a)) {
    uint64_t payload = ((a.hi & F128_FRAC_HI) << 4) | (a.lo >> 60);
    return u64_to_f64(sign | 0x7FF8000000000000ULL | payload);
  }
  if (f128_is_inf_b(a)) {
    return u64_to_f64(sign | 0x7FF0000000000000ULL);
  }
  if (f128_is_zero_b(a)) {
    return u64_to_f64(sign);
  }
  uint32_t s_unused;
  int32_t ea;
  u128_p ma;
  f128_unpack_norm112(a, &s_unused, &ea, &ma);
  int32_t unbiased = ea - 16383;
  if (unbiased > 1023) {
    return u64_to_f64(sign | 0x7FF0000000000000ULL);
  }
  int32_t shift = 112 - 52; /* 60 */
  int32_t d_exp = unbiased + 1023;
  if (d_exp <= 0) {
    shift += 1 - d_exp;
    d_exp = 0;
  }
  u128_p shifted = u128_shr_sticky(ma, shift - 3);
  uint64_t grs = shifted.lo & 7ULL;
  uint64_t sig = shifted.lo >> 3;
  if (grs > 4ULL || (grs == 4ULL && (sig & 1ULL) != 0ULL)) {
    sig++;
  }
  if (d_exp == 0) {
    if ((sig & (1ULL << 52)) != 0ULL) { d_exp = 1; }
  } else if ((sig & (1ULL << 53)) != 0ULL) {
    sig >>= 1;
    d_exp++;
  }
  if (d_exp >= 2047) {
    return u64_to_f64(sign | 0x7FF0000000000000ULL);
  }
  return u64_to_f64(sign | ((uint64_t)(uint32_t)d_exp << 52) | (sig & 0x000FFFFFFFFFFFFFULL));
}

static silk_f128 u128_to_f128_signed(u128_p mag, uint32_t sign) {
  if (u128_is_zero(mag)) {
    return bits_to_f128(f128_make_zero(0u));
  }
  int msb = 127 - u128_clz(mag);
  int32_t exp = 16383 + msb;
  u128_p sig;
  if (msb <= 115) {
    sig = u128_shl(mag, 115 - msb);
  } else {
    sig = u128_shr_sticky(mag, msb - 115);
  }
  return bits_to_f128(f128_round_pack(sign, exp, sig));
}

silk_f128 SILK_RT_PREFIX(__floatunsitf)(uint32_t a) {
  u128_p m = { (uint64_t)a, 0ULL };
  return u128_to_f128_signed(m, 0u);
}

silk_f128 SILK_RT_PREFIX(__floatsitf)(int32_t a) {
  uint32_t sign = a < 0 ? 1u : 0u;
  uint64_t mag = sign ? (0ULL - (uint64_t)(int64_t)a) : (uint64_t)a;
  u128_p m = { mag, 0ULL };
  return u128_to_f128_signed(m, sign);
}

silk_f128 SILK_RT_PREFIX(__floatunditf)(uint64_t a) {
  u128_p m = { a, 0ULL };
  return u128_to_f128_signed(m, 0u);
}

silk_f128 SILK_RT_PREFIX(__floatditf)(int64_t a) {
  uint32_t sign = a < 0 ? 1u : 0u;
  uint64_t mag = sign ? (0ULL - (uint64_t)a) : (uint64_t)a;
  u128_p m = { mag, 0ULL };
  return u128_to_f128_signed(m, sign);
}

silk_f128 SILK_RT_PREFIX(__floatuntitf)(silk_u128 a) {
  u128_p m = { (uint64_t)a, (uint64_t)(a >> 64) };
  return u128_to_f128_signed(m, 0u);
}

silk_f128 SILK_RT_PREFIX(__floattitf)(silk_i128 a) {
  uint32_t sign = a < 0 ? 1u : 0u;
  silk_u128 mag = sign ? (0 - (silk_u128)a) : (silk_u128)a;
  u128_p m = { (uint64_t)mag, (uint64_t)(mag >> 64) };
  return u128_to_f128_signed(m, sign);
}

static silk_u128 f128_to_u128_trunc(silk_f128 a_in, uint32_t *out_sign, bool *out_overflow, int max_bits) {
  u128_p a = f128_to_bits(a_in);
  *out_sign = (uint32_t)(a.hi >> 63);
  *out_overflow = false;
  if (f128_is_nan_b(a) || f128_is_zero_b(a)) {
    return 0;
  }
  if (f128_is_inf_b(a)) {
    *out_overflow = true;
    return 0;
  }
  uint32_t s_unused;
  int32_t ea;
  u128_p ma;
  f128_unpack_norm112(a, &s_unused, &ea, &ma);
  int32_t unbiased = ea - 16383;
  if (unbiased < 0) {
    return 0;
  }
  if (unbiased >= max_bits) {
    *out_overflow = true;
    return 0;
  }
  u128_p res = (unbiased >= 112) ? u128_shl(ma, unbiased - 112) : u128_shr(ma, 112 - unbiased);
  return ((silk_u128)res.hi << 64) | (silk_u128)res.lo;
}

uint32_t SILK_RT_PREFIX(__fixunstfsi)(silk_f128 a) {
  uint32_t sign; bool ov;
  silk_u128 v = f128_to_u128_trunc(a, &sign, &ov, 32);
  if (sign) { return 0u; }
  if (ov) { return 0xFFFFFFFFu; }
  return (uint32_t)v;
}

int32_t SILK_RT_PREFIX(__fixtfsi)(silk_f128 a) {
  uint32_t sign; bool ov;
  silk_u128 v = f128_to_u128_trunc(a, &sign, &ov, 31);
  if (ov) { return sign ? (int32_t)0x80000000u : (int32_t)0x7FFFFFFFu; }
  return sign ? -(int32_t)v : (int32_t)v;
}

uint64_t SILK_RT_PREFIX(__fixunstfdi)(silk_f128 a) {
  uint32_t sign; bool ov;
  silk_u128 v = f128_to_u128_trunc(a, &sign, &ov, 64);
  if (sign) { return 0ULL; }
  if (ov) { return 0xFFFFFFFFFFFFFFFFULL; }
  return (uint64_t)v;
}

int64_t SILK_RT_PREFIX(__fixtfdi)(silk_f128 a) {
  uint32_t sign; bool ov;
  silk_u128 v = f128_to_u128_trunc(a, &sign, &ov, 63);
  if (ov) { return sign ? (int64_t)0x8000000000000000ULL : (int64_t)0x7FFFFFFFFFFFFFFFULL; }
  return sign ? -(int64_t)v : (int64_t)v;
}

silk_u128 SILK_RT_PREFIX(__fixunstfti)(silk_f128 a) {
  uint32_t sign; bool ov;
  silk_u128 v = f128_to_u128_trunc(a, &sign, &ov, 128);
  if (sign) { return 0; }
  if (ov) { return ~(silk_u128)0; }
  return v;
}

silk_i128 SILK_RT_PREFIX(__fixtfti)(silk_f128 a) {
  uint32_t sign; bool ov;
  silk_u128 v = f128_to_u128_trunc(a, &sign, &ov, 127);
  if (ov) {
    silk_u128 min_u = (silk_u128)1 << 127;
    return sign ? (silk_i128)min_u : (silk_i128)(min_u - 1);
  }
  return sign ? (silk_i128)(0 - v) : (silk_i128)v;
}

/* ============================================================================
 * 3. Soft x87 80-bit extended (1-15-64 with explicit integer bit, bias 16383)
 * ============================================================================ */

typedef struct {
  uint64_t sig;
  uint16_t se;
} xf80_raw;

static xf80_raw xf80_to_raw(silk_xf80 x) {
  xf80_raw r;
  unsigned char buf[10];
  silk_rt_memcpy(buf, &x, 10u);
  silk_rt_memcpy(&r.sig, buf, 8u);
  silk_rt_memcpy(&r.se, buf + 8, 2u);
  return r;
}

static silk_xf80 raw_to_xf80(xf80_raw r) {
  silk_xf80 x;
  unsigned char buf[16] = { 0 };
  silk_rt_memcpy(buf, &r.sig, 8u);
  silk_rt_memcpy(buf + 8, &r.se, 2u);
  silk_rt_memcpy(&x, buf, sizeof(silk_xf80));
  return x;
}

static xf80_raw xf80_make_inf(uint32_t sign) {
  xf80_raw r = { 0x8000000000000000ULL, (uint16_t)((sign << 15) | 0x7FFFu) };
  return r;
}

static xf80_raw xf80_make_zero(uint32_t sign) {
  xf80_raw r = { 0ULL, (uint16_t)(sign << 15) };
  return r;
}

static xf80_raw xf80_make_qnan(void) {
  xf80_raw r = { 0xC000000000000000ULL, 0x7FFFu };
  return r;
}

static bool xf80_is_nan_r(xf80_raw a) {
  return (a.se & 0x7FFFu) == 0x7FFFu && (a.sig & 0x7FFFFFFFFFFFFFFFULL) != 0ULL;
}

static bool xf80_is_inf_r(xf80_raw a) {
  return (a.se & 0x7FFFu) == 0x7FFFu && (a.sig & 0x7FFFFFFFFFFFFFFFULL) == 0ULL;
}

static bool xf80_is_zero_r(xf80_raw a) {
  return (a.se & 0x7FFFu) == 0u && a.sig == 0ULL;
}

static xf80_raw xf80_quiet_nan(xf80_raw a) {
  a.sig |= 0xC000000000000000ULL;
  return a;
}

/* Pack normalized sig67 with MSB at bit 66 (bits 66..3 = 64-bit significand, bits 2..0 = grs). */
static xf80_raw xf80_round_pack(uint32_t sign, int32_t exp, u128_p sig) {
  if (exp <= 0) {
    sig = u128_shr_sticky(sig, 1 - exp);
    exp = 0;
  }
  uint64_t grs = sig.lo & 7ULL;
  uint64_t lsb = (sig.lo >> 3) & 1ULL;
  sig = u128_shr(sig, 3);
  if (grs > 4ULL || (grs == 4ULL && lsb != 0ULL)) {
    u128_p one = { 1ULL, 0ULL };
    sig = u128_add(sig, one);
  }
  if (exp == 0) {
    if ((sig.lo & 0x8000000000000000ULL) != 0ULL || sig.hi != 0ULL) {
      exp = 1;
    }
  } else if (sig.hi != 0ULL) {
    sig = u128_shr(sig, 1);
    exp++;
  }
  if (exp >= 0x7FFF) {
    return xf80_make_inf(sign);
  }
  xf80_raw out;
  out.sig = sig.lo;
  out.se = (uint16_t)((sign << 15) | (uint32_t)exp);
  return out;
}

static void xf80_unpack_norm64(xf80_raw a, uint32_t *sign, int32_t *exp, uint64_t *sig) {
  *sign = (uint32_t)(a.se >> 15);
  int32_t raw_exp = (int32_t)(a.se & 0x7FFFu);
  uint64_t m = a.sig;
  if (raw_exp == 0) {
    int lz = u64_clz(m);
    *sig = m << lz;
    *exp = 1 - lz;
  } else if ((m & 0x8000000000000000ULL) == 0ULL && m != 0ULL) {
    int lz = u64_clz(m);
    *sig = m << lz;
    *exp = raw_exp - lz;
  } else {
    *sig = m;
    *exp = raw_exp;
  }
}

static xf80_raw xf80_add_core(xf80_raw a, xf80_raw b, bool sub_b) {
  if (sub_b) { b.se ^= 0x8000u; }
  if (xf80_is_nan_r(a)) { return xf80_quiet_nan(a); }
  if (xf80_is_nan_r(b)) { return xf80_quiet_nan(b); }
  uint32_t sa = (uint32_t)(a.se >> 15);
  uint32_t sb = (uint32_t)(b.se >> 15);
  bool a_inf = xf80_is_inf_r(a), b_inf = xf80_is_inf_r(b);
  if (a_inf || b_inf) {
    if (a_inf && b_inf && sa != sb) { return xf80_make_qnan(); }
    return a_inf ? a : b;
  }
  if (xf80_is_zero_r(a)) {
    if (xf80_is_zero_r(b)) { return xf80_make_zero(sa & sb); }
    return b;
  }
  if (xf80_is_zero_r(b)) { return a; }

  int32_t ea, eb;
  uint64_t ma, mb;
  xf80_unpack_norm64(a, &sa, &ea, &ma);
  xf80_unpack_norm64(b, &sb, &eb, &mb);
  if (ea < eb || (ea == eb && ma < mb)) {
    uint32_t ts = sa; sa = sb; sb = ts;
    int32_t te = ea; ea = eb; eb = te;
    uint64_t tm = ma; ma = mb; mb = tm;
  }

  u128_p xa = u128_shl((u128_p){ ma, 0ULL }, 3);
  u128_p xb = u128_shl((u128_p){ mb, 0ULL }, 3);
  int32_t diff = ea - eb;
  if (diff > 0) {
    xb = u128_shr_sticky(xb, diff);
  }
  if (sa == sb) {
    u128_p sum = u128_add(xa, xb);
    if ((sum.hi & 8ULL) != 0ULL) {
      sum = u128_shr_sticky(sum, 1);
      ea++;
    }
    return xf80_round_pack(sa, ea, sum);
  }
  u128_p res = u128_sub(xa, xb);
  if (u128_is_zero(res)) {
    return xf80_make_zero(0u);
  }
  int lz = u128_clz(res);
  int shift = lz - 61; /* target MSB at bit 66 => 61 leading zeros */
  if (shift > 0) {
    res = u128_shl(res, shift);
    ea -= shift;
  } else if (shift < 0) {
    res = u128_shr_sticky(res, -shift);
    ea += -shift;
  }
  return xf80_round_pack(sa, ea, res);
}

silk_xf80 SILK_RT_PREFIX(__addxf3)(silk_xf80 a, silk_xf80 b) {
  return raw_to_xf80(xf80_add_core(xf80_to_raw(a), xf80_to_raw(b), false));
}

silk_xf80 SILK_RT_PREFIX(__subxf3)(silk_xf80 a, silk_xf80 b) {
  return raw_to_xf80(xf80_add_core(xf80_to_raw(a), xf80_to_raw(b), true));
}

silk_xf80 SILK_RT_PREFIX(__mulxf3)(silk_xf80 a_in, silk_xf80 b_in) {
  xf80_raw a = xf80_to_raw(a_in), b = xf80_to_raw(b_in);
  if (xf80_is_nan_r(a)) { return raw_to_xf80(xf80_quiet_nan(a)); }
  if (xf80_is_nan_r(b)) { return raw_to_xf80(xf80_quiet_nan(b)); }
  uint32_t sign = (uint32_t)((a.se ^ b.se) >> 15);
  bool a_inf = xf80_is_inf_r(a), b_inf = xf80_is_inf_r(b);
  bool a_zero = xf80_is_zero_r(a), b_zero = xf80_is_zero_r(b);
  if (a_inf || b_inf) {
    if (a_zero || b_zero) { return raw_to_xf80(xf80_make_qnan()); }
    return raw_to_xf80(xf80_make_inf(sign));
  }
  if (a_zero || b_zero) { return raw_to_xf80(xf80_make_zero(sign)); }

  uint32_t sa, sb;
  int32_t ea, eb;
  uint64_t ma, mb;
  xf80_unpack_norm64(a, &sa, &ea, &ma);
  xf80_unpack_norm64(b, &sb, &eb, &mb);

  int32_t exp = ea + eb - 16383;
  u128_p prod = u64_mul_wide(ma, mb);
  int shift = 60; /* bit 126 -> bit 66 */
  if ((prod.hi & 0x8000000000000000ULL) != 0ULL) {
    shift = 61;   /* bit 127 -> bit 66 */
    exp++;
  }
  u128_p sig = u128_shr_sticky(prod, shift);
  return raw_to_xf80(xf80_round_pack(sign, exp, sig));
}

silk_xf80 SILK_RT_PREFIX(__divxf3)(silk_xf80 a_in, silk_xf80 b_in) {
  xf80_raw a = xf80_to_raw(a_in), b = xf80_to_raw(b_in);
  if (xf80_is_nan_r(a)) { return raw_to_xf80(xf80_quiet_nan(a)); }
  if (xf80_is_nan_r(b)) { return raw_to_xf80(xf80_quiet_nan(b)); }
  uint32_t sign = (uint32_t)((a.se ^ b.se) >> 15);
  bool a_inf = xf80_is_inf_r(a), b_inf = xf80_is_inf_r(b);
  bool a_zero = xf80_is_zero_r(a), b_zero = xf80_is_zero_r(b);
  if (a_inf) {
    if (b_inf) { return raw_to_xf80(xf80_make_qnan()); }
    return raw_to_xf80(xf80_make_inf(sign));
  }
  if (b_inf) { return raw_to_xf80(xf80_make_zero(sign)); }
  if (b_zero) {
    if (a_zero) { return raw_to_xf80(xf80_make_qnan()); }
    return raw_to_xf80(xf80_make_inf(sign));
  }
  if (a_zero) { return raw_to_xf80(xf80_make_zero(sign)); }

  uint32_t sa, sb;
  int32_t ea, eb;
  uint64_t ma, mb;
  xf80_unpack_norm64(a, &sa, &ea, &ma);
  xf80_unpack_norm64(b, &sb, &eb, &mb);

  int32_t exp = ea - eb + 16383;
  u128_p rem = { ma, 0ULL };
  u128_p div = { mb, 0ULL };
  if (u128_cmp(rem, div) < 0) {
    rem = u128_shl(rem, 1);
    exp--;
  }
  u128_p q = { 0ULL, 0ULL };
  for (int bit = 66; bit >= 1; bit--) {
    if (u128_cmp(rem, div) >= 0) {
      rem = u128_sub(rem, div);
      if (bit >= 64) { q.hi |= (1ULL << (bit - 64)); }
      else { q.lo |= (1ULL << bit); }
    }
    rem = u128_shl(rem, 1);
  }
  if (!u128_is_zero(rem)) { q.lo |= 1ULL; }
  return raw_to_xf80(xf80_round_pack(sign, exp, q));
}

static int xf80_cmp_ordered(xf80_raw a, xf80_raw b) {
  if (xf80_is_zero_r(a) && xf80_is_zero_r(b)) { return 0; }
  uint32_t sa = (uint32_t)(a.se >> 15), sb = (uint32_t)(b.se >> 15);
  if (sa != sb) { return sa ? -1 : 1; }
  uint32_t ea = a.se & 0x7FFFu, eb = b.se & 0x7FFFu;
  int c = 0;
  if (ea != eb) { c = ea < eb ? -1 : 1; }
  else if (a.sig != b.sig) { c = a.sig < b.sig ? -1 : 1; }
  return sa ? -c : c;
}

int SILK_RT_PREFIX(__unordxf2)(silk_xf80 a, silk_xf80 b) {
  return (xf80_is_nan_r(xf80_to_raw(a)) || xf80_is_nan_r(xf80_to_raw(b))) ? 1 : 0;
}

int SILK_RT_PREFIX(__eqxf2)(silk_xf80 a, silk_xf80 b) {
  xf80_raw ra = xf80_to_raw(a), rb = xf80_to_raw(b);
  if (xf80_is_nan_r(ra) || xf80_is_nan_r(rb)) { return 1; }
  return xf80_cmp_ordered(ra, rb);
}

int SILK_RT_PREFIX(__nexf2)(silk_xf80 a, silk_xf80 b) { return SILK_RT_PREFIX(__eqxf2)(a, b); }

int SILK_RT_PREFIX(__ltxf2)(silk_xf80 a, silk_xf80 b) {
  xf80_raw ra = xf80_to_raw(a), rb = xf80_to_raw(b);
  if (xf80_is_nan_r(ra) || xf80_is_nan_r(rb)) { return 1; }
  return xf80_cmp_ordered(ra, rb);
}

int SILK_RT_PREFIX(__lexf2)(silk_xf80 a, silk_xf80 b) { return SILK_RT_PREFIX(__ltxf2)(a, b); }

int SILK_RT_PREFIX(__gtxf2)(silk_xf80 a, silk_xf80 b) {
  xf80_raw ra = xf80_to_raw(a), rb = xf80_to_raw(b);
  if (xf80_is_nan_r(ra) || xf80_is_nan_r(rb)) { return -1; }
  return xf80_cmp_ordered(ra, rb);
}

int SILK_RT_PREFIX(__gexf2)(silk_xf80 a, silk_xf80 b) { return SILK_RT_PREFIX(__gtxf2)(a, b); }

/* x87 80-bit extended conversions */

silk_xf80 SILK_RT_PREFIX(__extendsfxf2)(float a) {
  uint32_t u = f32_to_u32(a);
  uint32_t sign = u >> 31, exp = (u >> 23) & 0xFFu, frac = u & 0x7FFFFFu;
  if (exp == 255u) {
    if (frac == 0u) { return raw_to_xf80(xf80_make_inf(sign)); }
    xf80_raw nan = { 0xC000000000000000ULL | ((uint64_t)frac << 40), (uint16_t)((sign << 15) | 0x7FFFu) };
    return raw_to_xf80(nan);
  }
  if (exp == 0u) {
    if (frac == 0u) { return raw_to_xf80(xf80_make_zero(sign)); }
    int32_t e = 16383 - 126;
    while ((frac & 0x800000u) == 0u) { frac <<= 1; e--; }
    xf80_raw out = { (uint64_t)frac << 40, (uint16_t)((sign << 15) | (uint32_t)e) };
    return raw_to_xf80(out);
  }
  xf80_raw out = { 0x8000000000000000ULL | ((uint64_t)frac << 40), (uint16_t)((sign << 15) | (exp + 16383u - 127u)) };
  return raw_to_xf80(out);
}

silk_xf80 SILK_RT_PREFIX(__extenddfxf2)(double a) {
  uint64_t u = f64_to_u64(a);
  uint32_t sign = (uint32_t)(u >> 63), exp = (uint32_t)((u >> 52) & 0x7FFu);
  uint64_t frac = u & 0x000FFFFFFFFFFFFFULL;
  if (exp == 2047u) {
    if (frac == 0ULL) { return raw_to_xf80(xf80_make_inf(sign)); }
    xf80_raw nan = { 0xC000000000000000ULL | (frac << 11), (uint16_t)((sign << 15) | 0x7FFFu) };
    return raw_to_xf80(nan);
  }
  if (exp == 0u) {
    if (frac == 0ULL) { return raw_to_xf80(xf80_make_zero(sign)); }
    int32_t e = 16383 - 1022;
    while ((frac & (1ULL << 52)) == 0ULL) { frac <<= 1; e--; }
    xf80_raw out = { frac << 11, (uint16_t)((sign << 15) | (uint32_t)e) };
    return raw_to_xf80(out);
  }
  xf80_raw out = { 0x8000000000000000ULL | (frac << 11), (uint16_t)((sign << 15) | (exp + 16383u - 1023u)) };
  return raw_to_xf80(out);
}

float SILK_RT_PREFIX(__truncxfsf2)(silk_xf80 a_in) {
  xf80_raw a = xf80_to_raw(a_in);
  uint32_t sign = (uint32_t)(a.se >> 15) << 31;
  if (xf80_is_nan_r(a)) { return u32_to_f32(sign | 0x7FC00000u | (uint32_t)((a.sig & 0x7FFFFFFFFFFFFFFFULL) >> 40)); }
  if (xf80_is_inf_r(a)) { return u32_to_f32(sign | 0x7F800000u); }
  if (xf80_is_zero_r(a)) { return u32_to_f32(sign); }
  uint32_t su; int32_t ea; uint64_t ma;
  xf80_unpack_norm64(a, &su, &ea, &ma);
  int32_t unbiased = ea - 16383;
  if (unbiased > 127) { return u32_to_f32(sign | 0x7F800000u); }
  int32_t shift = 40;
  int32_t f_exp = unbiased + 127;
  if (f_exp <= 0) { shift += 1 - f_exp; f_exp = 0; }
  u128_p sh = u128_shr_sticky((u128_p){ ma, 0ULL }, shift - 3);
  uint32_t grs = (uint32_t)(sh.lo & 7ULL), sig = (uint32_t)(sh.lo >> 3);
  if (grs > 4u || (grs == 4u && (sig & 1u) != 0u)) { sig++; }
  if (f_exp == 0) { if ((sig & 0x800000u) != 0u) { f_exp = 1; } }
  else if ((sig & 0x1000000u) != 0u) { sig >>= 1; f_exp++; }
  if (f_exp >= 255) { return u32_to_f32(sign | 0x7F800000u); }
  return u32_to_f32(sign | ((uint32_t)f_exp << 23) | (sig & 0x7FFFFFu));
}

double SILK_RT_PREFIX(__truncxfdf2)(silk_xf80 a_in) {
  xf80_raw a = xf80_to_raw(a_in);
  uint64_t sign = (uint64_t)(a.se >> 15) << 63;
  if (xf80_is_nan_r(a)) { return u64_to_f64(sign | 0x7FF8000000000000ULL | ((a.sig & 0x7FFFFFFFFFFFFFFFULL) >> 11)); }
  if (xf80_is_inf_r(a)) { return u64_to_f64(sign | 0x7FF0000000000000ULL); }
  if (xf80_is_zero_r(a)) { return u64_to_f64(sign); }
  uint32_t su; int32_t ea; uint64_t ma;
  xf80_unpack_norm64(a, &su, &ea, &ma);
  int32_t unbiased = ea - 16383;
  if (unbiased > 1023) { return u64_to_f64(sign | 0x7FF0000000000000ULL); }
  int32_t shift = 11;
  int32_t d_exp = unbiased + 1023;
  if (d_exp <= 0) { shift += 1 - d_exp; d_exp = 0; }
  u128_p sh = u128_shr_sticky((u128_p){ ma, 0ULL }, shift - 3);
  uint64_t grs = sh.lo & 7ULL, sig = sh.lo >> 3;
  if (grs > 4ULL || (grs == 4ULL && (sig & 1ULL) != 0ULL)) { sig++; }
  if (d_exp == 0) { if ((sig & (1ULL << 52)) != 0ULL) { d_exp = 1; } }
  else if ((sig & (1ULL << 53)) != 0ULL) { sig >>= 1; d_exp++; }
  if (d_exp >= 2047) { return u64_to_f64(sign | 0x7FF0000000000000ULL); }
  return u64_to_f64(sign | ((uint64_t)(uint32_t)d_exp << 52) | (sig & 0x000FFFFFFFFFFFFFULL));
}

static silk_xf80 u64_to_xf80_signed(uint64_t mag, uint32_t sign) {
  if (mag == 0ULL) { return raw_to_xf80(xf80_make_zero(0u)); }
  int lz = u64_clz(mag);
  int32_t exp = 16383 + (63 - lz);
  xf80_raw out = { mag << lz, (uint16_t)((sign << 15) | (uint32_t)exp) };
  return raw_to_xf80(out);
}

silk_xf80 SILK_RT_PREFIX(__floatunsixf)(uint32_t a) { return u64_to_xf80_signed((uint64_t)a, 0u); }
silk_xf80 SILK_RT_PREFIX(__floatsixf)(int32_t a) {
  uint32_t sign = a < 0 ? 1u : 0u;
  return u64_to_xf80_signed(sign ? (0ULL - (uint64_t)(int64_t)a) : (uint64_t)a, sign);
}
silk_xf80 SILK_RT_PREFIX(__floatundixf)(uint64_t a) { return u64_to_xf80_signed(a, 0u); }
silk_xf80 SILK_RT_PREFIX(__floatdixf)(int64_t a) {
  uint32_t sign = a < 0 ? 1u : 0u;
  return u64_to_xf80_signed(sign ? (0ULL - (uint64_t)a) : (uint64_t)a, sign);
}

static uint64_t xf80_to_u64_trunc(silk_xf80 a_in, uint32_t *out_sign, bool *out_ov, int max_bits) {
  xf80_raw a = xf80_to_raw(a_in);
  *out_sign = (uint32_t)(a.se >> 15);
  *out_ov = false;
  if (xf80_is_nan_r(a) || xf80_is_zero_r(a)) { return 0ULL; }
  if (xf80_is_inf_r(a)) { *out_ov = true; return 0ULL; }
  uint32_t su; int32_t ea; uint64_t ma;
  xf80_unpack_norm64(a, &su, &ea, &ma);
  int32_t unbiased = ea - 16383;
  if (unbiased < 0) { return 0ULL; }
  if (unbiased >= max_bits) { *out_ov = true; return 0ULL; }
  return ma >> (63 - unbiased);
}

uint32_t SILK_RT_PREFIX(__fixunsxfsi)(silk_xf80 a) {
  uint32_t s; bool ov; uint64_t v = xf80_to_u64_trunc(a, &s, &ov, 32);
  if (s) { return 0u; }
  return ov ? 0xFFFFFFFFu : (uint32_t)v;
}

int32_t SILK_RT_PREFIX(__fixxfsi)(silk_xf80 a) {
  uint32_t s; bool ov; uint64_t v = xf80_to_u64_trunc(a, &s, &ov, 31);
  if (ov) { return s ? (int32_t)0x80000000u : (int32_t)0x7FFFFFFFu; }
  return s ? -(int32_t)v : (int32_t)v;
}

uint64_t SILK_RT_PREFIX(__fixunsxfdi)(silk_xf80 a) {
  uint32_t s; bool ov; uint64_t v = xf80_to_u64_trunc(a, &s, &ov, 64);
  if (s) { return 0ULL; }
  return ov ? 0xFFFFFFFFFFFFFFFFULL : v;
}

int64_t SILK_RT_PREFIX(__fixxfdi)(silk_xf80 a) {
  uint32_t s; bool ov; uint64_t v = xf80_to_u64_trunc(a, &s, &ov, 63);
  if (ov) { return s ? (int64_t)0x8000000000000000ULL : (int64_t)0x7FFFFFFFFFFFFFFFULL; }
  return s ? -(int64_t)v : (int64_t)v;
}

/* ============================================================================
 * 4. ISO C23 Annex G.5.1 Complex Multiply & Divide (f32, f64, xf80, f128)
 * ============================================================================ */

static float silk_copysignf(float x, float y) {
  return u32_to_f32((f32_to_u32(x) & 0x7FFFFFFFu) | (f32_to_u32(y) & 0x80000000u));
}

static double silk_copysignd(double x, double y) {
  return u64_to_f64((f64_to_u64(x) & 0x7FFFFFFFFFFFFFFFULL) | (f64_to_u64(y) & 0x8000000000000000ULL));
}

static int silk_ilogbf(float x) {
  uint32_t u = f32_to_u32(x) & 0x7FFFFFFFu;
  uint32_t exp = u >> 23;
  if (exp == 0u) {
    if (u == 0u) { return -2147483647; }
    int e = -126;
    while ((u & 0x800000u) == 0u) { u <<= 1; e--; }
    return e;
  }
  if (exp == 255u) { return 2147483647; }
  return (int)exp - 127;
}

static int silk_ilogbd(double x) {
  uint64_t u = f64_to_u64(x) & 0x7FFFFFFFFFFFFFFFULL;
  uint32_t exp = (uint32_t)(u >> 52);
  if (exp == 0u) {
    if (u == 0ULL) { return -2147483647; }
    int e = -1022;
    while ((u & (1ULL << 52)) == 0ULL) { u <<= 1; e--; }
    return e;
  }
  if (exp == 2047u) { return 2147483647; }
  return (int)exp - 1023;
}

static float silk_scalbnf(float x, int n) {
  if (x == 0.0f || __builtin_isnan(x) || __builtin_isinf(x) || n == 0) { return x; }
  while (n > 127) { x *= u32_to_f32(0x7F000000u); n -= 127; }
  while (n < -126) { x *= u32_to_f32(0x00800000u); n += 126; }
  return x * u32_to_f32((uint32_t)(n + 127) << 23);
}

static double silk_scalbnd(double x, int n) {
  if (x == 0.0 || __builtin_isnan(x) || __builtin_isinf(x) || n == 0) { return x; }
  while (n > 1023) { x *= u64_to_f64(0x7FE0000000000000ULL); n -= 1023; }
  while (n < -1022) { x *= u64_to_f64(0x0010000000000000ULL); n += 1022; }
  return x * u64_to_f64((uint64_t)(uint32_t)(n + 1023) << 52);
}

static float silk_fmax_absf(float c, float d) {
  float ac = u32_to_f32(f32_to_u32(c) & 0x7FFFFFFFu);
  float ad = u32_to_f32(f32_to_u32(d) & 0x7FFFFFFFu);
  if (__builtin_isnan(ac)) { return ad; }
  if (__builtin_isnan(ad)) { return ac; }
  return ac >= ad ? ac : ad;
}

static double silk_fmax_absd(double c, double d) {
  double ac = u64_to_f64(f64_to_u64(c) & 0x7FFFFFFFFFFFFFFFULL);
  double ad = u64_to_f64(f64_to_u64(d) & 0x7FFFFFFFFFFFFFFFULL);
  if (__builtin_isnan(ac)) { return ad; }
  if (__builtin_isnan(ad)) { return ac; }
  return ac >= ad ? ac : ad;
}

#ifndef __STDC_NO_COMPLEX__

float _Complex SILK_RT_PREFIX(__mulsc3)(float a, float b, float c, float d) {
  float ac = a * c, bd = b * d, ad = a * d, bc = b * c;
  float x = ac - bd;
  float y = ad + bc;
  if (__builtin_isnan(x) && __builtin_isnan(y)) {
    bool recalc = false;
    if (__builtin_isinf(a) || __builtin_isinf(b)) {
      a = silk_copysignf(__builtin_isinf(a) ? 1.0f : 0.0f, a);
      b = silk_copysignf(__builtin_isinf(b) ? 1.0f : 0.0f, b);
      if (__builtin_isnan(c)) { c = silk_copysignf(0.0f, c); }
      if (__builtin_isnan(d)) { d = silk_copysignf(0.0f, d); }
      recalc = true;
    }
    if (__builtin_isinf(c) || __builtin_isinf(d)) {
      c = silk_copysignf(__builtin_isinf(c) ? 1.0f : 0.0f, c);
      d = silk_copysignf(__builtin_isinf(d) ? 1.0f : 0.0f, d);
      if (__builtin_isnan(a)) { a = silk_copysignf(0.0f, a); }
      if (__builtin_isnan(b)) { b = silk_copysignf(0.0f, b); }
      recalc = true;
    }
    if (!recalc && (__builtin_isinf(ac) || __builtin_isinf(bd) ||
                    __builtin_isinf(ad) || __builtin_isinf(bc))) {
      if (__builtin_isnan(a)) { a = silk_copysignf(0.0f, a); }
      if (__builtin_isnan(b)) { b = silk_copysignf(0.0f, b); }
      if (__builtin_isnan(c)) { c = silk_copysignf(0.0f, c); }
      if (__builtin_isnan(d)) { d = silk_copysignf(0.0f, d); }
      recalc = true;
    }
    if (recalc) {
      x = __builtin_inff() * (a * c - b * d);
      y = __builtin_inff() * (a * d + b * c);
    }
  }
  float _Complex z;
  float parts[2] = { x, y };
  silk_rt_memcpy(&z, parts, sizeof(z));
  return z;
}

double _Complex SILK_RT_PREFIX(__muldc3)(double a, double b, double c, double d) {
  double ac = a * c, bd = b * d, ad = a * d, bc = b * c;
  double x = ac - bd;
  double y = ad + bc;
  if (__builtin_isnan(x) && __builtin_isnan(y)) {
    bool recalc = false;
    if (__builtin_isinf(a) || __builtin_isinf(b)) {
      a = silk_copysignd(__builtin_isinf(a) ? 1.0 : 0.0, a);
      b = silk_copysignd(__builtin_isinf(b) ? 1.0 : 0.0, b);
      if (__builtin_isnan(c)) { c = silk_copysignd(0.0, c); }
      if (__builtin_isnan(d)) { d = silk_copysignd(0.0, d); }
      recalc = true;
    }
    if (__builtin_isinf(c) || __builtin_isinf(d)) {
      c = silk_copysignd(__builtin_isinf(c) ? 1.0 : 0.0, c);
      d = silk_copysignd(__builtin_isinf(d) ? 1.0 : 0.0, d);
      if (__builtin_isnan(a)) { a = silk_copysignd(0.0, a); }
      if (__builtin_isnan(b)) { b = silk_copysignd(0.0, b); }
      recalc = true;
    }
    if (!recalc && (__builtin_isinf(ac) || __builtin_isinf(bd) ||
                    __builtin_isinf(ad) || __builtin_isinf(bc))) {
      if (__builtin_isnan(a)) { a = silk_copysignd(0.0, a); }
      if (__builtin_isnan(b)) { b = silk_copysignd(0.0, b); }
      if (__builtin_isnan(c)) { c = silk_copysignd(0.0, c); }
      if (__builtin_isnan(d)) { d = silk_copysignd(0.0, d); }
      recalc = true;
    }
    if (recalc) {
      x = __builtin_inf() * (a * c - b * d);
      y = __builtin_inf() * (a * d + b * c);
    }
  }
  double _Complex z;
  double parts[2] = { x, y };
  silk_rt_memcpy(&z, parts, sizeof(z));
  return z;
}

float _Complex SILK_RT_PREFIX(__divsc3)(float a, float b, float c, float d) {
  int ilogab = 0;
  int ilogcd = 0;
  float maxab = silk_fmax_absf(a, b);
  float maxcd = silk_fmax_absf(c, d);
  if (__builtin_isfinite(maxab) && maxab != 0.0f) {
    ilogab = silk_ilogbf(maxab);
    a = silk_scalbnf(a, -ilogab);
    b = silk_scalbnf(b, -ilogab);
  }
  if (__builtin_isfinite(maxcd) && maxcd != 0.0f) {
    ilogcd = silk_ilogbf(maxcd);
    c = silk_scalbnf(c, -ilogcd);
    d = silk_scalbnf(d, -ilogcd);
  }
  float denom = c * c + d * d;
  float x = silk_scalbnf((a * c + b * d) / denom, ilogab - ilogcd);
  float y = silk_scalbnf((b * c - a * d) / denom, ilogab - ilogcd);
  if (__builtin_isnan(x) && __builtin_isnan(y)) {
    if (denom == 0.0f && (!__builtin_isnan(a) || !__builtin_isnan(b))) {
      x = silk_copysignf(__builtin_inff(), c) * a;
      y = silk_copysignf(__builtin_inff(), c) * b;
    } else if ((__builtin_isinf(a) || __builtin_isinf(b)) &&
               __builtin_isfinite(c) && __builtin_isfinite(d)) {
      a = silk_copysignf(__builtin_isinf(a) ? 1.0f : 0.0f, a);
      b = silk_copysignf(__builtin_isinf(b) ? 1.0f : 0.0f, b);
      x = __builtin_inff() * (a * c + b * d);
      y = __builtin_inff() * (b * c - a * d);
    } else if (__builtin_isinf(maxcd) && __builtin_isfinite(a) && __builtin_isfinite(b)) {
      c = silk_copysignf(__builtin_isinf(c) ? 1.0f : 0.0f, c);
      d = silk_copysignf(__builtin_isinf(d) ? 1.0f : 0.0f, d);
      x = 0.0f * (a * c + b * d);
      y = 0.0f * (b * c - a * d);
    }
  }
  float _Complex z;
  float parts[2] = { x, y };
  silk_rt_memcpy(&z, parts, sizeof(z));
  return z;
}

double _Complex SILK_RT_PREFIX(__divdc3)(double a, double b, double c, double d) {
  int ilogab = 0;
  int ilogcd = 0;
  double maxab = silk_fmax_absd(a, b);
  double maxcd = silk_fmax_absd(c, d);
  if (__builtin_isfinite(maxab) && maxab != 0.0) {
    ilogab = silk_ilogbd(maxab);
    a = silk_scalbnd(a, -ilogab);
    b = silk_scalbnd(b, -ilogab);
  }
  if (__builtin_isfinite(maxcd) && maxcd != 0.0) {
    ilogcd = silk_ilogbd(maxcd);
    c = silk_scalbnd(c, -ilogcd);
    d = silk_scalbnd(d, -ilogcd);
  }
  double denom = c * c + d * d;
  double x = silk_scalbnd((a * c + b * d) / denom, ilogab - ilogcd);
  double y = silk_scalbnd((b * c - a * d) / denom, ilogab - ilogcd);
  if (__builtin_isnan(x) && __builtin_isnan(y)) {
    if (denom == 0.0 && (!__builtin_isnan(a) || !__builtin_isnan(b))) {
      x = silk_copysignd(__builtin_inf(), c) * a;
      y = silk_copysignd(__builtin_inf(), c) * b;
    } else if ((__builtin_isinf(a) || __builtin_isinf(b)) &&
               __builtin_isfinite(c) && __builtin_isfinite(d)) {
      a = silk_copysignd(__builtin_isinf(a) ? 1.0 : 0.0, a);
      b = silk_copysignd(__builtin_isinf(b) ? 1.0 : 0.0, b);
      x = __builtin_inf() * (a * c + b * d);
      y = __builtin_inf() * (b * c - a * d);
    } else if (__builtin_isinf(maxcd) && __builtin_isfinite(a) && __builtin_isfinite(b)) {
      c = silk_copysignd(__builtin_isinf(c) ? 1.0 : 0.0, c);
      d = silk_copysignd(__builtin_isinf(d) ? 1.0 : 0.0, d);
      x = 0.0 * (a * c + b * d);
      y = 0.0 * (b * c - a * d);
    }
  }
  double _Complex z;
  double parts[2] = { x, y };
  silk_rt_memcpy(&z, parts, sizeof(z));
  return z;
}

#endif /* !__STDC_NO_COMPLEX__ */

/* Soft x87 extended complex multiply & divide (__mulxc3, __divxc3) */

static silk_xf80 xf80_copysign_val(double mag, silk_xf80 s_from) {
  xf80_raw r = xf80_to_raw(SILK_RT_PREFIX(__extenddfxf2)(mag));
  xf80_raw s = xf80_to_raw(s_from);
  r.se = (uint16_t)((r.se & 0x7FFFu) | (s.se & 0x8000u));
  return raw_to_xf80(r);
}

static silk_xf80 xf80_scalbn(silk_xf80 x, int n) {
  xf80_raw r = xf80_to_raw(x);
  if (xf80_is_zero_r(r) || xf80_is_nan_r(r) || xf80_is_inf_r(r) || n == 0) { return x; }
  uint32_t s; int32_t e; uint64_t m;
  xf80_unpack_norm64(r, &s, &e, &m);
  return raw_to_xf80(xf80_round_pack(s, e + n, u128_shl((u128_p){ m, 0ULL }, 3)));
}

silk_cxdouble SILK_RT_PREFIX(__mulxc3)(silk_xf80 a, silk_xf80 b, silk_xf80 c, silk_xf80 d) {
  silk_xf80 ac = SILK_RT_PREFIX(__mulxf3)(a, c);
  silk_xf80 bd = SILK_RT_PREFIX(__mulxf3)(b, d);
  silk_xf80 ad = SILK_RT_PREFIX(__mulxf3)(a, d);
  silk_xf80 bc = SILK_RT_PREFIX(__mulxf3)(b, c);
  silk_xf80 x = SILK_RT_PREFIX(__subxf3)(ac, bd);
  silk_xf80 y = SILK_RT_PREFIX(__addxf3)(ad, bc);
  if (xf80_is_nan_r(xf80_to_raw(x)) && xf80_is_nan_r(xf80_to_raw(y))) {
    bool recalc = false;
    if (xf80_is_inf_r(xf80_to_raw(a)) || xf80_is_inf_r(xf80_to_raw(b))) {
      a = xf80_copysign_val(xf80_is_inf_r(xf80_to_raw(a)) ? 1.0 : 0.0, a);
      b = xf80_copysign_val(xf80_is_inf_r(xf80_to_raw(b)) ? 1.0 : 0.0, b);
      if (xf80_is_nan_r(xf80_to_raw(c))) { c = xf80_copysign_val(0.0, c); }
      if (xf80_is_nan_r(xf80_to_raw(d))) { d = xf80_copysign_val(0.0, d); }
      recalc = true;
    }
    if (xf80_is_inf_r(xf80_to_raw(c)) || xf80_is_inf_r(xf80_to_raw(d))) {
      c = xf80_copysign_val(xf80_is_inf_r(xf80_to_raw(c)) ? 1.0 : 0.0, c);
      d = xf80_copysign_val(xf80_is_inf_r(xf80_to_raw(d)) ? 1.0 : 0.0, d);
      if (xf80_is_nan_r(xf80_to_raw(a))) { a = xf80_copysign_val(0.0, a); }
      if (xf80_is_nan_r(xf80_to_raw(b))) { b = xf80_copysign_val(0.0, b); }
      recalc = true;
    }
    if (!recalc && (xf80_is_inf_r(xf80_to_raw(ac)) || xf80_is_inf_r(xf80_to_raw(bd)) ||
                    xf80_is_inf_r(xf80_to_raw(ad)) || xf80_is_inf_r(xf80_to_raw(bc)))) {
      if (xf80_is_nan_r(xf80_to_raw(a))) { a = xf80_copysign_val(0.0, a); }
      if (xf80_is_nan_r(xf80_to_raw(b))) { b = xf80_copysign_val(0.0, b); }
      if (xf80_is_nan_r(xf80_to_raw(c))) { c = xf80_copysign_val(0.0, c); }
      if (xf80_is_nan_r(xf80_to_raw(d))) { d = xf80_copysign_val(0.0, d); }
      recalc = true;
    }
    if (recalc) {
      silk_xf80 inf = raw_to_xf80(xf80_make_inf(0u));
      x = SILK_RT_PREFIX(__mulxf3)(inf, SILK_RT_PREFIX(__subxf3)(SILK_RT_PREFIX(__mulxf3)(a, c), SILK_RT_PREFIX(__mulxf3)(b, d)));
      y = SILK_RT_PREFIX(__mulxf3)(inf, SILK_RT_PREFIX(__addxf3)(SILK_RT_PREFIX(__mulxf3)(a, d), SILK_RT_PREFIX(__mulxf3)(b, c)));
    }
  }
  silk_xf80 parts[2] = { x, y };
  silk_cxdouble z;
  silk_rt_memcpy(&z, parts, sizeof(z));
  return z;
}

silk_cxdouble SILK_RT_PREFIX(__divxc3)(silk_xf80 a, silk_xf80 b, silk_xf80 c, silk_xf80 d) {
  xf80_raw ra = xf80_to_raw(a), rb = xf80_to_raw(b);
  xf80_raw rc = xf80_to_raw(c), rd = xf80_to_raw(d);
  bool a_fin = !xf80_is_nan_r(ra) && !xf80_is_inf_r(ra);
  bool b_fin = !xf80_is_nan_r(rb) && !xf80_is_inf_r(rb);
  bool c_fin = !xf80_is_nan_r(rc) && !xf80_is_inf_r(rc);
  bool d_fin = !xf80_is_nan_r(rd) && !xf80_is_inf_r(rd);
  int ilogab = 0;
  int ilogcd = 0;
  if (a_fin && b_fin && (!xf80_is_zero_r(ra) || !xf80_is_zero_r(rb))) {
    int32_t ea = -20000, eb = -20000;
    uint32_t su; uint64_t mu;
    if (!xf80_is_zero_r(ra)) { xf80_unpack_norm64(ra, &su, &ea, &mu); ea -= 16383; }
    if (!xf80_is_zero_r(rb)) { xf80_unpack_norm64(rb, &su, &eb, &mu); eb -= 16383; }
    ilogab = ea > eb ? ea : eb;
    a = xf80_scalbn(a, -ilogab);
    b = xf80_scalbn(b, -ilogab);
  }
  if (c_fin && d_fin && (!xf80_is_zero_r(rc) || !xf80_is_zero_r(rd))) {
    int32_t ec = -20000, ed = -20000;
    uint32_t su; uint64_t mu;
    if (!xf80_is_zero_r(rc)) { xf80_unpack_norm64(rc, &su, &ec, &mu); ec -= 16383; }
    if (!xf80_is_zero_r(rd)) { xf80_unpack_norm64(rd, &su, &ed, &mu); ed -= 16383; }
    ilogcd = ec > ed ? ec : ed;
    c = xf80_scalbn(c, -ilogcd);
    d = xf80_scalbn(d, -ilogcd);
  }
  silk_xf80 denom = SILK_RT_PREFIX(__addxf3)(SILK_RT_PREFIX(__mulxf3)(c, c), SILK_RT_PREFIX(__mulxf3)(d, d));
  silk_xf80 num_x = SILK_RT_PREFIX(__addxf3)(SILK_RT_PREFIX(__mulxf3)(a, c), SILK_RT_PREFIX(__mulxf3)(b, d));
  silk_xf80 num_y = SILK_RT_PREFIX(__subxf3)(SILK_RT_PREFIX(__mulxf3)(b, c), SILK_RT_PREFIX(__mulxf3)(a, d));
  silk_xf80 x = xf80_scalbn(SILK_RT_PREFIX(__divxf3)(num_x, denom), ilogab - ilogcd);
  silk_xf80 y = xf80_scalbn(SILK_RT_PREFIX(__divxf3)(num_y, denom), ilogab - ilogcd);
  if (xf80_is_nan_r(xf80_to_raw(x)) && xf80_is_nan_r(xf80_to_raw(y))) {
    if (xf80_is_zero_r(xf80_to_raw(denom)) && (!xf80_is_nan_r(ra) || !xf80_is_nan_r(rb))) {
      silk_xf80 sinf = raw_to_xf80(xf80_make_inf((uint32_t)(rc.se >> 15)));
      x = SILK_RT_PREFIX(__mulxf3)(sinf, a);
      y = SILK_RT_PREFIX(__mulxf3)(sinf, b);
    } else if ((xf80_is_inf_r(ra) || xf80_is_inf_r(rb)) && c_fin && d_fin) {
      a = xf80_copysign_val(xf80_is_inf_r(ra) ? 1.0 : 0.0, a);
      b = xf80_copysign_val(xf80_is_inf_r(rb) ? 1.0 : 0.0, b);
      silk_xf80 inf = raw_to_xf80(xf80_make_inf(0u));
      x = SILK_RT_PREFIX(__mulxf3)(inf, SILK_RT_PREFIX(__addxf3)(SILK_RT_PREFIX(__mulxf3)(a, c), SILK_RT_PREFIX(__mulxf3)(b, d)));
      y = SILK_RT_PREFIX(__mulxf3)(inf, SILK_RT_PREFIX(__subxf3)(SILK_RT_PREFIX(__mulxf3)(b, c), SILK_RT_PREFIX(__mulxf3)(a, d)));
    } else if ((xf80_is_inf_r(rc) || xf80_is_inf_r(rd)) && a_fin && b_fin) {
      c = xf80_copysign_val(xf80_is_inf_r(rc) ? 1.0 : 0.0, c);
      d = xf80_copysign_val(xf80_is_inf_r(rd) ? 1.0 : 0.0, d);
      silk_xf80 zero = raw_to_xf80(xf80_make_zero(0u));
      x = SILK_RT_PREFIX(__mulxf3)(zero, SILK_RT_PREFIX(__addxf3)(SILK_RT_PREFIX(__mulxf3)(a, c), SILK_RT_PREFIX(__mulxf3)(b, d)));
      y = SILK_RT_PREFIX(__mulxf3)(zero, SILK_RT_PREFIX(__subxf3)(SILK_RT_PREFIX(__mulxf3)(b, c), SILK_RT_PREFIX(__mulxf3)(a, d)));
    }
  }
  silk_xf80 parts[2] = { x, y };
  silk_cxdouble z;
  silk_rt_memcpy(&z, parts, sizeof(z));
  return z;
}

/* Soft binary128 complex multiply & divide (__multc3, __divtc3) */

static silk_f128 f128_copysign_val(double mag, silk_f128 s_from) {
  u128_p r = f128_to_bits(SILK_RT_PREFIX(__extenddftf2)(mag));
  u128_p s = f128_to_bits(s_from);
  r.hi = (r.hi & 0x7FFFFFFFFFFFFFFFULL) | (s.hi & 0x8000000000000000ULL);
  return bits_to_f128(r);
}

static silk_f128 f128_scalbn(silk_f128 x, int n) {
  u128_p b = f128_to_bits(x);
  if (f128_is_zero_b(b) || f128_is_nan_b(b) || f128_is_inf_b(b) || n == 0) { return x; }
  uint32_t s; int32_t e; u128_p m;
  f128_unpack_norm112(b, &s, &e, &m);
  return bits_to_f128(f128_round_pack(s, e + n, u128_shl(m, 3)));
}

silk_cf128 SILK_RT_PREFIX(__multc3)(silk_f128 a, silk_f128 b, silk_f128 c, silk_f128 d) {
  silk_f128 ac = SILK_RT_PREFIX(__multf3)(a, c);
  silk_f128 bd = SILK_RT_PREFIX(__multf3)(b, d);
  silk_f128 ad = SILK_RT_PREFIX(__multf3)(a, d);
  silk_f128 bc = SILK_RT_PREFIX(__multf3)(b, c);
  silk_f128 x = SILK_RT_PREFIX(__subtf3)(ac, bd);
  silk_f128 y = SILK_RT_PREFIX(__addtf3)(ad, bc);
  if (f128_is_nan_b(f128_to_bits(x)) && f128_is_nan_b(f128_to_bits(y))) {
    bool recalc = false;
    if (f128_is_inf_b(f128_to_bits(a)) || f128_is_inf_b(f128_to_bits(b))) {
      a = f128_copysign_val(f128_is_inf_b(f128_to_bits(a)) ? 1.0 : 0.0, a);
      b = f128_copysign_val(f128_is_inf_b(f128_to_bits(b)) ? 1.0 : 0.0, b);
      if (f128_is_nan_b(f128_to_bits(c))) { c = f128_copysign_val(0.0, c); }
      if (f128_is_nan_b(f128_to_bits(d))) { d = f128_copysign_val(0.0, d); }
      recalc = true;
    }
    if (f128_is_inf_b(f128_to_bits(c)) || f128_is_inf_b(f128_to_bits(d))) {
      c = f128_copysign_val(f128_is_inf_b(f128_to_bits(c)) ? 1.0 : 0.0, c);
      d = f128_copysign_val(f128_is_inf_b(f128_to_bits(d)) ? 1.0 : 0.0, d);
      if (f128_is_nan_b(f128_to_bits(a))) { a = f128_copysign_val(0.0, a); }
      if (f128_is_nan_b(f128_to_bits(b))) { b = f128_copysign_val(0.0, b); }
      recalc = true;
    }
    if (!recalc && (f128_is_inf_b(f128_to_bits(ac)) || f128_is_inf_b(f128_to_bits(bd)) ||
                    f128_is_inf_b(f128_to_bits(ad)) || f128_is_inf_b(f128_to_bits(bc)))) {
      if (f128_is_nan_b(f128_to_bits(a))) { a = f128_copysign_val(0.0, a); }
      if (f128_is_nan_b(f128_to_bits(b))) { b = f128_copysign_val(0.0, b); }
      if (f128_is_nan_b(f128_to_bits(c))) { c = f128_copysign_val(0.0, c); }
      if (f128_is_nan_b(f128_to_bits(d))) { d = f128_copysign_val(0.0, d); }
      recalc = true;
    }
    if (recalc) {
      silk_f128 inf = bits_to_f128(f128_make_inf(0u));
      x = SILK_RT_PREFIX(__multf3)(inf, SILK_RT_PREFIX(__subtf3)(SILK_RT_PREFIX(__multf3)(a, c), SILK_RT_PREFIX(__multf3)(b, d)));
      y = SILK_RT_PREFIX(__multf3)(inf, SILK_RT_PREFIX(__addtf3)(SILK_RT_PREFIX(__multf3)(a, d), SILK_RT_PREFIX(__multf3)(b, c)));
    }
  }
  silk_cf128 z = { x, y };
  return z;
}

silk_cf128 SILK_RT_PREFIX(__divtc3)(silk_f128 a, silk_f128 b, silk_f128 c, silk_f128 d) {
  u128_p ba = f128_to_bits(a), bb = f128_to_bits(b);
  u128_p bc = f128_to_bits(c), bd = f128_to_bits(d);
  bool a_fin = !f128_is_nan_b(ba) && !f128_is_inf_b(ba);
  bool b_fin = !f128_is_nan_b(bb) && !f128_is_inf_b(bb);
  bool c_fin = !f128_is_nan_b(bc) && !f128_is_inf_b(bc);
  bool d_fin = !f128_is_nan_b(bd) && !f128_is_inf_b(bd);
  int ilogab = 0;
  int ilogcd = 0;
  if (a_fin && b_fin && (!f128_is_zero_b(ba) || !f128_is_zero_b(bb))) {
    int32_t ea = -20000, eb = -20000;
    uint32_t su; u128_p mu;
    if (!f128_is_zero_b(ba)) { f128_unpack_norm112(ba, &su, &ea, &mu); ea -= 16383; }
    if (!f128_is_zero_b(bb)) { f128_unpack_norm112(bb, &su, &eb, &mu); eb -= 16383; }
    ilogab = ea > eb ? ea : eb;
    a = f128_scalbn(a, -ilogab);
    b = f128_scalbn(b, -ilogab);
  }
  if (c_fin && d_fin && (!f128_is_zero_b(bc) || !f128_is_zero_b(bd))) {
    int32_t ec = -20000, ed = -20000;
    uint32_t su; u128_p mu;
    if (!f128_is_zero_b(bc)) { f128_unpack_norm112(bc, &su, &ec, &mu); ec -= 16383; }
    if (!f128_is_zero_b(bd)) { f128_unpack_norm112(bd, &su, &ed, &mu); ed -= 16383; }
    ilogcd = ec > ed ? ec : ed;
    c = f128_scalbn(c, -ilogcd);
    d = f128_scalbn(d, -ilogcd);
  }
  silk_f128 denom = SILK_RT_PREFIX(__addtf3)(SILK_RT_PREFIX(__multf3)(c, c), SILK_RT_PREFIX(__multf3)(d, d));
  silk_f128 num_x = SILK_RT_PREFIX(__addtf3)(SILK_RT_PREFIX(__multf3)(a, c), SILK_RT_PREFIX(__multf3)(b, d));
  silk_f128 num_y = SILK_RT_PREFIX(__subtf3)(SILK_RT_PREFIX(__multf3)(b, c), SILK_RT_PREFIX(__multf3)(a, d));
  silk_f128 x = f128_scalbn(SILK_RT_PREFIX(__divtf3)(num_x, denom), ilogab - ilogcd);
  silk_f128 y = f128_scalbn(SILK_RT_PREFIX(__divtf3)(num_y, denom), ilogab - ilogcd);
  if (f128_is_nan_b(f128_to_bits(x)) && f128_is_nan_b(f128_to_bits(y))) {
    if (f128_is_zero_b(f128_to_bits(denom)) && (!f128_is_nan_b(ba) || !f128_is_nan_b(bb))) {
      silk_f128 sinf = bits_to_f128(f128_make_inf((uint32_t)(bc.hi >> 63)));
      x = SILK_RT_PREFIX(__multf3)(sinf, a);
      y = SILK_RT_PREFIX(__multf3)(sinf, b);
    } else if ((f128_is_inf_b(ba) || f128_is_inf_b(bb)) && c_fin && d_fin) {
      a = f128_copysign_val(f128_is_inf_b(ba) ? 1.0 : 0.0, a);
      b = f128_copysign_val(f128_is_inf_b(bb) ? 1.0 : 0.0, b);
      silk_f128 inf = bits_to_f128(f128_make_inf(0u));
      x = SILK_RT_PREFIX(__multf3)(inf, SILK_RT_PREFIX(__addtf3)(SILK_RT_PREFIX(__multf3)(a, c), SILK_RT_PREFIX(__multf3)(b, d)));
      y = SILK_RT_PREFIX(__multf3)(inf, SILK_RT_PREFIX(__subtf3)(SILK_RT_PREFIX(__multf3)(b, c), SILK_RT_PREFIX(__multf3)(a, d)));
    } else if ((f128_is_inf_b(bc) || f128_is_inf_b(bd)) && a_fin && b_fin) {
      c = f128_copysign_val(f128_is_inf_b(bc) ? 1.0 : 0.0, c);
      d = f128_copysign_val(f128_is_inf_b(bd) ? 1.0 : 0.0, d);
      silk_f128 zero = bits_to_f128(f128_make_zero(0u));
      x = SILK_RT_PREFIX(__multf3)(zero, SILK_RT_PREFIX(__addtf3)(SILK_RT_PREFIX(__multf3)(a, c), SILK_RT_PREFIX(__multf3)(b, d)));
      y = SILK_RT_PREFIX(__multf3)(zero, SILK_RT_PREFIX(__subtf3)(SILK_RT_PREFIX(__multf3)(b, c), SILK_RT_PREFIX(__multf3)(a, d)));
    }
  }
  silk_cf128 z = { x, y };
  return z;
}

/* ============================================================================
 * 5. Operations without a common ABI, on operands in memory
 *
 * The C ABIs return an x87 value, a binary128 and the complex numbers of them in ways of their own.
 * The compiler calls these with the addresses of the result and of the operands.
 * ============================================================================ */

#define SILK_RT_LOAD(type, name, at) type name; silk_rt_memcpy(&name, at, sizeof(name))

void SILK_RT_PREFIX(__silkrt_fp_xftotf)(void *out, const void *in) {
  silk_xf80 x;
  silk_rt_memcpy(&x, in, 10u);
  xf80_raw a = xf80_to_raw(x);
  uint32_t sign = (uint32_t)(a.se >> 15);
  u128_p r;
  if (xf80_is_nan_r(a)) {
    r = u128_shl((u128_p){ a.sig & 0x7FFFFFFFFFFFFFFFULL, 0ULL }, 49);
    r.hi |= F128_QNAN_HI | ((uint64_t)sign << 63);
  } else if (xf80_is_inf_r(a)) {
    r = f128_make_inf(sign);
  } else if (xf80_is_zero_r(a)) {
    r = f128_make_zero(sign);
  } else {
    int32_t e;
    uint64_t m;
    xf80_unpack_norm64(a, &sign, &e, &m);
    r = f128_round_pack(sign, e, u128_shl((u128_p){ m, 0ULL }, 115 - 63));
  }
  silk_f128 z = bits_to_f128(r);
  silk_rt_memcpy(out, &z, 16u);
}

void SILK_RT_PREFIX(__silkrt_fp_tftoxf)(void *out, const void *in) {
  SILK_RT_LOAD(silk_f128, x, in);
  u128_p a = f128_to_bits(x);
  uint32_t sign = (uint32_t)(a.hi >> 63);
  xf80_raw r;
  if (f128_is_nan_b(a)) {
    a.hi &= F128_FRAC_HI;
    r.sig = 0xC000000000000000ULL | u128_shr(a, 49).lo;
    r.se = (uint16_t)((sign << 15) | 0x7FFFu);
  } else if (f128_is_inf_b(a)) {
    r = xf80_make_inf(sign);
  } else if (f128_is_zero_b(a)) {
    r = xf80_make_zero(sign);
  } else {
    int32_t e;
    u128_p m;
    f128_unpack_norm112(a, &sign, &e, &m);
    r = xf80_round_pack(sign, e, u128_shr_sticky(m, 112 - 66));
  }
  silk_xf80 z = raw_to_xf80(r);
  silk_rt_memcpy(out, &z, 10u);
}

/* `near` was rounded from a number that `cmp` says is closer to zero (-1), equal (0) or
 * farther from it (1). A double that is odd where digits were lost rounds on as the number would. */
static double silk_round_odd(double near, int cmp) {
  if (cmp == 0) { return near; }
  uint64_t u = f64_to_u64(near);
  if (cmp < 0) { u--; }
  return u64_to_f64(u | 1ULL);
}

void SILK_RT_PREFIX(__silkrt_fp_tftohf)(void *out, const void *in) {
  SILK_RT_LOAD(silk_f128, x, in);
  double near = SILK_RT_PREFIX(__trunctfdf2)(x);
  u128_p a = f128_to_bits(x);
  u128_p b = f128_to_bits(SILK_RT_PREFIX(__extenddftf2)(near));
  silk_f16 z = SILK_RT_PREFIX(__truncdfhf2)(f128_is_nan_b(a) ? near : silk_round_odd(near, u128_cmp(a, b)));
  silk_rt_memcpy(out, &z, 2u);
}

void SILK_RT_PREFIX(__silkrt_fp_xftohf)(void *out, const void *in) {
  silk_f128 x;
  SILK_RT_PREFIX(__silkrt_fp_xftotf)(&x, in);
  SILK_RT_PREFIX(__silkrt_fp_tftohf)(out, &x);
}

void SILK_RT_PREFIX(__silkrt_fp_titotf)(void *out, const void *in) {
  SILK_RT_LOAD(silk_i128, x, in);
  silk_f128 z = SILK_RT_PREFIX(__floattitf)(x);
  silk_rt_memcpy(out, &z, 16u);
}

void SILK_RT_PREFIX(__silkrt_fp_untitotf)(void *out, const void *in) {
  SILK_RT_LOAD(silk_u128, x, in);
  silk_f128 z = SILK_RT_PREFIX(__floatuntitf)(x);
  silk_rt_memcpy(out, &z, 16u);
}

static void silk_u128_to_xf(void *out, silk_u128 mag, uint32_t sign) {
  xf80_raw r = xf80_make_zero(0u);
  u128_p m = { (uint64_t)mag, (uint64_t)(mag >> 64) };
  if (!u128_is_zero(m)) {
    int msb = 127 - u128_clz(m);
    r = xf80_round_pack(sign, 16383 + msb, msb <= 66 ? u128_shl(m, 66 - msb) : u128_shr_sticky(m, msb - 66));
  }
  silk_xf80 z = raw_to_xf80(r);
  silk_rt_memcpy(out, &z, 10u);
}

void SILK_RT_PREFIX(__silkrt_fp_titoxf)(void *out, const void *in) {
  SILK_RT_LOAD(silk_i128, x, in);
  silk_u128_to_xf(out, x < 0 ? 0 - (silk_u128)x : (silk_u128)x, x < 0 ? 1u : 0u);
}

void SILK_RT_PREFIX(__silkrt_fp_untitoxf)(void *out, const void *in) {
  SILK_RT_LOAD(silk_u128, x, in);
  silk_u128_to_xf(out, x, 0u);
}

void SILK_RT_PREFIX(__silkrt_fp_tftoti)(void *out, const void *in) {
  SILK_RT_LOAD(silk_f128, x, in);
  silk_i128 z = SILK_RT_PREFIX(__fixtfti)(x);
  silk_rt_memcpy(out, &z, 16u);
}

void SILK_RT_PREFIX(__silkrt_fp_tftounti)(void *out, const void *in) {
  SILK_RT_LOAD(silk_f128, x, in);
  silk_u128 z = SILK_RT_PREFIX(__fixunstfti)(x);
  silk_rt_memcpy(out, &z, 16u);
}

void SILK_RT_PREFIX(__silkrt_fp_xftoti)(void *out, const void *in) {
  silk_f128 x;
  SILK_RT_PREFIX(__silkrt_fp_xftotf)(&x, in);
  SILK_RT_PREFIX(__silkrt_fp_tftoti)(out, &x);
}

void SILK_RT_PREFIX(__silkrt_fp_xftounti)(void *out, const void *in) {
  silk_f128 x;
  SILK_RT_PREFIX(__silkrt_fp_xftotf)(&x, in);
  SILK_RT_PREFIX(__silkrt_fp_tftounti)(out, &x);
}

/* Only objects of other compilers call these. */
#if defined(__x86_64__) && defined(__LDBL_MANT_DIG__) && __LDBL_MANT_DIG__ == 64
silk_i128 SILK_RT_PREFIX(__fixxfti)(long double a) {
  silk_i128 z;
  SILK_RT_PREFIX(__silkrt_fp_xftoti)(&z, &a);
  return z;
}

silk_u128 SILK_RT_PREFIX(__fixunsxfti)(long double a) {
  silk_u128 z;
  SILK_RT_PREFIX(__silkrt_fp_xftounti)(&z, &a);
  return z;
}

long double SILK_RT_PREFIX(__floattixf)(silk_i128 a) {
  long double z;
  SILK_RT_PREFIX(__silkrt_fp_titoxf)(&z, &a);
  return z;
}

long double SILK_RT_PREFIX(__floatuntixf)(silk_u128 a) {
  long double z;
  SILK_RT_PREFIX(__silkrt_fp_untitoxf)(&z, &a);
  return z;
}

silk_f128 SILK_RT_PREFIX(__extendxftf2)(long double a) {
  silk_f128 z;
  SILK_RT_PREFIX(__silkrt_fp_xftotf)(&z, &a);
  return z;
}

long double SILK_RT_PREFIX(__trunctfxf2)(silk_f128 a) {
  long double z;
  SILK_RT_PREFIX(__silkrt_fp_tftoxf)(&z, &a);
  return z;
}

long double SILK_RT_PREFIX(__powixf2)(long double a, int n) {
  unsigned left = n < 0 ? 0u - (unsigned)n : (unsigned)n;
  long double z = 1;
  for (; left != 0u; left >>= 1, a *= a) {
    if (left & 1u) { z *= a; }
  }
  return n < 0 ? 1 / z : z;
}
#endif

double SILK_RT_PREFIX(__powidf2)(double a, int n) {
  unsigned left = n < 0 ? 0u - (unsigned)n : (unsigned)n;
  double z = 1;
  for (; left != 0u; left >>= 1, a *= a) {
    if (left & 1u) { z *= a; }
  }
  return n < 0 ? 1 / z : z;
}

float SILK_RT_PREFIX(__powisf2)(float a, int n) {
  unsigned left = n < 0 ? 0u - (unsigned)n : (unsigned)n;
  float z = 1;
  for (; left != 0u; left >>= 1, a *= a) {
    if (left & 1u) { z *= a; }
  }
  return n < 0 ? 1 / z : z;
}

double SILK_RT_PREFIX(__extendhfdf2)(silk_f16 a) {
  return SILK_RT_PREFIX(__extendhfsf2)(a);
}

/* The integer of `bits` bits at `in`, in words of 32 bits from the lowest up. With `odd`, a result
 * that lost digits is odd instead of nearest, so that rounding it on to a shorter type rounds once. */
void SILK_RT_PREFIX(__silkrt_fp_bitstotf)(void *out, const void *in, uint32_t bits, uint32_t is_signed, uint32_t odd) {
  const uint32_t *w = (const uint32_t *)in;
  uint32_t sign = is_signed ? (w[(bits - 1u) / 32u] >> ((bits - 1u) % 32u)) & 1u : 0u;
  u128_p m = { 0ULL, 0ULL };
  uint64_t carry = sign;
  uint32_t next = 0u;
  uint32_t lost = 0u;
  int32_t e = 0;
  /* Slides a window of 128 bits, and the word `next` below it, up to the highest digit. */
  for (uint32_t i = 0; i * 32u < bits; i++) {
    uint32_t v = w[i];
    if (sign) {
      carry += (uint32_t)~v;
      v = (uint32_t)carry;
      carry >>= 32;
    }
    if (bits - i * 32u < 32u) { v &= (1u << (bits % 32u)) - 1u; }
    if (i < 4u) {
      if (i < 2u) { m.lo |= (uint64_t)v << (32u * i); } else { m.hi |= (uint64_t)v << (32u * (i - 2u)); }
    } else if (v != 0u) {
      for (; e < (int32_t)(i - 3u) * 32; e += 32) {
        lost |= next;
        next = (uint32_t)m.lo;
        m.lo = (m.lo >> 32) | (m.hi << 32);
        m.hi >>= 32;
      }
      m.hi |= (uint64_t)v << 32;
    }
  }
  u128_p r = f128_make_zero(0u);
  if (!u128_is_zero(m)) {
    int msb = 127 - u128_clz(m);
    uint64_t below = (uint64_t)next << 32;
    if (msb <= 115) {
      m = u128_shl(m, 115 - msb);
      /* Only a window in its first place has more free bits than `next` can fill, and then it is 0. */
      if (msb > 83) {
        below <<= 115 - msb;
        m.lo |= msb == 115 ? 0ULL : (uint64_t)next >> (32 - (115 - msb));
        below &= 0xFFFFFFFF00000000ULL;
      }
    } else {
      m = u128_shr_sticky(m, msb - 115);
    }
    m.lo |= (below != 0ULL || lost != 0u) ? 1ULL : 0ULL;
    if (odd && (m.lo & 7ULL) != 0ULL) { m.lo = (m.lo & ~7ULL) | 8ULL; }
    r = f128_round_pack(sign, 16383 + e + msb, m);
  }
  silk_f128 z = bits_to_f128(r);
  silk_rt_memcpy(out, &z, 16u);
}

/* The integer part of `in`, in `words` words of 32 bits from the lowest up. A number that an integer
 * of `bits` bits does not hold gives the nearest one that it does, and NaN gives 0. */
void SILK_RT_PREFIX(__silkrt_fp_tftobits)(void *out, const void *in, uint32_t words, uint32_t bits, uint32_t is_signed) {
  SILK_RT_LOAD(silk_f128, x, in);
  uint32_t *w = (uint32_t *)out;
  u128_p a = f128_to_bits(x);
  uint32_t sign = 0u;
  int32_t e = 0;
  u128_p m = { 0ULL, 0ULL };
  if (!f128_is_nan_b(a) && !f128_is_zero_b(a)) {
    uint32_t top = bits - (is_signed ? 1u : 0u);
    bool infinite = f128_is_inf_b(a);
    sign = (uint32_t)(a.hi >> 63);
    if (!infinite) { f128_unpack_norm112(a, &sign, &e, &m); }
    if (sign && !is_signed) {
      sign = 0u;
      e = 16383 + 112;
      m = (u128_p){ 0ULL, 0ULL };
    } else if (infinite || e - 16383 >= (int32_t)top) {
      for (uint32_t i = 0; i < words; i++) {
        uint32_t v = i < top / 32u ? ~0u : i == top / 32u ? (1u << (top % 32u)) - 1u : 0u;
        w[i] = sign ? ~v : v;
      }
      return;
    }
    e -= 16383 + 112;
    if (e < 0) {
      m = e > -113 ? u128_shr(m, -e) : (u128_p){ 0ULL, 0ULL };
      e = 0;
    }
  }
  /* The digits reach from the bit `e` over at most five words. */
  uint32_t part[5];
  uint32_t shift = (uint32_t)e % 32u;
  u128_p low = u128_shl(m, (int)shift);
  part[0] = (uint32_t)low.lo;
  part[1] = (uint32_t)(low.lo >> 32);
  part[2] = (uint32_t)low.hi;
  part[3] = (uint32_t)(low.hi >> 32);
  part[4] = shift == 0u ? 0u : (uint32_t)(m.hi >> (64u - shift));
  uint64_t carry = sign;
  for (uint32_t i = 0; i < words; i++) {
    uint32_t at = i - (uint32_t)e / 32u;
    uint32_t v = at < 5u ? part[at] : 0u;
    if (sign) {
      carry += (uint32_t)~v;
      v = (uint32_t)carry;
      carry >>= 32;
    }
    w[i] = v;
  }
}

#define SILK_RT_COMPLEX(name, parts, whole, helper)                                          \
  void SILK_RT_PREFIX(name)(void *out, const void *left, const void *right) {                \
    parts l[2];                                                                               \
    parts r[2];                                                                               \
    silk_rt_memcpy(l, left, sizeof(l));                                                       \
    silk_rt_memcpy(r, right, sizeof(r));                                                      \
    whole z = SILK_RT_PREFIX(helper)(l[0], l[1], r[0], r[1]);                                 \
    silk_rt_memcpy(out, &z, sizeof(z));                                                       \
  }

SILK_RT_COMPLEX(__silkrt_fp_mulxc, silk_xf80, silk_cxdouble, __mulxc3)
SILK_RT_COMPLEX(__silkrt_fp_divxc, silk_xf80, silk_cxdouble, __divxc3)
SILK_RT_COMPLEX(__silkrt_fp_multc, silk_f128, silk_cf128, __multc3)
SILK_RT_COMPLEX(__silkrt_fp_divtc, silk_f128, silk_cf128, __divtc3)
