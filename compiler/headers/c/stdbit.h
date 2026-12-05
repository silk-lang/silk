/* Silk C compiler-owned <stdbit.h> (ISO C23, standard unsigned + _BitInt support, HDR-8). */
#ifndef _SILK_STDBIT_H
#define _SILK_STDBIT_H

#include <limits.h>

#if defined(__STDC_VERSION__) && __STDC_VERSION__ >= 202311L
#define __STDC_VERSION_STDBIT_H__ 202311L
#endif

#ifdef __ORDER_LITTLE_ENDIAN__
#define __STDC_ENDIAN_LITTLE__ __ORDER_LITTLE_ENDIAN__
#else
#define __STDC_ENDIAN_LITTLE__ 1234
#endif

#ifdef __ORDER_BIG_ENDIAN__
#define __STDC_ENDIAN_BIG__ __ORDER_BIG_ENDIAN__
#else
#define __STDC_ENDIAN_BIG__ 4321
#endif

#ifdef __BYTE_ORDER__
#define __STDC_ENDIAN_NATIVE__ __BYTE_ORDER__
#else
#define __STDC_ENDIAN_NATIVE__ __STDC_ENDIAN_LITTLE__
#endif

#if defined(__STDC_VERSION__) && __STDC_VERSION__ >= 199901L

/* Core 64-bit bit primitives shared by all unsigned standard integer widths. */
static inline unsigned int __silk_stdbit_clz_w(unsigned long long v, unsigned int w) {
  if (v == 0ULL) { return w; }
  unsigned int full = (unsigned int)(sizeof(unsigned long long) * CHAR_BIT);
  unsigned int lz = (unsigned int)__builtin_clzll(v);
  return lz - (full - w);
}

static inline unsigned int __silk_stdbit_ctz_w(unsigned long long v, unsigned int w) {
  if (v == 0ULL) { return w; }
  return (unsigned int)__builtin_ctzll(v);
}

static inline unsigned int __silk_stdbit_pop_w(unsigned long long v) {
  return (unsigned int)__builtin_popcountll(v);
}

#define __SILK_STDBIT_FAMILY(SFX, TY)                                                           \
  static inline unsigned int stdc_leading_zeros_##SFX(TY x) {                                   \
    return __silk_stdbit_clz_w((unsigned long long)x, (unsigned int)(sizeof(TY) * CHAR_BIT));   \
  }                                                                                             \
  static inline unsigned int stdc_leading_ones_##SFX(TY x) {                                    \
    return stdc_leading_zeros_##SFX((TY)(~x));                                                  \
  }                                                                                             \
  static inline unsigned int stdc_trailing_zeros_##SFX(TY x) {                                  \
    return __silk_stdbit_ctz_w((unsigned long long)x, (unsigned int)(sizeof(TY) * CHAR_BIT));   \
  }                                                                                             \
  static inline unsigned int stdc_trailing_ones_##SFX(TY x) {                                   \
    return stdc_trailing_zeros_##SFX((TY)(~x));                                                 \
  }                                                                                             \
  static inline unsigned int stdc_first_leading_zero_##SFX(TY x) {                              \
    TY inv = (TY)(~x);                                                                          \
    return inv == (TY)0 ? 0u : stdc_leading_zeros_##SFX(inv) + 1u;                              \
  }                                                                                             \
  static inline unsigned int stdc_first_leading_one_##SFX(TY x) {                               \
    return x == (TY)0 ? 0u : stdc_leading_zeros_##SFX(x) + 1u;                                  \
  }                                                                                             \
  static inline unsigned int stdc_first_trailing_zero_##SFX(TY x) {                             \
    TY inv = (TY)(~x);                                                                          \
    return inv == (TY)0 ? 0u : stdc_trailing_zeros_##SFX(inv) + 1u;                             \
  }                                                                                             \
  static inline unsigned int stdc_first_trailing_one_##SFX(TY x) {                              \
    return x == (TY)0 ? 0u : stdc_trailing_zeros_##SFX(x) + 1u;                                 \
  }                                                                                             \
  static inline unsigned int stdc_count_ones_##SFX(TY x) {                                      \
    return __silk_stdbit_pop_w((unsigned long long)x);                                          \
  }                                                                                             \
  static inline unsigned int stdc_count_zeros_##SFX(TY x) {                                     \
    return (unsigned int)(sizeof(TY) * CHAR_BIT) - stdc_count_ones_##SFX(x);                    \
  }                                                                                             \
  static inline _Bool stdc_has_single_bit_##SFX(TY x) {                                         \
    return x != (TY)0 && (TY)(x & (TY)(x - (TY)1)) == (TY)0;                                    \
  }                                                                                             \
  static inline unsigned int stdc_bit_width_##SFX(TY x) {                                       \
    return x == (TY)0 ? 0u : (unsigned int)(sizeof(TY) * CHAR_BIT) - stdc_leading_zeros_##SFX(x); \
  }                                                                                             \
  static inline TY stdc_bit_floor_##SFX(TY x) {                                                 \
    if (x == (TY)0) { return (TY)0; }                                                           \
    return (TY)((TY)1 << (stdc_bit_width_##SFX(x) - 1u));                                       \
  }                                                                                             \
  static inline TY stdc_bit_ceil_##SFX(TY x) {                                                  \
    if (x <= (TY)1) { return (TY)1; }                                                           \
    unsigned int bw = stdc_bit_width_##SFX((TY)(x - (TY)1));                                    \
    if (bw >= (unsigned int)(sizeof(TY) * CHAR_BIT)) { return (TY)0; }                          \
    return (TY)((TY)1 << bw);                                                                   \
  }

__SILK_STDBIT_FAMILY(uc, unsigned char)
__SILK_STDBIT_FAMILY(us, unsigned short)
__SILK_STDBIT_FAMILY(ui, unsigned int)
__SILK_STDBIT_FAMILY(ul, unsigned long)
__SILK_STDBIT_FAMILY(ull, unsigned long long)

#if defined(__STDC_VERSION__) && __STDC_VERSION__ >= 202311L

#define __SILK_STDBIT_BITINT_SMALL(W)                                                            \
  static inline unsigned int __silk_stdbit_leading_zeros_bi##W(unsigned _BitInt(W) x) {          \
    return __silk_stdbit_clz_w((unsigned long long)x, (unsigned int)(W));                        \
  }                                                                                              \
  static inline unsigned int __silk_stdbit_leading_ones_bi##W(unsigned _BitInt(W) x) {           \
    return __silk_stdbit_leading_zeros_bi##W((unsigned _BitInt(W))(~x));                         \
  }                                                                                              \
  static inline unsigned int __silk_stdbit_trailing_zeros_bi##W(unsigned _BitInt(W) x) {         \
    return __silk_stdbit_ctz_w((unsigned long long)x, (unsigned int)(W));                        \
  }                                                                                              \
  static inline unsigned int __silk_stdbit_trailing_ones_bi##W(unsigned _BitInt(W) x) {          \
    return __silk_stdbit_trailing_zeros_bi##W((unsigned _BitInt(W))(~x));                        \
  }                                                                                              \
  static inline unsigned int __silk_stdbit_first_leading_zero_bi##W(unsigned _BitInt(W) x) {     \
    unsigned _BitInt(W) inv = (unsigned _BitInt(W))(~x);                                         \
    return inv == (unsigned _BitInt(W))0 ? 0u : __silk_stdbit_leading_zeros_bi##W(inv) + 1u;     \
  }                                                                                              \
  static inline unsigned int __silk_stdbit_first_leading_one_bi##W(unsigned _BitInt(W) x) {      \
    return x == (unsigned _BitInt(W))0 ? 0u : __silk_stdbit_leading_zeros_bi##W(x) + 1u;         \
  }                                                                                              \
  static inline unsigned int __silk_stdbit_first_trailing_zero_bi##W(unsigned _BitInt(W) x) {    \
    unsigned _BitInt(W) inv = (unsigned _BitInt(W))(~x);                                         \
    return inv == (unsigned _BitInt(W))0 ? 0u : __silk_stdbit_trailing_zeros_bi##W(inv) + 1u;    \
  }                                                                                              \
  static inline unsigned int __silk_stdbit_first_trailing_one_bi##W(unsigned _BitInt(W) x) {     \
    return x == (unsigned _BitInt(W))0 ? 0u : __silk_stdbit_trailing_zeros_bi##W(x) + 1u;        \
  }                                                                                              \
  static inline unsigned int __silk_stdbit_count_ones_bi##W(unsigned _BitInt(W) x) {             \
    return __silk_stdbit_pop_w((unsigned long long)x);                                           \
  }                                                                                              \
  static inline unsigned int __silk_stdbit_count_zeros_bi##W(unsigned _BitInt(W) x) {            \
    return (unsigned int)(W) - __silk_stdbit_count_ones_bi##W(x);                                \
  }                                                                                              \
  static inline _Bool __silk_stdbit_has_single_bit_bi##W(unsigned _BitInt(W) x) {                \
    return x != (unsigned _BitInt(W))0                                                           \
      && (unsigned _BitInt(W))(x & (unsigned _BitInt(W))(x - (unsigned _BitInt(W))1)) == 0;      \
  }                                                                                              \
  static inline unsigned int __silk_stdbit_bit_width_bi##W(unsigned _BitInt(W) x) {              \
    return x == (unsigned _BitInt(W))0 ? 0u : (unsigned int)(W) - __silk_stdbit_leading_zeros_bi##W(x); \
  }                                                                                              \
  static inline unsigned _BitInt(W) __silk_stdbit_bit_floor_bi##W(unsigned _BitInt(W) x) {       \
    if (x == (unsigned _BitInt(W))0) { return (unsigned _BitInt(W))0; }                          \
    return (unsigned _BitInt(W))((unsigned _BitInt(W))1 << (__silk_stdbit_bit_width_bi##W(x) - 1u)); \
  }                                                                                              \
  static inline unsigned _BitInt(W) __silk_stdbit_bit_ceil_bi##W(unsigned _BitInt(W) x) {        \
    if (x <= (unsigned _BitInt(W))1) { return (unsigned _BitInt(W))1; }                          \
    unsigned int bw = __silk_stdbit_bit_width_bi##W((unsigned _BitInt(W))(x - (unsigned _BitInt(W))1)); \
    if (bw >= (unsigned int)(W)) { return (unsigned _BitInt(W))0; }                              \
    return (unsigned _BitInt(W))((unsigned _BitInt(W))1 << bw);                                  \
  }

__SILK_STDBIT_BITINT_SMALL(8)
__SILK_STDBIT_BITINT_SMALL(16)
__SILK_STDBIT_BITINT_SMALL(32)
__SILK_STDBIT_BITINT_SMALL(64)
#undef __SILK_STDBIT_BITINT_SMALL

#if !defined(BITINT_MAXWIDTH) || BITINT_MAXWIDTH >= 128
static inline unsigned int __silk_stdbit_leading_zeros_bi128(unsigned _BitInt(128) x) {
  unsigned long long hi = (unsigned long long)(x >> 64);
  if (hi != 0ULL) { return (unsigned int)__builtin_clzll(hi); }
  return 64u + __silk_stdbit_clz_w((unsigned long long)x, 64u);
}
static inline unsigned int __silk_stdbit_leading_ones_bi128(unsigned _BitInt(128) x) {
  return __silk_stdbit_leading_zeros_bi128((unsigned _BitInt(128))(~x));
}
static inline unsigned int __silk_stdbit_trailing_zeros_bi128(unsigned _BitInt(128) x) {
  unsigned long long lo = (unsigned long long)x;
  if (lo != 0ULL) { return (unsigned int)__builtin_ctzll(lo); }
  return 64u + __silk_stdbit_ctz_w((unsigned long long)(x >> 64), 64u);
}
static inline unsigned int __silk_stdbit_trailing_ones_bi128(unsigned _BitInt(128) x) {
  return __silk_stdbit_trailing_zeros_bi128((unsigned _BitInt(128))(~x));
}
static inline unsigned int __silk_stdbit_first_leading_zero_bi128(unsigned _BitInt(128) x) {
  unsigned _BitInt(128) inv = (unsigned _BitInt(128))(~x);
  return inv == (unsigned _BitInt(128))0 ? 0u : __silk_stdbit_leading_zeros_bi128(inv) + 1u;
}
static inline unsigned int __silk_stdbit_first_leading_one_bi128(unsigned _BitInt(128) x) {
  return x == (unsigned _BitInt(128))0 ? 0u : __silk_stdbit_leading_zeros_bi128(x) + 1u;
}
static inline unsigned int __silk_stdbit_first_trailing_zero_bi128(unsigned _BitInt(128) x) {
  unsigned _BitInt(128) inv = (unsigned _BitInt(128))(~x);
  return inv == (unsigned _BitInt(128))0 ? 0u : __silk_stdbit_trailing_zeros_bi128(inv) + 1u;
}
static inline unsigned int __silk_stdbit_first_trailing_one_bi128(unsigned _BitInt(128) x) {
  return x == (unsigned _BitInt(128))0 ? 0u : __silk_stdbit_trailing_zeros_bi128(x) + 1u;
}
static inline unsigned int __silk_stdbit_count_ones_bi128(unsigned _BitInt(128) x) {
  return __silk_stdbit_pop_w((unsigned long long)x)
    + __silk_stdbit_pop_w((unsigned long long)(x >> 64));
}
static inline unsigned int __silk_stdbit_count_zeros_bi128(unsigned _BitInt(128) x) {
  return 128u - __silk_stdbit_count_ones_bi128(x);
}
static inline _Bool __silk_stdbit_has_single_bit_bi128(unsigned _BitInt(128) x) {
  return x != (unsigned _BitInt(128))0
    && (unsigned _BitInt(128))(x & (unsigned _BitInt(128))(x - (unsigned _BitInt(128))1)) == 0;
}
static inline unsigned int __silk_stdbit_bit_width_bi128(unsigned _BitInt(128) x) {
  return x == (unsigned _BitInt(128))0 ? 0u : 128u - __silk_stdbit_leading_zeros_bi128(x);
}
static inline unsigned _BitInt(128) __silk_stdbit_bit_floor_bi128(unsigned _BitInt(128) x) {
  if (x == (unsigned _BitInt(128))0) { return (unsigned _BitInt(128))0; }
  return (unsigned _BitInt(128))((unsigned _BitInt(128))1 << (__silk_stdbit_bit_width_bi128(x) - 1u));
}
static inline unsigned _BitInt(128) __silk_stdbit_bit_ceil_bi128(unsigned _BitInt(128) x) {
  if (x <= (unsigned _BitInt(128))1) { return (unsigned _BitInt(128))1; }
  unsigned int bw = __silk_stdbit_bit_width_bi128((unsigned _BitInt(128))(x - (unsigned _BitInt(128))1));
  if (bw >= 128u) { return (unsigned _BitInt(128))0; }
  return (unsigned _BitInt(128))((unsigned _BitInt(128))1 << bw);
}
#endif

#endif /* C23 _BitInt helpers */

#undef __SILK_STDBIT_FAMILY

#if defined(__STDC_VERSION__) && __STDC_VERSION__ >= 202311L && defined(__has_builtin) && !defined(__SILK_STDBIT_NO_BUILTINS)
#if __has_builtin(__builtin_stdc_leading_zeros) && __has_builtin(__builtin_stdc_bit_ceil)
#define __SILK_STDBIT_USE_BUILTINS 1
#endif
#endif

#if defined(__SILK_STDBIT_USE_BUILTINS)

/* Compiler builtins natively handle all standard unsigned types and arbitrary-width _BitInt(N). */
#define stdc_leading_zeros(x)       __builtin_stdc_leading_zeros(x)
#define stdc_leading_ones(x)        __builtin_stdc_leading_ones(x)
#define stdc_trailing_zeros(x)      __builtin_stdc_trailing_zeros(x)
#define stdc_trailing_ones(x)       __builtin_stdc_trailing_ones(x)
#define stdc_first_leading_zero(x)  __builtin_stdc_first_leading_zero(x)
#define stdc_first_leading_one(x)   __builtin_stdc_first_leading_one(x)
#define stdc_first_trailing_zero(x) __builtin_stdc_first_trailing_zero(x)
#define stdc_first_trailing_one(x)  __builtin_stdc_first_trailing_one(x)
#define stdc_count_zeros(x)         __builtin_stdc_count_zeros(x)
#define stdc_count_ones(x)          __builtin_stdc_count_ones(x)
#define stdc_has_single_bit(x)      __builtin_stdc_has_single_bit(x)
#define stdc_bit_width(x)           __builtin_stdc_bit_width(x)
#define stdc_bit_floor(x)           __builtin_stdc_bit_floor(x)
#define stdc_bit_ceil(x)            __builtin_stdc_bit_ceil(x)

#elif defined(__STDC_VERSION__) && __STDC_VERSION__ >= 202311L

#if !defined(BITINT_MAXWIDTH) || BITINT_MAXWIDTH >= 128
#define __SILK_STDBIT_DISPATCH(OP, X)              \
  _Generic((X),                                    \
    unsigned char: stdc_##OP##_uc,                 \
    unsigned short: stdc_##OP##_us,                \
    unsigned int: stdc_##OP##_ui,                  \
    unsigned long: stdc_##OP##_ul,                 \
    unsigned long long: stdc_##OP##_ull,           \
    unsigned _BitInt(8): __silk_stdbit_##OP##_bi8,   \
    unsigned _BitInt(16): __silk_stdbit_##OP##_bi16, \
    unsigned _BitInt(32): __silk_stdbit_##OP##_bi32, \
    unsigned _BitInt(64): __silk_stdbit_##OP##_bi64, \
    unsigned _BitInt(128): __silk_stdbit_##OP##_bi128 \
  )(X)
#else
#define __SILK_STDBIT_DISPATCH(OP, X)              \
  _Generic((X),                                    \
    unsigned char: stdc_##OP##_uc,                 \
    unsigned short: stdc_##OP##_us,                \
    unsigned int: stdc_##OP##_ui,                  \
    unsigned long: stdc_##OP##_ul,                 \
    unsigned long long: stdc_##OP##_ull,           \
    unsigned _BitInt(8): __silk_stdbit_##OP##_bi8,   \
    unsigned _BitInt(16): __silk_stdbit_##OP##_bi16, \
    unsigned _BitInt(32): __silk_stdbit_##OP##_bi32, \
    unsigned _BitInt(64): __silk_stdbit_##OP##_bi64  \
  )(X)
#endif

#define stdc_leading_zeros(x)       __SILK_STDBIT_DISPATCH(leading_zeros, (x))
#define stdc_leading_ones(x)        __SILK_STDBIT_DISPATCH(leading_ones, (x))
#define stdc_trailing_zeros(x)      __SILK_STDBIT_DISPATCH(trailing_zeros, (x))
#define stdc_trailing_ones(x)       __SILK_STDBIT_DISPATCH(trailing_ones, (x))
#define stdc_first_leading_zero(x)  __SILK_STDBIT_DISPATCH(first_leading_zero, (x))
#define stdc_first_leading_one(x)   __SILK_STDBIT_DISPATCH(first_leading_one, (x))
#define stdc_first_trailing_zero(x) __SILK_STDBIT_DISPATCH(first_trailing_zero, (x))
#define stdc_first_trailing_one(x)  __SILK_STDBIT_DISPATCH(first_trailing_one, (x))
#define stdc_count_zeros(x)         __SILK_STDBIT_DISPATCH(count_zeros, (x))
#define stdc_count_ones(x)          __SILK_STDBIT_DISPATCH(count_ones, (x))
#define stdc_has_single_bit(x)      __SILK_STDBIT_DISPATCH(has_single_bit, (x))
#define stdc_bit_width(x)           __SILK_STDBIT_DISPATCH(bit_width, (x))
#define stdc_bit_floor(x)           __SILK_STDBIT_DISPATCH(bit_floor, (x))
#define stdc_bit_ceil(x)            __SILK_STDBIT_DISPATCH(bit_ceil, (x))

#elif defined(__STDC_VERSION__) && __STDC_VERSION__ >= 201112L

#define __SILK_STDBIT_DISPATCH(FN, X) \
  _Generic((X),                       \
    unsigned char: FN##_uc,           \
    unsigned short: FN##_us,          \
    unsigned int: FN##_ui,            \
    unsigned long: FN##_ul,           \
    unsigned long long: FN##_ull      \
  )(X)

#define stdc_leading_zeros(x)       __SILK_STDBIT_DISPATCH(stdc_leading_zeros, (x))
#define stdc_leading_ones(x)        __SILK_STDBIT_DISPATCH(stdc_leading_ones, (x))
#define stdc_trailing_zeros(x)      __SILK_STDBIT_DISPATCH(stdc_trailing_zeros, (x))
#define stdc_trailing_ones(x)       __SILK_STDBIT_DISPATCH(stdc_trailing_ones, (x))
#define stdc_first_leading_zero(x)  __SILK_STDBIT_DISPATCH(stdc_first_leading_zero, (x))
#define stdc_first_leading_one(x)   __SILK_STDBIT_DISPATCH(stdc_first_leading_one, (x))
#define stdc_first_trailing_zero(x) __SILK_STDBIT_DISPATCH(stdc_first_trailing_zero, (x))
#define stdc_first_trailing_one(x)  __SILK_STDBIT_DISPATCH(stdc_first_trailing_one, (x))
#define stdc_count_zeros(x)         __SILK_STDBIT_DISPATCH(stdc_count_zeros, (x))
#define stdc_count_ones(x)          __SILK_STDBIT_DISPATCH(stdc_count_ones, (x))
#define stdc_has_single_bit(x)      __SILK_STDBIT_DISPATCH(stdc_has_single_bit, (x))
#define stdc_bit_width(x)           __SILK_STDBIT_DISPATCH(stdc_bit_width, (x))
#define stdc_bit_floor(x)           __SILK_STDBIT_DISPATCH(stdc_bit_floor, (x))
#define stdc_bit_ceil(x)            __SILK_STDBIT_DISPATCH(stdc_bit_ceil, (x))

#endif /* C11+ / C23 _Generic / builtins */

#endif /* C99+ */

#endif /* _SILK_STDBIT_H */
