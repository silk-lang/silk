/* Silk C compiler-owned <stdbit.h> (ISO C23, HDR-8). */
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

#undef __SILK_STDBIT_FAMILY

#if defined(__STDC_VERSION__) && __STDC_VERSION__ >= 201112L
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
#endif /* C11+ _Generic */

#endif /* C99+ */

#endif /* _SILK_STDBIT_H */
