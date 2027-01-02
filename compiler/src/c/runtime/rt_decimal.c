/*
 * Silk C Runtime Support Library: IEEE 754-2019 BID Decimal Floating-Point Helpers (`RT-2`)
 *
 * Freestanding, zero-libc implementations of IEEE 754-2019 Binary Integer Decimal (BID)
 * arithmetic, comparisons, and conversions for `_Decimal32` (sd), `_Decimal64` (dd), and
 * `_Decimal128` (td):
 *   - Add, sub, mul, div, fma preserving the IEEE 754-2019 preferred quantum exponent
 *   - All 5 `FE_DEC_*` rounding modes (`TONEAREST`, `TOWARDZERO`, `UPWARD`, `DOWNWARD`,
 *     `TONEARESTFROMZERO`)
 *   - Signed zeros, `DEC_INFINITY`, quiet `DEC_NAN`, and signaling `sNaN`
 *   - Comparisons (`eq`, `ne`, `lt`, `le`, `gt`, `ge`, `unord`)
 *   - Conversions: decimal <-> decimal, `i32`/`u32`/`i64`/`u64`/`i128`/`u128` <-> decimal,
 *     and `f32`/`f64`/`f80`/`f128` <-> decimal
 *
 * Uses `SILK_RT_PREFIX(name)` for conflict-free testing.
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

typedef uint32_t silk_bid32;
typedef uint64_t silk_bid64;
typedef struct {
  uint64_t lo;
  uint64_t hi;
} silk_bid128;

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

enum {
  SILK_DEC_TONEAREST = 0,
  SILK_DEC_TOWARDZERO = 1,
  SILK_DEC_UPWARD = 2,
  SILK_DEC_DOWNWARD = 3,
  SILK_DEC_TONEARESTFROMZERO = 4
};

/* Objects that bring these functions along share it, so it is not static. */
extern int __silkrt_bid_round_mode;
int __silkrt_bid_round_mode = SILK_DEC_TONEAREST;

void SILK_RT_PREFIX(__silkrt_bid_set_rounding)(int mode) {
  if (mode >= SILK_DEC_TONEAREST && mode <= SILK_DEC_TONEARESTFROMZERO) {
    __silkrt_bid_round_mode = mode;
  }
}

int SILK_RT_PREFIX(__silkrt_bid_get_rounding)(void) {
  return __silkrt_bid_round_mode;
}

static void bid_memcpy(void *dst, const void *src, size_t n) {
  unsigned char *d = (unsigned char *)dst;
  const unsigned char *s = (const unsigned char *)src;
  for (size_t i = 0; i < n; i++) d[i] = s[i];
}

/* ============================================================================
 * 512-bit unsigned integer (`big512_t`, 16 x 32-bit little-endian limbs)
 * Holds up to 154 decimal digits — exact for BID128 multiply/add/FMA/div/conv.
 * ============================================================================ */

#define BIG_LIMBS 16

typedef struct {
  uint32_t w[BIG_LIMBS];
} big512_t;

static big512_t big_zero(void) {
  big512_t r;
  for (int i = 0; i < BIG_LIMBS; i++) r.w[i] = 0u;
  return r;
}

static big512_t big_from_u64(uint64_t v) {
  big512_t r = big_zero();
  r.w[0] = (uint32_t)v;
  r.w[1] = (uint32_t)(v >> 32);
  return r;
}

static big512_t big_from_u128(silk_u128 v) {
  big512_t r = big_zero();
  r.w[0] = (uint32_t)v;
  r.w[1] = (uint32_t)(v >> 32);
  r.w[2] = (uint32_t)(v >> 64);
  r.w[3] = (uint32_t)(v >> 96);
  return r;
}

static silk_u128 big_to_u128(const big512_t *a) {
  uint64_t lo = (uint64_t)a->w[0] | ((uint64_t)a->w[1] << 32);
  uint64_t hi = (uint64_t)a->w[2] | ((uint64_t)a->w[3] << 32);
  return ((silk_u128)hi << 64) | (silk_u128)lo;
}

static bool big_is_zero(const big512_t *a) {
  for (int i = 0; i < BIG_LIMBS; i++) {
    if (a->w[i] != 0u) return false;
  }
  return true;
}

static int big_cmp(const big512_t *a, const big512_t *b) {
  for (int i = BIG_LIMBS - 1; i >= 0; i--) {
    if (a->w[i] < b->w[i]) return -1;
    if (a->w[i] > b->w[i]) return 1;
  }
  return 0;
}

static int big_active_bits(const big512_t *a) {
  for (int i = BIG_LIMBS - 1; i >= 0; i--) {
    if (a->w[i] != 0u) {
      uint32_t v = a->w[i];
      for (int b = 31; b >= 0; b--) {
        if ((v >> (unsigned)b) & 1u) return i * 32 + b + 1;
      }
    }
  }
  return 0;
}

static big512_t big_add(const big512_t *a, const big512_t *b) {
  big512_t r = big_zero();
  uint64_t carry = 0u;
  for (int i = 0; i < BIG_LIMBS; i++) {
    uint64_t s = (uint64_t)a->w[i] + (uint64_t)b->w[i] + carry;
    r.w[i] = (uint32_t)s;
    carry = s >> 32;
  }
  return r;
}

static big512_t big_sub(const big512_t *a, const big512_t *b) {
  big512_t r = big_zero();
  uint64_t borrow = 0u;
  for (int i = 0; i < BIG_LIMBS; i++) {
    uint64_t av = (uint64_t)a->w[i];
    uint64_t bv = (uint64_t)b->w[i] + borrow;
    if (av >= bv) {
      r.w[i] = (uint32_t)(av - bv);
      borrow = 0u;
    } else {
      r.w[i] = (uint32_t)((0x100000000ULL + av) - bv);
      borrow = 1u;
    }
  }
  return r;
}

static big512_t big_mul_u32(const big512_t *a, uint32_t f) {
  big512_t r = big_zero();
  uint64_t carry = 0u;
  for (int i = 0; i < BIG_LIMBS; i++) {
    uint64_t acc = (uint64_t)a->w[i] * (uint64_t)f + carry;
    r.w[i] = (uint32_t)acc;
    carry = acc >> 32;
  }
  return r;
}

static big512_t big_mul(const big512_t *a, const big512_t *b) {
  big512_t r = big_zero();
  for (int i = 0; i < BIG_LIMBS; i++) {
    uint64_t ai = (uint64_t)a->w[i];
    if (ai == 0u) continue;
    uint64_t carry = 0u;
    for (int j = 0; j < BIG_LIMBS && i + j < BIG_LIMBS; j++) {
      uint64_t acc = (uint64_t)r.w[i + j] + ai * (uint64_t)b->w[j] + carry;
      r.w[i + j] = (uint32_t)acc;
      carry = acc >> 32;
    }
  }
  return r;
}

static big512_t big_shl(const big512_t *a, int shift) {
  big512_t r = big_zero();
  if (shift <= 0) return *a;
  if (shift >= BIG_LIMBS * 32) return r;
  int ws = shift / 32;
  int bs = shift % 32;
  for (int i = BIG_LIMBS - 1; i >= ws; i--) {
    uint32_t v = a->w[i - ws] << (unsigned)bs;
    if (bs != 0 && i - ws > 0) v |= a->w[i - ws - 1] >> (unsigned)(32 - bs);
    r.w[i] = v;
  }
  return r;
}

static big512_t big_shr(const big512_t *a, int shift, bool *lost_bits) {
  big512_t r = big_zero();
  bool lost = false;
  if (shift <= 0) {
    if (lost_bits) *lost_bits = false;
    return *a;
  }
  if (shift >= BIG_LIMBS * 32) {
    if (lost_bits) *lost_bits = !big_is_zero(a);
    return r;
  }
  int ws = shift / 32;
  int bs = shift % 32;
  for (int i = 0; i < ws; i++) {
    if (a->w[i] != 0u) lost = true;
  }
  if (bs != 0 && (a->w[ws] & ((1u << (unsigned)bs) - 1u)) != 0u) lost = true;
  for (int i = 0; i + ws < BIG_LIMBS; i++) {
    uint32_t v = a->w[i + ws] >> (unsigned)bs;
    if (bs != 0 && i + ws + 1 < BIG_LIMBS) v |= a->w[i + ws + 1] << (unsigned)(32 - bs);
    r.w[i] = v;
  }
  if (lost_bits) *lost_bits = lost;
  return r;
}

static uint32_t big_divmod_u32(big512_t *a, uint32_t d) {
  uint64_t rem = 0u;
  for (int i = BIG_LIMBS - 1; i >= 0; i--) {
    uint64_t num = (rem << 32) | (uint64_t)a->w[i];
    a->w[i] = (uint32_t)(num / (uint64_t)d);
    rem = num % (uint64_t)d;
  }
  return (uint32_t)rem;
}

static void big_divmod(const big512_t *num, const big512_t *den, big512_t *q_out, big512_t *r_out) {
  big512_t q = big_zero();
  big512_t r = big_zero();
  if (big_is_zero(den)) {
    if (q_out) *q_out = q;
    if (r_out) *r_out = r;
    return;
  }
  int c = big_cmp(num, den);
  if (c < 0) {
    if (q_out) *q_out = q;
    if (r_out) *r_out = *num;
    return;
  }
  if (c == 0) {
    q.w[0] = 1u;
    if (q_out) *q_out = q;
    if (r_out) *r_out = r;
    return;
  }
  int top = big_active_bits(num);
  for (int bit = top - 1; bit >= 0; bit--) {
    r = big_shl(&r, 1);
    if ((num->w[bit / 32] >> (unsigned)(bit % 32)) & 1u) {
      r.w[0] |= 1u;
    }
    if (big_cmp(&r, den) >= 0) {
      r = big_sub(&r, den);
      q.w[bit / 32] |= (1u << (unsigned)(bit % 32));
    }
  }
  if (q_out) *q_out = q;
  if (r_out) *r_out = r;
}

static big512_t big_pow10(int exp) {
  big512_t r = big_from_u64(1u);
  big512_t base = big_from_u64(10u);
  int e = exp;
  while (e > 0) {
    if (e & 1) r = big_mul(&r, &base);
    e >>= 1;
    if (e > 0) base = big_mul(&base, &base);
  }
  return r;
}

static int big_decimal_digits(const big512_t *a) {
  if (big_is_zero(a)) return 0;
  big512_t tmp = *a;
  int d = 0;
  while (!big_is_zero(&tmp)) {
    (void)big_divmod_u32(&tmp, 1000000000u);
    d += 9;
  }
  /* Refine exact digit count using last 9-digit chunk. */
  tmp = *a;
  d = 0;
  while (!big_is_zero(&tmp)) {
    (void)big_divmod_u32(&tmp, 10u);
    d++;
  }
  return d;
}

/* ============================================================================
 * Unpacked IEEE 754-2019 Decimal Representation & BID Pack / Unpack
 * ============================================================================ */

typedef struct {
  int precision;
  int q_min;
  int q_max;
  int bias;
} bid_spec_t;

static const bid_spec_t __silkrt_bid_spec32 = {7, -101, 90, 101};
static const bid_spec_t __silkrt_bid_spec64 = {16, -398, 369, 398};
static const bid_spec_t __silkrt_bid_spec128 = {34, -6176, 6111, 6176};

enum {
  BID_FINITE = 0,
  BID_INF = 1,
  BID_QNAN = 2,
  BID_SNAN = 3
};

typedef struct {
  int kind;
  bool neg;
  int exp;
  big512_t coeff;
} bid_unpacked_t;

static bid_unpacked_t unpack_sd(silk_bid32 b) {
  bid_unpacked_t u;
  u.neg = (b >> 31) != 0u;
  uint32_t top5 = (b >> 26) & 0x1Fu;
  if (top5 == 0x1Eu) {
    u.kind = BID_INF;
    u.exp = 0;
    u.coeff = big_zero();
    return u;
  }
  if (top5 == 0x1Fu) {
    u.kind = ((b >> 25) & 1u) ? BID_SNAN : BID_QNAN;
    u.exp = 0;
    u.coeff = big_zero();
    return u;
  }
  u.kind = BID_FINITE;
  uint32_t biased, sig;
  if (((b >> 29) & 3u) == 3u) {
    biased = (b >> 21) & 0xFFu;
    sig = 0x00800000u | (b & 0x001FFFFFu);
    if (sig > 9999999u) sig = 0u;
  } else {
    biased = (b >> 23) & 0xFFu;
    sig = b & 0x007FFFFFu;
  }
  u.exp = (int)biased - 101;
  u.coeff = big_from_u64(sig);
  return u;
}

static silk_bid32 pack_sd(const bid_unpacked_t *u) {
  uint32_t s = u->neg ? 0x80000000u : 0u;
  if (u->kind == BID_INF) return s | 0x78000000u;
  if (u->kind == BID_QNAN) return s | 0x7C000000u;
  if (u->kind == BID_SNAN) return s | 0x7E000000u;
  uint32_t biased = (uint32_t)(u->exp + 101) & 0xFFu;
  uint32_t sig = u->coeff.w[0];
  if (sig > 0x007FFFFFu) {
    return s | 0x60000000u | (biased << 21) | (sig & 0x001FFFFFu);
  }
  return s | (biased << 23) | (sig & 0x007FFFFFu);
}

static bid_unpacked_t unpack_dd(silk_bid64 b) {
  bid_unpacked_t u;
  u.neg = (b >> 63) != 0u;
  uint64_t top5 = (b >> 58) & 0x1Fu;
  if (top5 == 0x1Eu) {
    u.kind = BID_INF;
    u.exp = 0;
    u.coeff = big_zero();
    return u;
  }
  if (top5 == 0x1Fu) {
    u.kind = ((b >> 57) & 1u) ? BID_SNAN : BID_QNAN;
    u.exp = 0;
    u.coeff = big_zero();
    return u;
  }
  u.kind = BID_FINITE;
  uint64_t biased, sig;
  if (((b >> 61) & 3u) == 3u) {
    biased = (b >> 51) & 0x3FFu;
    sig = 0x0020000000000000ULL | (b & 0x0007FFFFFFFFFFFFULL);
    if (sig > 9999999999999999ULL) sig = 0u;
  } else {
    biased = (b >> 53) & 0x3FFu;
    sig = b & 0x001FFFFFFFFFFFFFULL;
  }
  u.exp = (int)biased - 398;
  u.coeff = big_from_u64(sig);
  return u;
}

static silk_bid64 pack_dd(const bid_unpacked_t *u) {
  uint64_t s = u->neg ? 0x8000000000000000ULL : 0ULL;
  if (u->kind == BID_INF) return s | 0x7800000000000000ULL;
  if (u->kind == BID_QNAN) return s | 0x7C00000000000000ULL;
  if (u->kind == BID_SNAN) return s | 0x7E00000000000000ULL;
  uint64_t biased = (uint64_t)(u->exp + 398) & 0x3FFu;
  uint64_t sig = (uint64_t)u->coeff.w[0] | ((uint64_t)u->coeff.w[1] << 32);
  if (sig > 0x001FFFFFFFFFFFFFULL) {
    return s | 0x6000000000000000ULL | (biased << 51) | (sig & 0x0007FFFFFFFFFFFFULL);
  }
  return s | (biased << 53) | (sig & 0x001FFFFFFFFFFFFFULL);
}

static bid_unpacked_t unpack_td(silk_bid128 b) {
  bid_unpacked_t u;
  uint64_t h = b.hi;
  u.neg = (h >> 63) != 0u;
  uint64_t top5 = (h >> 58) & 0x1Fu;
  if (top5 == 0x1Eu) {
    u.kind = BID_INF;
    u.exp = 0;
    u.coeff = big_zero();
    return u;
  }
  if (top5 == 0x1Fu) {
    u.kind = ((h >> 57) & 1u) ? BID_SNAN : BID_QNAN;
    u.exp = 0;
    u.coeff = big_zero();
    return u;
  }
  u.kind = BID_FINITE;
  uint64_t biased, sig_hi;
  if (((h >> 61) & 3u) == 3u) {
    biased = (h >> 47) & 0x3FFFu;
    sig_hi = 0x0002000000000000ULL | (h & 0x00007FFFFFFFFFFFULL);
  } else {
    biased = (h >> 49) & 0x3FFFu;
    sig_hi = h & 0x0001FFFFFFFFFFFFULL;
  }
  silk_u128 full = ((silk_u128)sig_hi << 64) | (silk_u128)b.lo;
  big512_t c = big_from_u128(full);
  big512_t p34 = big_pow10(34);
  if (big_cmp(&c, &p34) >= 0) c = big_zero();
  u.exp = (int)biased - 6176;
  u.coeff = c;
  return u;
}

static silk_bid128 pack_td(const bid_unpacked_t *u) {
  silk_bid128 r;
  uint64_t s = u->neg ? 0x8000000000000000ULL : 0ULL;
  if (u->kind == BID_INF) {
    r.hi = s | 0x7800000000000000ULL;
    r.lo = 0ULL;
    return r;
  }
  if (u->kind == BID_QNAN) {
    r.hi = s | 0x7C00000000000000ULL;
    r.lo = 0ULL;
    return r;
  }
  if (u->kind == BID_SNAN) {
    r.hi = s | 0x7E00000000000000ULL;
    r.lo = 0ULL;
    return r;
  }
  uint64_t biased = (uint64_t)(u->exp + 6176) & 0x3FFFu;
  uint64_t lo = (uint64_t)u->coeff.w[0] | ((uint64_t)u->coeff.w[1] << 32);
  uint64_t hi = (uint64_t)u->coeff.w[2] | ((uint64_t)u->coeff.w[3] << 32);
  r.lo = lo;
  if (hi > 0x0001FFFFFFFFFFFFULL) {
    r.hi = s | 0x6000000000000000ULL | (biased << 47) | (hi & 0x00007FFFFFFFFFFFULL);
  } else {
    r.hi = s | (biased << 49) | (hi & 0x0001FFFFFFFFFFFFULL);
  }
  return r;
}

/* ============================================================================
 * Rounding, Preferred Quantum Preservation, and Core Arithmetic
 * ============================================================================ */

static bool bid_round_up(bool neg, bool q_odd, int rem_cmp_half, bool rem_nz, bool sticky, int mode) {
  bool any = rem_nz || sticky;
  if (!any) return false;
  switch (mode) {
    case SILK_DEC_TOWARDZERO: return false;
    case SILK_DEC_UPWARD: return !neg;
    case SILK_DEC_DOWNWARD: return neg;
    case SILK_DEC_TONEARESTFROMZERO: return rem_cmp_half >= 0;
    default: /* SILK_DEC_TONEAREST */
      if (rem_cmp_half > 0) return true;
      if (rem_cmp_half < 0) return false;
      return sticky || q_odd;
  }
}

static bid_unpacked_t bid_qnan(bool neg) {
  bid_unpacked_t u = {BID_QNAN, neg, 0, big_zero()};
  return u;
}

static bid_unpacked_t bid_inf(bool neg) {
  bid_unpacked_t u = {BID_INF, neg, 0, big_zero()};
  return u;
}

static bid_unpacked_t bid_finalize(bid_spec_t spec, bool neg, big512_t coeff, int exp, bool sticky, int mode) {
  bid_unpacked_t out;
  out.kind = BID_FINITE;
  out.neg = neg;
  if (big_is_zero(&coeff) && !sticky) {
    if (exp < spec.q_min) exp = spec.q_min;
    if (exp > spec.q_max) exp = spec.q_max;
    out.exp = exp;
    out.coeff = big_zero();
    return out;
  }
  int digits = big_decimal_digits(&coeff);
  int over = digits > spec.precision ? digits - spec.precision : 0;
  int under = exp < spec.q_min ? spec.q_min - exp : 0;
  int drop = over > under ? over : under;
  big512_t limit = big_pow10(spec.precision);
  big512_t one = big_from_u64(1u);

  if (drop > 0) {
    if (drop > digits + 1) {
      bool any = !big_is_zero(&coeff) || sticky;
      bool up = bid_round_up(neg, false, -1, false, any, mode);
      coeff = up ? one : big_zero();
      exp += drop;
      if (exp < spec.q_min) exp = spec.q_min;
      if (exp > spec.q_max) exp = spec.q_max;
      out.exp = exp;
      out.coeff = coeff;
      return out;
    }
    big512_t scale = big_pow10(drop);
    big512_t q, rem;
    big_divmod(&coeff, &scale, &q, &rem);
    big512_t half = big_shr(&scale, 1, NULL);
    int rcmp = big_cmp(&rem, &half);
    bool rnz = !big_is_zero(&rem);
    bool qodd = (q.w[0] & 1u) != 0u;
    coeff = q;
    exp += drop;
    if (bid_round_up(neg, qodd, rcmp, rnz, sticky, mode)) {
      coeff = big_add(&coeff, &one);
      if (big_cmp(&coeff, &limit) >= 0) {
        (void)big_divmod_u32(&coeff, 10u);
        exp++;
      }
    }
  } else if (sticky) {
    bool qodd = (coeff.w[0] & 1u) != 0u;
    if (bid_round_up(neg, qodd, -1, false, true, mode)) {
      coeff = big_add(&coeff, &one);
      if (big_cmp(&coeff, &limit) >= 0) {
        (void)big_divmod_u32(&coeff, 10u);
        exp++;
      }
    }
  }

  if (exp > spec.q_max) {
    int cur_d = big_decimal_digits(&coeff);
    int excess = exp - spec.q_max;
    if (cur_d + excess <= spec.precision) {
      big512_t f = big_pow10(excess);
      coeff = big_mul(&coeff, &f);
      exp = spec.q_max;
    } else {
      bool max_fin = (mode == SILK_DEC_TOWARDZERO) ||
                     (mode == SILK_DEC_UPWARD && neg) ||
                     (mode == SILK_DEC_DOWNWARD && !neg);
      if (max_fin) {
        out.exp = spec.q_max;
        out.coeff = big_sub(&limit, &one);
        return out;
      }
      return bid_inf(neg);
    }
  }
  out.exp = exp;
  out.coeff = coeff;
  return out;
}

static bid_unpacked_t bid_add_core(bid_spec_t spec, const bid_unpacked_t *a, const bid_unpacked_t *b, int mode) {
  if (a->kind == BID_SNAN || a->kind == BID_QNAN) return bid_qnan(a->neg);
  if (b->kind == BID_SNAN || b->kind == BID_QNAN) return bid_qnan(b->neg);
  if (a->kind == BID_INF || b->kind == BID_INF) {
    if (a->kind == BID_INF && b->kind == BID_INF && a->neg != b->neg) return bid_qnan(false);
    return bid_inf(a->kind == BID_INF ? a->neg : b->neg);
  }
  int pref_q = a->exp < b->exp ? a->exp : b->exp;
  bool az = big_is_zero(&a->coeff);
  bool bz = big_is_zero(&b->coeff);
  if (az && bz) {
    bool neg = (a->neg == b->neg) ? a->neg : (mode == SILK_DEC_DOWNWARD);
    return bid_finalize(spec, neg, big_zero(), pref_q, false, mode);
  }
  if (az || bz) {
    const bid_unpacked_t *nz = az ? b : a;
    big512_t c = nz->coeff;
    int e = nz->exp;
    if (e > pref_q) {
      int d = big_decimal_digits(&c);
      int max_sh = spec.precision > d ? spec.precision - d : 0;
      int want = e - pref_q;
      int sh = want < max_sh ? want : max_sh;
      if (sh > 0) {
        big512_t f = big_pow10(sh);
        c = big_mul(&c, &f);
        e -= sh;
      }
    }
    return bid_finalize(spec, nz->neg, c, e, false, mode);
  }

  const bid_unpacked_t *hi = a->exp >= b->exp ? a : b;
  const bid_unpacked_t *lo = a->exp >= b->exp ? b : a;
  int diff = hi->exp - lo->exp;
  int lo_d = big_decimal_digits(&lo->coeff);
  if (diff > spec.precision + 4 + lo_d) {
    int guard = spec.precision + 3;
    big512_t sc = big_pow10(guard);
    big512_t hi_sc = big_mul(&hi->coeff, &sc);
    int res_exp = hi->exp - guard;
    if (hi->neg == lo->neg) {
      return bid_finalize(spec, hi->neg, hi_sc, res_exp, true, mode);
    }
    big512_t one = big_from_u64(1u);
    big512_t subbed = big_sub(&hi_sc, &one);
    return bid_finalize(spec, hi->neg, subbed, res_exp, true, mode);
  }

  big512_t fac = big_pow10(diff);
  big512_t hi_al = big_mul(&hi->coeff, &fac);
  if (hi->neg == lo->neg) {
    return bid_finalize(spec, hi->neg, big_add(&hi_al, &lo->coeff), lo->exp, false, mode);
  }
  int cmp = big_cmp(&hi_al, &lo->coeff);
  if (cmp == 0) {
    return bid_finalize(spec, mode == SILK_DEC_DOWNWARD, big_zero(), lo->exp, false, mode);
  }
  if (cmp > 0) {
    return bid_finalize(spec, hi->neg, big_sub(&hi_al, &lo->coeff), lo->exp, false, mode);
  }
  return bid_finalize(spec, lo->neg, big_sub(&lo->coeff, &hi_al), lo->exp, false, mode);
}

static bid_unpacked_t bid_mul_core(bid_spec_t spec, const bid_unpacked_t *a, const bid_unpacked_t *b, int mode) {
  if (a->kind == BID_SNAN || a->kind == BID_QNAN) return bid_qnan(a->neg);
  if (b->kind == BID_SNAN || b->kind == BID_QNAN) return bid_qnan(b->neg);
  bool neg = a->neg != b->neg;
  if (a->kind == BID_INF || b->kind == BID_INF) {
    if ((a->kind == BID_FINITE && big_is_zero(&a->coeff)) ||
        (b->kind == BID_FINITE && big_is_zero(&b->coeff))) {
      return bid_qnan(false);
    }
    return bid_inf(neg);
  }
  return bid_finalize(spec, neg, big_mul(&a->coeff, &b->coeff), a->exp + b->exp, false, mode);
}

static bid_unpacked_t bid_fma_core(bid_spec_t spec, const bid_unpacked_t *a, const bid_unpacked_t *b, const bid_unpacked_t *c, int mode) {
  if (a->kind == BID_SNAN || a->kind == BID_QNAN) return bid_qnan(a->neg);
  if (b->kind == BID_SNAN || b->kind == BID_QNAN) return bid_qnan(b->neg);
  if (c->kind == BID_SNAN || c->kind == BID_QNAN) return bid_qnan(c->neg);
  bool pneg = a->neg != b->neg;
  if (a->kind == BID_INF || b->kind == BID_INF) {
    if ((a->kind == BID_FINITE && big_is_zero(&a->coeff)) ||
        (b->kind == BID_FINITE && big_is_zero(&b->coeff))) {
      return bid_qnan(false);
    }
    bid_unpacked_t ip = bid_inf(pneg);
    return bid_add_core(spec, &ip, c, mode);
  }
  bid_unpacked_t prod;
  prod.kind = BID_FINITE;
  prod.neg = pneg;
  prod.exp = a->exp + b->exp;
  prod.coeff = big_mul(&a->coeff, &b->coeff);
  return bid_add_core(spec, &prod, c, mode);
}

static bid_unpacked_t bid_div_core(bid_spec_t spec, const bid_unpacked_t *a, const bid_unpacked_t *b, int mode) {
  if (a->kind == BID_SNAN || a->kind == BID_QNAN) return bid_qnan(a->neg);
  if (b->kind == BID_SNAN || b->kind == BID_QNAN) return bid_qnan(b->neg);
  bool neg = a->neg != b->neg;
  if (a->kind == BID_INF && b->kind == BID_INF) return bid_qnan(false);
  if (a->kind == BID_INF) return bid_inf(neg);
  if (b->kind == BID_INF) return bid_finalize(spec, neg, big_zero(), spec.q_min, false, mode);
  bool az = big_is_zero(&a->coeff);
  bool bz = big_is_zero(&b->coeff);
  if (bz) return az ? bid_qnan(false) : bid_inf(neg);
  int pref_q = a->exp - b->exp;
  if (az) return bid_finalize(spec, neg, big_zero(), pref_q, false, mode);

  int da = big_decimal_digits(&a->coeff);
  int db = big_decimal_digits(&b->coeff);
  int target = spec.precision + 2;
  int scale = (da < db + target) ? (db + target - da) : 0;
  big512_t scaled_a = a->coeff;
  if (scale > 0) {
    big512_t p = big_pow10(scale);
    scaled_a = big_mul(&scaled_a, &p);
  }
  big512_t q, rem;
  big_divmod(&scaled_a, &b->coeff, &q, &rem);
  bool rnz = !big_is_zero(&rem);
  int q_exp = pref_q - scale;
  if (!rnz) {
    while (q_exp < pref_q && !big_is_zero(&q)) {
      big512_t next_q = q;
      uint32_t d = big_divmod_u32(&next_q, 10u);
      if (d != 0u) break;
      q = next_q;
      q_exp++;
    }
  }
  return bid_finalize(spec, neg, q, q_exp, rnz, mode);
}

/* Returns -1 (less), 0 (equal), +1 (greater), or 2 (unordered). */
static int bid_cmp_core(const bid_unpacked_t *a, const bid_unpacked_t *b) {
  if (a->kind >= BID_QNAN || b->kind >= BID_QNAN) return 2;
  bool az = (a->kind == BID_FINITE) && big_is_zero(&a->coeff);
  bool bz = (b->kind == BID_FINITE) && big_is_zero(&b->coeff);
  if (az && bz) return 0;
  if (a->kind == BID_INF || b->kind == BID_INF) {
    if (a->kind == BID_INF && b->kind == BID_INF) {
      if (a->neg == b->neg) return 0;
      return a->neg ? -1 : 1;
    }
    if (a->kind == BID_INF) return a->neg ? -1 : 1;
    return b->neg ? 1 : -1;
  }
  if (az) return b->neg ? 1 : -1;
  if (bz) return a->neg ? -1 : 1;
  if (a->neg != b->neg) return a->neg ? -1 : 1;

  int da = big_decimal_digits(&a->coeff);
  int db = big_decimal_digits(&b->coeff);
  int ma = da + a->exp;
  int mb = db + b->exp;
  int mc = 0;
  if (ma < mb) mc = -1;
  else if (ma > mb) mc = 1;
  else if (a->exp == b->exp) mc = big_cmp(&a->coeff, &b->coeff);
  else if (a->exp > b->exp) {
    big512_t p = big_pow10(a->exp - b->exp);
    big512_t sa = big_mul(&a->coeff, &p);
    mc = big_cmp(&sa, &b->coeff);
  } else {
    big512_t p = big_pow10(b->exp - a->exp);
    big512_t sb = big_mul(&b->coeff, &p);
    mc = big_cmp(&a->coeff, &sb);
  }
  if (mc == 0) return 0;
  return a->neg ? -mc : mc;
}

/* ============================================================================
 * Conversions: Integer <-> Decimal and Binary Float (f32/f64/f80/f128) <-> Decimal
 * ============================================================================ */

static bid_unpacked_t bid_from_i128(bid_spec_t spec, silk_i128 v, int mode) {
  bool neg = v < 0;
  silk_u128 mag = neg ? ((silk_u128)0 - (silk_u128)v) : (silk_u128)v;
  return bid_finalize(spec, neg, big_from_u128(mag), 0, false, mode);
}

static bid_unpacked_t bid_from_u128(bid_spec_t spec, silk_u128 v, int mode) {
  return bid_finalize(spec, false, big_from_u128(v), 0, false, mode);
}

static silk_u128 bid_to_u128_mag(const bid_unpacked_t *u, bool *overflow) {
  *overflow = false;
  if (u->kind != BID_FINITE || big_is_zero(&u->coeff)) return 0;
  big512_t c = u->coeff;
  if (u->exp < 0) {
    int sh = -u->exp;
    int d = big_decimal_digits(&c);
    if (sh >= d) return 0;
    big512_t p = big_pow10(sh);
    big512_t q;
    big_divmod(&c, &p, &q, NULL);
    c = q;
  } else if (u->exp > 0) {
    if (u->exp > 39) {
      *overflow = true;
      return ~(silk_u128)0;
    }
    big512_t p = big_pow10(u->exp);
    c = big_mul(&c, &p);
  }
  if (big_active_bits(&c) > 128) {
    *overflow = true;
    return ~(silk_u128)0;
  }
  return big_to_u128(&c);
}

static silk_i128 bid_to_i128(const bid_unpacked_t *u) {
  bool ov = false;
  silk_u128 mag = bid_to_u128_mag(u, &ov);
  silk_u128 min_mag = (silk_u128)1 << 127;
  if (u->neg) {
    if (ov || mag >= min_mag) return (silk_i128)min_mag;
    return (silk_i128)((silk_u128)0 - mag);
  }
  if (ov || mag >= min_mag) return (silk_i128)(min_mag - 1);
  return (silk_i128)mag;
}

static silk_u128 bid_to_u128(const bid_unpacked_t *u) {
  if (u->neg) return 0;
  bool ov = false;
  silk_u128 mag = bid_to_u128_mag(u, &ov);
  return ov ? ~(silk_u128)0 : mag;
}

/* Exact binary float `(neg, mant128, bin_exp)` -> BID decimal conversion for f32, f64, f80, f128!
 * Handles arbitrary binary exponents `[-16494, +16383]` in a 512-bit accumulator without double rounding. */
static bid_unpacked_t bid_from_binfloat(bid_spec_t spec, bool neg, silk_u128 mant, int bin_exp, bool is_inf, bool is_nan, int mode) {
  if (is_nan) return bid_qnan(neg);
  if (is_inf) return bid_inf(neg);
  if (mant == 0) return bid_finalize(spec, neg, big_zero(), 0, false, mode);
  while ((mant & 1u) == 0u) {
    mant >>= 1;
    bin_exp++;
  }
  /* Fast overflow / underflow bounds check. */
  if (bin_exp > 22000) return bid_finalize(spec, neg, big_pow10(spec.precision), spec.q_max + 10, false, mode);
  if (bin_exp < -22000) return bid_finalize(spec, neg, big_zero(), spec.q_min, true, mode);

  big512_t c = big_from_u128(mant);
  int dec_exp = 0;
  bool sticky = false;

  if (bin_exp > 0) {
    /* Multiply by `2^bin_exp`, scaling down by `10^20` whenever active bits exceed 380 (~114 digits). */
    int rem_e = bin_exp;
    while (rem_e > 0) {
      int step = rem_e > 64 ? 64 : rem_e;
      c = big_shl(&c, step);
      rem_e -= step;
      while (big_active_bits(&c) > 380) {
        big512_t p20 = big_pow10(20);
        big512_t q, r;
        big_divmod(&c, &p20, &q, &r);
        if (!big_is_zero(&r)) sticky = true;
        c = q;
        dec_exp += 20;
      }
    }
    return bid_finalize(spec, neg, c, dec_exp, sticky, mode);
  }

  /* `bin_exp < 0`: compute `mant * 5^k * 10^(-k)` where `k = -bin_exp`.
   * For `k <= 148`, `mant * 5^k` fits completely exact inside 512 bits with zero truncation!
   * For `k > 148`, keep ~105 decimal digits (350+ bits) in `c` tracking sticky -> provably exact! */
  int k = -bin_exp;
  while (k > 0) {
    int step = k > 13 ? 13 : k;
    uint32_t p5 = 1u;
    for (int i = 0; i < step; i++) p5 *= 5u;
    c = big_mul_u32(&c, p5);
    dec_exp -= step;
    k -= step;
    while (big_active_bits(&c) > 380) {
      big512_t p20 = big_pow10(20);
      big512_t q, r;
      big_divmod(&c, &p20, &q, &r);
      if (!big_is_zero(&r)) sticky = true;
      c = q;
      dec_exp += 20;
    }
  }
  return bid_finalize(spec, neg, c, dec_exp, sticky, mode);
}

/* Exact BID decimal -> IEEE 754 binary float (`sign, mant_bits, exp_bits, exp_bias`) converter. */
static void bid_to_binfloat_core(
    const bid_unpacked_t *u,
    int sig_bits,
    int exp_max_biased,
    int exp_bias,
    bool *out_neg,
    silk_u128 *out_mant,
    int *out_biased_exp,
    bool *out_inf,
    bool *out_nan) {
  *out_neg = u->neg;
  *out_mant = 0;
  *out_biased_exp = 0;
  *out_inf = false;
  *out_nan = false;
  if (u->kind >= BID_QNAN) {
    *out_nan = true;
    return;
  }
  if (u->kind == BID_INF) {
    *out_inf = true;
    return;
  }
  if (big_is_zero(&u->coeff)) return;

  int d = big_decimal_digits(&u->coeff);
  int sci = d - 1 + u->exp;
  int max_dec_exp = (int)((long)(exp_max_biased - exp_bias) * 30103L / 100000L) + 2;
  int min_dec_exp = (int)((long)(1 - exp_bias - sig_bits) * 30103L / 100000L) - 4;
  if (sci > max_dec_exp) {
    *out_inf = true;
    return;
  }
  if (sci < min_dec_exp) return;

  /* Scale `coeff * 10^exp` iteratively by `10^k` vs `2^b` into `[2^(sig_bits-1), 2^sig_bits)` with sticky. */
  big512_t num = u->coeff;
  big512_t den = big_from_u64(1u);
  int e10 = u->exp;
  int bin_exp = 0;
  bool sticky = false;

  /* Bring `e10` to 0 while keeping `num` and `den` within 420 bits. */
  while (e10 > 0) {
    int step = e10 > 9 ? 9 : e10;
    uint32_t p10 = 1u;
    for (int i = 0; i < step; i++) p10 *= 10u;
    num = big_mul_u32(&num, p10);
    e10 -= step;
    int nb = big_active_bits(&num);
    if (nb > 380) {
      int sh = nb - 350;
      bool lost = false;
      num = big_shr(&num, sh, &lost);
      if (lost) sticky = true;
      bin_exp += sh;
    }
  }
  while (e10 < 0) {
    int step = (-e10) > 9 ? 9 : (-e10);
    uint32_t p10 = 1u;
    for (int i = 0; i < step; i++) p10 *= 10u;
    den = big_mul_u32(&den, p10);
    e10 += step;
    int db = big_active_bits(&den);
    if (db > 120) {
      int nb = big_active_bits(&num);
      if (nb < 480) {
        int lsh = 480 - nb;
        num = big_shl(&num, lsh);
        bin_exp -= lsh;
      }
      big512_t q, r;
      big_divmod(&num, &den, &q, &r);
      if (!big_is_zero(&r)) sticky = true;
      num = q;
      den = big_from_u64(1u);
    }
  }

  /* Now value is `(num / den) * 2^bin_exp` (+ sticky). Align quotient into `[2^(sig_bits-1), 2^sig_bits)`. */
  int nb = big_active_bits(&num);
  int db = big_active_bits(&den);
  int est_exp = (nb - db) + bin_exp;
  int shift = (sig_bits - 1) - (nb - db);
  if (shift > 0) {
    num = big_shl(&num, shift);
  } else if (shift < 0) {
    den = big_shl(&den, -shift);
  }
  big512_t q, r;
  big_divmod(&num, &den, &q, &r);
  silk_u128 top_lim = (silk_u128)1 << (unsigned)sig_bits;
  silk_u128 low_lim = (silk_u128)1 << (unsigned)(sig_bits - 1);
  silk_u128 qv = big_to_u128(&q);
  if (qv >= top_lim) {
    est_exp++;
    den = big_shl(&den, 1);
    big_divmod(&num, &den, &q, &r);
    qv = big_to_u128(&q);
  } else if (qv < low_lim) {
    est_exp--;
    num = big_shl(&num, 1);
    big_divmod(&num, &den, &q, &r);
    qv = big_to_u128(&q);
  }

  int biased = est_exp + exp_bias;
  if (biased <= 0) {
    int sub = 1 - biased;
    if (sub > sig_bits + 2) return;
    den = big_shl(&den, sub);
    big_divmod(&num, &den, &q, &r);
    qv = big_to_u128(&q);
    biased = 0;
  }

  /* Round to nearest, ties to even. */
  big512_t r2 = big_shl(&r, 1);
  int rcmp = big_cmp(&r2, &den);
  if (rcmp > 0 || (rcmp == 0 && (sticky || (qv & 1u) != 0u))) {
    qv++;
    if (biased == 0 && qv >= low_lim) {
      biased = 1;
    } else if (biased > 0 && qv >= top_lim) {
      qv >>= 1;
      biased++;
    }
  }
  if (biased >= exp_max_biased) {
    *out_inf = true;
    return;
  }
  *out_mant = qv;
  *out_biased_exp = biased;
}

static bid_unpacked_t unpack_f32_to_bid(bid_spec_t spec, float x, int mode) {
  uint32_t u;
  bid_memcpy(&u, &x, 4u);
  bool neg = (u >> 31) != 0u;
  int e = (int)((u >> 23) & 0xFFu);
  uint32_t f = u & 0x7FFFFFu;
  if (e == 0xFF) return bid_from_binfloat(spec, neg, 0, 0, f == 0u, f != 0u, mode);
  if (e == 0 && f == 0u) return bid_from_binfloat(spec, neg, 0, 0, false, false, mode);
  silk_u128 m = (e == 0) ? (silk_u128)f : ((silk_u128)0x800000u | (silk_u128)f);
  int be = (e == 0) ? -149 : (e - 150);
  return bid_from_binfloat(spec, neg, m, be, false, false, mode);
}

static bid_unpacked_t unpack_f64_to_bid(bid_spec_t spec, double x, int mode) {
  uint64_t u;
  bid_memcpy(&u, &x, 8u);
  bool neg = (u >> 63) != 0u;
  int e = (int)((u >> 52) & 0x7FFu);
  uint64_t f = u & 0x000FFFFFFFFFFFFFULL;
  if (e == 0x7FF) return bid_from_binfloat(spec, neg, 0, 0, f == 0u, f != 0u, mode);
  if (e == 0 && f == 0u) return bid_from_binfloat(spec, neg, 0, 0, false, false, mode);
  silk_u128 m = (e == 0) ? (silk_u128)f : ((silk_u128)0x0010000000000000ULL | (silk_u128)f);
  int be = (e == 0) ? -1074 : (e - 1075);
  return bid_from_binfloat(spec, neg, m, be, false, false, mode);
}

static bid_unpacked_t unpack_xf80_to_bid(bid_spec_t spec, silk_xf80 x, int mode) {
  uint64_t sig;
  uint16_t se;
  unsigned char raw[16];
  bid_memcpy(raw, &x, sizeof(x) <= 16u ? sizeof(x) : 16u);
  bid_memcpy(&sig, raw, 8u);
  bid_memcpy(&se, raw + 8u, 2u);
  bool neg = (se >> 15) != 0u;
  int e = (int)(se & 0x7FFFu);
  if (e == 0x7FFF) {
    bool inf = (sig & 0x7FFFFFFFFFFFFFFFULL) == 0ULL;
    return bid_from_binfloat(spec, neg, 0, 0, inf, !inf, mode);
  }
  if (e == 0 && sig == 0ULL) return bid_from_binfloat(spec, neg, 0, 0, false, false, mode);
  int be = (e == 0) ? -16445 : (e - 16383 - 63);
  return bid_from_binfloat(spec, neg, (silk_u128)sig, be, false, false, mode);
}

static bid_unpacked_t unpack_f128_to_bid(bid_spec_t spec, silk_f128 x, int mode) {
  uint64_t lo, hi;
  unsigned char raw[16];
  bid_memcpy(raw, &x, 16u);
  bid_memcpy(&lo, raw, 8u);
  bid_memcpy(&hi, raw + 8u, 8u);
  bool neg = (hi >> 63) != 0u;
  int e = (int)((hi >> 48) & 0x7FFFu);
  silk_u128 frac = ((silk_u128)(hi & 0x0000FFFFFFFFFFFFULL) << 64) | (silk_u128)lo;
  if (e == 0x7FFF) return bid_from_binfloat(spec, neg, 0, 0, frac == 0, frac != 0, mode);
  if (e == 0 && frac == 0) return bid_from_binfloat(spec, neg, 0, 0, false, false, mode);
  silk_u128 m = (e == 0) ? frac : (((silk_u128)1 << 112) | frac);
  int be = (e == 0) ? -16494 : (e - 16383 - 112);
  return bid_from_binfloat(spec, neg, m, be, false, false, mode);
}

static float bid_to_f32(const bid_unpacked_t *u) {
  bool neg, is_inf, is_nan;
  silk_u128 mant;
  int be;
  bid_to_binfloat_core(u, 24, 0xFF, 127, &neg, &mant, &be, &is_inf, &is_nan);
  uint32_t bits = neg ? 0x80000000u : 0u;
  if (is_nan) bits = 0x7FC00000u;
  else if (is_inf) bits |= 0x7F800000u;
  else bits |= ((uint32_t)be << 23) | ((uint32_t)mant & 0x7FFFFFu);
  float res;
  bid_memcpy(&res, &bits, 4u);
  return res;
}

static double bid_to_f64(const bid_unpacked_t *u) {
  bool neg, is_inf, is_nan;
  silk_u128 mant;
  int be;
  bid_to_binfloat_core(u, 53, 0x7FF, 1023, &neg, &mant, &be, &is_inf, &is_nan);
  uint64_t bits = neg ? 0x8000000000000000ULL : 0ULL;
  if (is_nan) bits = 0x7FF8000000000000ULL;
  else if (is_inf) bits |= 0x7FF0000000000000ULL;
  else bits |= ((uint64_t)be << 52) | ((uint64_t)mant & 0x000FFFFFFFFFFFFFULL);
  double res;
  bid_memcpy(&res, &bits, 8u);
  return res;
}

static silk_xf80 bid_to_xf80(const bid_unpacked_t *u) {
  bool neg, is_inf, is_nan;
  silk_u128 mant;
  int be;
  bid_to_binfloat_core(u, 64, 0x7FFF, 16383, &neg, &mant, &be, &is_inf, &is_nan);
  unsigned char raw[16];
  for (int i = 0; i < 16; i++) raw[i] = 0u;
  uint64_t sig = 0ULL;
  uint16_t se = neg ? 0x8000u : 0u;
  if (is_nan) {
    sig = 0xC000000000000000ULL;
    se = 0x7FFFu;
  } else if (is_inf) {
    sig = 0x8000000000000000ULL;
    se |= 0x7FFFu;
  } else {
    sig = (uint64_t)mant;
    se |= (uint16_t)(be & 0x7FFFu);
  }
  bid_memcpy(raw, &sig, 8u);
  bid_memcpy(raw + 8u, &se, 2u);
  silk_xf80 res;
  bid_memcpy(&res, raw, sizeof(res) <= 16u ? sizeof(res) : 16u);
  return res;
}

static silk_f128 bid_to_f128(const bid_unpacked_t *u) {
  bool neg, is_inf, is_nan;
  silk_u128 mant;
  int be;
  bid_to_binfloat_core(u, 113, 0x7FFF, 16383, &neg, &mant, &be, &is_inf, &is_nan);
  uint64_t lo = 0ULL, hi = neg ? 0x8000000000000000ULL : 0ULL;
  if (is_nan) {
    hi = 0x7FFF800000000000ULL;
  } else if (is_inf) {
    hi |= 0x7FFF000000000000ULL;
  } else {
    lo = (uint64_t)mant;
    hi |= ((uint64_t)(be & 0x7FFFu) << 48) | ((uint64_t)(mant >> 64) & 0x0000FFFFFFFFFFFFULL);
  }
  unsigned char raw[16];
  bid_memcpy(raw, &lo, 8u);
  bid_memcpy(raw + 8u, &hi, 8u);
  silk_f128 res;
  bid_memcpy(&res, raw, 16u);
  return res;
}

/* ============================================================================
 * Public RT-2 ABI Entry Points: BID32 (`sd`), BID64 (`dd`), BID128 (`td`)
 * ============================================================================ */

/* --- BID32 Arithmetic --- */
silk_bid32 SILK_RT_PREFIX(__silkrt_bid_addsd3)(silk_bid32 a, silk_bid32 b) {
  bid_unpacked_t ua = unpack_sd(a), ub = unpack_sd(b);
  bid_unpacked_t r = bid_add_core(__silkrt_bid_spec32, &ua, &ub, __silkrt_bid_round_mode);
  return pack_sd(&r);
}
silk_bid32 SILK_RT_PREFIX(__silkrt_bid_subsd3)(silk_bid32 a, silk_bid32 b) {
  return SILK_RT_PREFIX(__silkrt_bid_addsd3)(a, b ^ 0x80000000u);
}
silk_bid32 SILK_RT_PREFIX(__silkrt_bid_mulsd3)(silk_bid32 a, silk_bid32 b) {
  bid_unpacked_t ua = unpack_sd(a), ub = unpack_sd(b);
  bid_unpacked_t r = bid_mul_core(__silkrt_bid_spec32, &ua, &ub, __silkrt_bid_round_mode);
  return pack_sd(&r);
}
silk_bid32 SILK_RT_PREFIX(__silkrt_bid_divsd3)(silk_bid32 a, silk_bid32 b) {
  bid_unpacked_t ua = unpack_sd(a), ub = unpack_sd(b);
  bid_unpacked_t r = bid_div_core(__silkrt_bid_spec32, &ua, &ub, __silkrt_bid_round_mode);
  return pack_sd(&r);
}
silk_bid32 SILK_RT_PREFIX(__silkrt_bid_fmasd3)(silk_bid32 a, silk_bid32 b, silk_bid32 c) {
  bid_unpacked_t ua = unpack_sd(a), ub = unpack_sd(b), uc = unpack_sd(c);
  bid_unpacked_t r = bid_fma_core(__silkrt_bid_spec32, &ua, &ub, &uc, __silkrt_bid_round_mode);
  return pack_sd(&r);
}

/* --- BID64 Arithmetic --- */
silk_bid64 SILK_RT_PREFIX(__silkrt_bid_adddd3)(silk_bid64 a, silk_bid64 b) {
  bid_unpacked_t ua = unpack_dd(a), ub = unpack_dd(b);
  bid_unpacked_t r = bid_add_core(__silkrt_bid_spec64, &ua, &ub, __silkrt_bid_round_mode);
  return pack_dd(&r);
}
silk_bid64 SILK_RT_PREFIX(__silkrt_bid_subdd3)(silk_bid64 a, silk_bid64 b) {
  return SILK_RT_PREFIX(__silkrt_bid_adddd3)(a, b ^ 0x8000000000000000ULL);
}
silk_bid64 SILK_RT_PREFIX(__silkrt_bid_muldd3)(silk_bid64 a, silk_bid64 b) {
  bid_unpacked_t ua = unpack_dd(a), ub = unpack_dd(b);
  bid_unpacked_t r = bid_mul_core(__silkrt_bid_spec64, &ua, &ub, __silkrt_bid_round_mode);
  return pack_dd(&r);
}
silk_bid64 SILK_RT_PREFIX(__silkrt_bid_divdd3)(silk_bid64 a, silk_bid64 b) {
  bid_unpacked_t ua = unpack_dd(a), ub = unpack_dd(b);
  bid_unpacked_t r = bid_div_core(__silkrt_bid_spec64, &ua, &ub, __silkrt_bid_round_mode);
  return pack_dd(&r);
}
silk_bid64 SILK_RT_PREFIX(__silkrt_bid_fmadd3)(silk_bid64 a, silk_bid64 b, silk_bid64 c) {
  bid_unpacked_t ua = unpack_dd(a), ub = unpack_dd(b), uc = unpack_dd(c);
  bid_unpacked_t r = bid_fma_core(__silkrt_bid_spec64, &ua, &ub, &uc, __silkrt_bid_round_mode);
  return pack_dd(&r);
}

/* --- BID128 Arithmetic --- */
silk_bid128 SILK_RT_PREFIX(__silkrt_bid_addtd3)(silk_bid128 a, silk_bid128 b) {
  bid_unpacked_t ua = unpack_td(a), ub = unpack_td(b);
  bid_unpacked_t r = bid_add_core(__silkrt_bid_spec128, &ua, &ub, __silkrt_bid_round_mode);
  return pack_td(&r);
}
silk_bid128 SILK_RT_PREFIX(__silkrt_bid_subtd3)(silk_bid128 a, silk_bid128 b) {
  b.hi ^= 0x8000000000000000ULL;
  return SILK_RT_PREFIX(__silkrt_bid_addtd3)(a, b);
}
silk_bid128 SILK_RT_PREFIX(__silkrt_bid_multd3)(silk_bid128 a, silk_bid128 b) {
  bid_unpacked_t ua = unpack_td(a), ub = unpack_td(b);
  bid_unpacked_t r = bid_mul_core(__silkrt_bid_spec128, &ua, &ub, __silkrt_bid_round_mode);
  return pack_td(&r);
}
silk_bid128 SILK_RT_PREFIX(__silkrt_bid_divtd3)(silk_bid128 a, silk_bid128 b) {
  bid_unpacked_t ua = unpack_td(a), ub = unpack_td(b);
  bid_unpacked_t r = bid_div_core(__silkrt_bid_spec128, &ua, &ub, __silkrt_bid_round_mode);
  return pack_td(&r);
}
silk_bid128 SILK_RT_PREFIX(__silkrt_bid_fmatd3)(silk_bid128 a, silk_bid128 b, silk_bid128 c) {
  bid_unpacked_t ua = unpack_td(a), ub = unpack_td(b), uc = unpack_td(c);
  bid_unpacked_t r = bid_fma_core(__silkrt_bid_spec128, &ua, &ub, &uc, __silkrt_bid_round_mode);
  return pack_td(&r);
}

/* --- Comparisons (libgcc BID conventions: eq/ne == 0 if equal, lt/le < 0 or <= 0, gt/ge > 0 or >= 0, unord != 0 if NaN) --- */
#define DEFINE_BID_CMPS(SFX, TYPE, UNPACK)                                   \
  int SILK_RT_PREFIX(__silkrt_bid_unord##SFX##2)(TYPE a, TYPE b) {                  \
    bid_unpacked_t ua = UNPACK(a), ub = UNPACK(b);                           \
    return bid_cmp_core(&ua, &ub) == 2 ? 1 : 0;                              \
  }                                                                          \
  int SILK_RT_PREFIX(__silkrt_bid_eq##SFX##2)(TYPE a, TYPE b) {                     \
    bid_unpacked_t ua = UNPACK(a), ub = UNPACK(b);                           \
    int c = bid_cmp_core(&ua, &ub);                                          \
    return c == 2 ? 1 : c;                                                   \
  }                                                                          \
  int SILK_RT_PREFIX(__silkrt_bid_ne##SFX##2)(TYPE a, TYPE b) {                     \
    return SILK_RT_PREFIX(__silkrt_bid_eq##SFX##2)(a, b);                           \
  }                                                                          \
  int SILK_RT_PREFIX(__silkrt_bid_lt##SFX##2)(TYPE a, TYPE b) {                     \
    bid_unpacked_t ua = UNPACK(a), ub = UNPACK(b);                           \
    int c = bid_cmp_core(&ua, &ub);                                          \
    return c == 2 ? 1 : c;                                                   \
  }                                                                          \
  int SILK_RT_PREFIX(__silkrt_bid_le##SFX##2)(TYPE a, TYPE b) {                     \
    bid_unpacked_t ua = UNPACK(a), ub = UNPACK(b);                           \
    int c = bid_cmp_core(&ua, &ub);                                          \
    return c == 2 ? 1 : c;                                                   \
  }                                                                          \
  int SILK_RT_PREFIX(__silkrt_bid_gt##SFX##2)(TYPE a, TYPE b) {                     \
    bid_unpacked_t ua = UNPACK(a), ub = UNPACK(b);                           \
    int c = bid_cmp_core(&ua, &ub);                                          \
    return c == 2 ? -1 : c;                                                  \
  }                                                                          \
  int SILK_RT_PREFIX(__silkrt_bid_ge##SFX##2)(TYPE a, TYPE b) {                     \
    bid_unpacked_t ua = UNPACK(a), ub = UNPACK(b);                           \
    int c = bid_cmp_core(&ua, &ub);                                          \
    return c == 2 ? -1 : c;                                                  \
  }

DEFINE_BID_CMPS(sd, silk_bid32, unpack_sd)
DEFINE_BID_CMPS(dd, silk_bid64, unpack_dd)
DEFINE_BID_CMPS(td, silk_bid128, unpack_td)

/* --- Decimal <-> Decimal Conversions --- */
silk_bid64 SILK_RT_PREFIX(__silkrt_bid_extendsddd2)(silk_bid32 a) {
  bid_unpacked_t u = unpack_sd(a);
  if (u.kind == BID_SNAN) u.kind = BID_QNAN;
  return pack_dd(&u);
}
silk_bid128 SILK_RT_PREFIX(__silkrt_bid_extendsdtd2)(silk_bid32 a) {
  bid_unpacked_t u = unpack_sd(a);
  if (u.kind == BID_SNAN) u.kind = BID_QNAN;
  return pack_td(&u);
}
silk_bid128 SILK_RT_PREFIX(__silkrt_bid_extendddtd2)(silk_bid64 a) {
  bid_unpacked_t u = unpack_dd(a);
  if (u.kind == BID_SNAN) u.kind = BID_QNAN;
  return pack_td(&u);
}
silk_bid32 SILK_RT_PREFIX(__silkrt_bid_truncddsd2)(silk_bid64 a) {
  bid_unpacked_t u = unpack_dd(a);
  if (u.kind == BID_FINITE) u = bid_finalize(__silkrt_bid_spec32, u.neg, u.coeff, u.exp, false, __silkrt_bid_round_mode);
  else if (u.kind == BID_SNAN) u.kind = BID_QNAN;
  return pack_sd(&u);
}
silk_bid32 SILK_RT_PREFIX(__silkrt_bid_trunctdsd2)(silk_bid128 a) {
  bid_unpacked_t u = unpack_td(a);
  if (u.kind == BID_FINITE) u = bid_finalize(__silkrt_bid_spec32, u.neg, u.coeff, u.exp, false, __silkrt_bid_round_mode);
  else if (u.kind == BID_SNAN) u.kind = BID_QNAN;
  return pack_sd(&u);
}
silk_bid64 SILK_RT_PREFIX(__silkrt_bid_trunctddd2)(silk_bid128 a) {
  bid_unpacked_t u = unpack_td(a);
  if (u.kind == BID_FINITE) u = bid_finalize(__silkrt_bid_spec64, u.neg, u.coeff, u.exp, false, __silkrt_bid_round_mode);
  else if (u.kind == BID_SNAN) u.kind = BID_QNAN;
  return pack_dd(&u);
}

/* --- Integer (i32/u32/i64/u64/i128/u128) <-> Decimal Conversions --- */
#define DEFINE_BID_INT_CONVS(SFX, TYPE, SPEC, UNPACK, PACK)                                         \
  TYPE SILK_RT_PREFIX(__silkrt_bid_floatsi##SFX)(int32_t v) {                                              \
    bid_unpacked_t u = bid_from_i128(SPEC, (silk_i128)v, __silkrt_bid_round_mode); return PACK(&u);     \
  }                                                                                                 \
  TYPE SILK_RT_PREFIX(__silkrt_bid_floatunssi##SFX)(uint32_t v) {                                          \
    bid_unpacked_t u = bid_from_u128(SPEC, (silk_u128)v, __silkrt_bid_round_mode); return PACK(&u);     \
  }                                                                                                 \
  TYPE SILK_RT_PREFIX(__silkrt_bid_floatdi##SFX)(int64_t v) {                                              \
    bid_unpacked_t u = bid_from_i128(SPEC, (silk_i128)v, __silkrt_bid_round_mode); return PACK(&u);     \
  }                                                                                                 \
  TYPE SILK_RT_PREFIX(__silkrt_bid_floatunsdi##SFX)(uint64_t v) {                                          \
    bid_unpacked_t u = bid_from_u128(SPEC, (silk_u128)v, __silkrt_bid_round_mode); return PACK(&u);     \
  }                                                                                                 \
  TYPE SILK_RT_PREFIX(__silkrt_bid_floatti##SFX)(silk_i128 v) {                                            \
    bid_unpacked_t u = bid_from_i128(SPEC, v, __silkrt_bid_round_mode); return PACK(&u);                \
  }                                                                                                 \
  TYPE SILK_RT_PREFIX(__silkrt_bid_floatunsti##SFX)(silk_u128 v) {                                         \
    bid_unpacked_t u = bid_from_u128(SPEC, v, __silkrt_bid_round_mode); return PACK(&u);                \
  }                                                                                                 \
  int32_t SILK_RT_PREFIX(__silkrt_bid_fix##SFX##si)(TYPE a) {                                              \
    bid_unpacked_t u = UNPACK(a); silk_i128 v = bid_to_i128(&u);                                    \
    if (v > INT32_MAX) return INT32_MAX; if (v < INT32_MIN) return INT32_MIN; return (int32_t)v;    \
  }                                                                                                 \
  uint32_t SILK_RT_PREFIX(__silkrt_bid_fixuns##SFX##si)(TYPE a) {                                          \
    bid_unpacked_t u = UNPACK(a); silk_u128 v = bid_to_u128(&u);                                    \
    return v > UINT32_MAX ? UINT32_MAX : (uint32_t)v;                                               \
  }                                                                                                 \
  int64_t SILK_RT_PREFIX(__silkrt_bid_fix##SFX##di)(TYPE a) {                                              \
    bid_unpacked_t u = UNPACK(a); silk_i128 v = bid_to_i128(&u);                                    \
    if (v > INT64_MAX) return INT64_MAX; if (v < INT64_MIN) return INT64_MIN; return (int64_t)v;    \
  }                                                                                                 \
  uint64_t SILK_RT_PREFIX(__silkrt_bid_fixuns##SFX##di)(TYPE a) {                                          \
    bid_unpacked_t u = UNPACK(a); silk_u128 v = bid_to_u128(&u);                                    \
    return v > UINT64_MAX ? UINT64_MAX : (uint64_t)v;                                               \
  }                                                                                                 \
  silk_i128 SILK_RT_PREFIX(__silkrt_bid_fix##SFX##ti)(TYPE a) {                                            \
    bid_unpacked_t u = UNPACK(a); return bid_to_i128(&u);                                           \
  }                                                                                                 \
  silk_u128 SILK_RT_PREFIX(__silkrt_bid_fixuns##SFX##ti)(TYPE a) {                                         \
    bid_unpacked_t u = UNPACK(a); return bid_to_u128(&u);                                           \
  }

DEFINE_BID_INT_CONVS(sd, silk_bid32, __silkrt_bid_spec32, unpack_sd, pack_sd)
DEFINE_BID_INT_CONVS(dd, silk_bid64, __silkrt_bid_spec64, unpack_dd, pack_dd)
DEFINE_BID_INT_CONVS(td, silk_bid128, __silkrt_bid_spec128, unpack_td, pack_td)

/* --- Binary Float (f32 / f64 / f80 / f128) <-> Decimal Conversions --- */
silk_bid32 SILK_RT_PREFIX(__silkrt_bid_extendsfsd)(float x) { bid_unpacked_t u = unpack_f32_to_bid(__silkrt_bid_spec32, x, __silkrt_bid_round_mode); return pack_sd(&u); }
silk_bid32 SILK_RT_PREFIX(__silkrt_bid_truncdfsd)(double x) { bid_unpacked_t u = unpack_f64_to_bid(__silkrt_bid_spec32, x, __silkrt_bid_round_mode); return pack_sd(&u); }
silk_bid32 SILK_RT_PREFIX(__silkrt_bid_truncxfsd)(silk_xf80 x) { bid_unpacked_t u = unpack_xf80_to_bid(__silkrt_bid_spec32, x, __silkrt_bid_round_mode); return pack_sd(&u); }
silk_bid32 SILK_RT_PREFIX(__silkrt_bid_trunctfsd)(silk_f128 x) { bid_unpacked_t u = unpack_f128_to_bid(__silkrt_bid_spec32, x, __silkrt_bid_round_mode); return pack_sd(&u); }

silk_bid64 SILK_RT_PREFIX(__silkrt_bid_extendsfdd)(float x) { bid_unpacked_t u = unpack_f32_to_bid(__silkrt_bid_spec64, x, __silkrt_bid_round_mode); return pack_dd(&u); }
silk_bid64 SILK_RT_PREFIX(__silkrt_bid_extenddfdd)(double x) { bid_unpacked_t u = unpack_f64_to_bid(__silkrt_bid_spec64, x, __silkrt_bid_round_mode); return pack_dd(&u); }
silk_bid64 SILK_RT_PREFIX(__silkrt_bid_truncxfdd)(silk_xf80 x) { bid_unpacked_t u = unpack_xf80_to_bid(__silkrt_bid_spec64, x, __silkrt_bid_round_mode); return pack_dd(&u); }
silk_bid64 SILK_RT_PREFIX(__silkrt_bid_trunctfdd)(silk_f128 x) { bid_unpacked_t u = unpack_f128_to_bid(__silkrt_bid_spec64, x, __silkrt_bid_round_mode); return pack_dd(&u); }

silk_bid128 SILK_RT_PREFIX(__silkrt_bid_extendsftd)(float x) { bid_unpacked_t u = unpack_f32_to_bid(__silkrt_bid_spec128, x, __silkrt_bid_round_mode); return pack_td(&u); }
silk_bid128 SILK_RT_PREFIX(__silkrt_bid_extenddftd)(double x) { bid_unpacked_t u = unpack_f64_to_bid(__silkrt_bid_spec128, x, __silkrt_bid_round_mode); return pack_td(&u); }
silk_bid128 SILK_RT_PREFIX(__silkrt_bid_extendxftd)(silk_xf80 x) { bid_unpacked_t u = unpack_xf80_to_bid(__silkrt_bid_spec128, x, __silkrt_bid_round_mode); return pack_td(&u); }
silk_bid128 SILK_RT_PREFIX(__silkrt_bid_extendtftd)(silk_f128 x) { bid_unpacked_t u = unpack_f128_to_bid(__silkrt_bid_spec128, x, __silkrt_bid_round_mode); return pack_td(&u); }

float SILK_RT_PREFIX(__silkrt_bid_truncsdsf)(silk_bid32 a) { bid_unpacked_t u = unpack_sd(a); return bid_to_f32(&u); }
double SILK_RT_PREFIX(__silkrt_bid_extendsddf)(silk_bid32 a) { bid_unpacked_t u = unpack_sd(a); return bid_to_f64(&u); }
silk_xf80 SILK_RT_PREFIX(__silkrt_bid_extendsdxf)(silk_bid32 a) { bid_unpacked_t u = unpack_sd(a); return bid_to_xf80(&u); }
silk_f128 SILK_RT_PREFIX(__silkrt_bid_extendsdtf)(silk_bid32 a) { bid_unpacked_t u = unpack_sd(a); return bid_to_f128(&u); }

float SILK_RT_PREFIX(__silkrt_bid_truncddsf)(silk_bid64 a) { bid_unpacked_t u = unpack_dd(a); return bid_to_f32(&u); }
double SILK_RT_PREFIX(__silkrt_bid_truncdddf)(silk_bid64 a) { bid_unpacked_t u = unpack_dd(a); return bid_to_f64(&u); }
silk_xf80 SILK_RT_PREFIX(__silkrt_bid_extendddxf)(silk_bid64 a) { bid_unpacked_t u = unpack_dd(a); return bid_to_xf80(&u); }
silk_f128 SILK_RT_PREFIX(__silkrt_bid_extendddtf)(silk_bid64 a) { bid_unpacked_t u = unpack_dd(a); return bid_to_f128(&u); }

float SILK_RT_PREFIX(__silkrt_bid_trunctdsf)(silk_bid128 a) { bid_unpacked_t u = unpack_td(a); return bid_to_f32(&u); }
double SILK_RT_PREFIX(__silkrt_bid_trunctddf)(silk_bid128 a) { bid_unpacked_t u = unpack_td(a); return bid_to_f64(&u); }
silk_xf80 SILK_RT_PREFIX(__silkrt_bid_trunctdxf)(silk_bid128 a) { bid_unpacked_t u = unpack_td(a); return bid_to_xf80(&u); }
silk_f128 SILK_RT_PREFIX(__silkrt_bid_trunctdtf)(silk_bid128 a) { bid_unpacked_t u = unpack_td(a); return bid_to_f128(&u); }

/* ============================================================================
 * The names of libgcc, for objects of GCC. Those take and give a decimal number
 * in a vector register, as the binary one of the same size.
 * ============================================================================ */
#if defined(__x86_64__) && !defined(_WIN32) && defined(__SIZEOF_FLOAT128__)
#define DEFINE_BID_VIEW(SFX, TYPE, VIEW)                                                             \
  static TYPE bid_bits_##SFX(VIEW x) { union { VIEW v; TYPE b; } u; u.v = x; return u.b; }           \
  static VIEW bid_view_##SFX(TYPE x) { union { VIEW v; TYPE b; } u; u.b = x; return u.v; }

DEFINE_BID_VIEW(sd, silk_bid32, float)
DEFINE_BID_VIEW(dd, silk_bid64, double)
DEFINE_BID_VIEW(td, silk_bid128, silk_f128)

#define BID_BINARY(NAME, SFX, VIEW)                                                                  \
  VIEW SILK_RT_PREFIX(__bid_##NAME##SFX##3)(VIEW a, VIEW b) {                                        \
    return bid_view_##SFX(SILK_RT_PREFIX(__silkrt_bid_##NAME##SFX##3)(bid_bits_##SFX(a), bid_bits_##SFX(b))); \
  }
#define BID_COMPARE(NAME, SFX, VIEW)                                                                 \
  long long SILK_RT_PREFIX(__bid_##NAME##SFX##2)(VIEW a, VIEW b) {                                   \
    return SILK_RT_PREFIX(__silkrt_bid_##NAME##SFX##2)(bid_bits_##SFX(a), bid_bits_##SFX(b));        \
  }
/* From a number that is no decimal, and to one. */
#define BID_FROM(NAME, SFX, VIEW, FROM)                                                              \
  VIEW SILK_RT_PREFIX(__bid_##NAME)(FROM x) { return bid_view_##SFX(SILK_RT_PREFIX(__silkrt_bid_##NAME)(x)); }
#define BID_TO(NAME, SFX, VIEW, TO)                                                                  \
  TO SILK_RT_PREFIX(__bid_##NAME)(VIEW x) { return SILK_RT_PREFIX(__silkrt_bid_##NAME)(bid_bits_##SFX(x)); }
#define BID_BETWEEN(NAME, SFX, VIEW, TO, TO_VIEW)                                                    \
  TO_VIEW SILK_RT_PREFIX(__bid_##NAME)(VIEW x) {                                                     \
    return bid_view_##TO(SILK_RT_PREFIX(__silkrt_bid_##NAME)(bid_bits_##SFX(x)));                    \
  }

#define DEFINE_BID_LIBGCC(SFX, VIEW)                                                                 \
  BID_BINARY(add, SFX, VIEW)                                                                         \
  BID_BINARY(sub, SFX, VIEW)                                                                         \
  BID_BINARY(mul, SFX, VIEW)                                                                         \
  BID_BINARY(div, SFX, VIEW)                                                                         \
  BID_COMPARE(unord, SFX, VIEW)                                                                      \
  BID_COMPARE(eq, SFX, VIEW)                                                                         \
  BID_COMPARE(ne, SFX, VIEW)                                                                         \
  BID_COMPARE(lt, SFX, VIEW)                                                                         \
  BID_COMPARE(le, SFX, VIEW)                                                                         \
  BID_COMPARE(gt, SFX, VIEW)                                                                         \
  BID_COMPARE(ge, SFX, VIEW)                                                                         \
  BID_FROM(floatsi##SFX, SFX, VIEW, int32_t)                                                         \
  BID_FROM(floatunssi##SFX, SFX, VIEW, uint32_t)                                                     \
  BID_FROM(floatdi##SFX, SFX, VIEW, int64_t)                                                         \
  BID_FROM(floatunsdi##SFX, SFX, VIEW, uint64_t)                                                     \
  BID_FROM(floatti##SFX, SFX, VIEW, silk_i128)                                                       \
  BID_FROM(floatunsti##SFX, SFX, VIEW, silk_u128)                                                    \
  BID_TO(fix##SFX##si, SFX, VIEW, int32_t)                                                           \
  BID_TO(fixuns##SFX##si, SFX, VIEW, uint32_t)                                                       \
  BID_TO(fix##SFX##di, SFX, VIEW, int64_t)                                                           \
  BID_TO(fixuns##SFX##di, SFX, VIEW, uint64_t)                                                       \
  BID_TO(fix##SFX##ti, SFX, VIEW, silk_i128)                                                         \
  BID_TO(fixuns##SFX##ti, SFX, VIEW, silk_u128)

DEFINE_BID_LIBGCC(sd, float)
DEFINE_BID_LIBGCC(dd, double)
DEFINE_BID_LIBGCC(td, silk_f128)

BID_BETWEEN(extendsddd2, sd, float, dd, double)
BID_BETWEEN(extendsdtd2, sd, float, td, silk_f128)
BID_BETWEEN(extendddtd2, dd, double, td, silk_f128)
BID_BETWEEN(truncddsd2, dd, double, sd, float)
BID_BETWEEN(trunctdsd2, td, silk_f128, sd, float)
BID_BETWEEN(trunctddd2, td, silk_f128, dd, double)

BID_FROM(extendsfsd, sd, float, float)
BID_FROM(truncdfsd, sd, float, double)
BID_FROM(truncxfsd, sd, float, silk_xf80)
BID_FROM(trunctfsd, sd, float, silk_f128)
BID_FROM(extendsfdd, dd, double, float)
BID_FROM(extenddfdd, dd, double, double)
BID_FROM(truncxfdd, dd, double, silk_xf80)
BID_FROM(trunctfdd, dd, double, silk_f128)
BID_FROM(extendsftd, td, silk_f128, float)
BID_FROM(extenddftd, td, silk_f128, double)
BID_FROM(extendxftd, td, silk_f128, silk_xf80)
BID_FROM(extendtftd, td, silk_f128, silk_f128)
BID_TO(truncsdsf, sd, float, float)
BID_TO(extendsddf, sd, float, double)
BID_TO(extendsdxf, sd, float, silk_xf80)
BID_TO(extendsdtf, sd, float, silk_f128)
BID_TO(truncddsf, dd, double, float)
BID_TO(truncdddf, dd, double, double)
BID_TO(extendddxf, dd, double, silk_xf80)
BID_TO(extendddtf, dd, double, silk_f128)
BID_TO(trunctdsf, td, silk_f128, float)
BID_TO(trunctddf, td, silk_f128, double)
BID_TO(trunctdxf, td, silk_f128, silk_xf80)
BID_TO(trunctdtf, td, silk_f128, silk_f128)
#endif
