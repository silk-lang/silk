/* Silk C compiler-owned <float.h> (ISO C89-C23 binary floating families, HDR-3). */
#ifndef _SILK_FLOAT_H
#define _SILK_FLOAT_H

#if defined(__STDC_VERSION__) && __STDC_VERSION__ >= 202311L
#define __STDC_VERSION_FLOAT_H__ 202311L
#endif

#ifdef __FLT_RADIX__
#define FLT_RADIX __FLT_RADIX__
#else
#define FLT_RADIX 2
#endif

#define FLT_ROUNDS (__builtin_flt_rounds())

#if defined(__STDC_VERSION__) && __STDC_VERSION__ >= 199901L
#ifdef __FLT_EVAL_METHOD__
#define FLT_EVAL_METHOD __FLT_EVAL_METHOD__
#else
#define FLT_EVAL_METHOD 0
#endif
#ifdef __DECIMAL_DIG__
#define DECIMAL_DIG __DECIMAL_DIG__
#else
#define DECIMAL_DIG 17
#endif
#endif

/* float (binary32) */
#define FLT_MANT_DIG __FLT_MANT_DIG__
#define FLT_DIG __FLT_DIG__
#define FLT_MIN_EXP __FLT_MIN_EXP__
#define FLT_MIN_10_EXP __FLT_MIN_10_EXP__
#define FLT_MAX_EXP __FLT_MAX_EXP__
#define FLT_MAX_10_EXP __FLT_MAX_10_EXP__
#define FLT_MAX __FLT_MAX__
#define FLT_EPSILON __FLT_EPSILON__
#define FLT_MIN __FLT_MIN__

/* double (binary64) */
#define DBL_MANT_DIG __DBL_MANT_DIG__
#define DBL_DIG __DBL_DIG__
#define DBL_MIN_EXP __DBL_MIN_EXP__
#define DBL_MIN_10_EXP __DBL_MIN_10_EXP__
#define DBL_MAX_EXP __DBL_MAX_EXP__
#define DBL_MAX_10_EXP __DBL_MAX_10_EXP__
#define DBL_MAX __DBL_MAX__
#define DBL_EPSILON __DBL_EPSILON__
#define DBL_MIN __DBL_MIN__

/* long double (target format: binary64, x87 extended, or binary128) */
#define LDBL_MANT_DIG __LDBL_MANT_DIG__
#define LDBL_DIG __LDBL_DIG__
#define LDBL_MIN_EXP __LDBL_MIN_EXP__
#define LDBL_MIN_10_EXP __LDBL_MIN_10_EXP__
#define LDBL_MAX_EXP __LDBL_MAX_EXP__
#define LDBL_MAX_10_EXP __LDBL_MAX_10_EXP__
#define LDBL_MAX __LDBL_MAX__
#define LDBL_EPSILON __LDBL_EPSILON__
#define LDBL_MIN __LDBL_MIN__

#if defined(__STDC_VERSION__) && __STDC_VERSION__ >= 201112L
#define FLT_DECIMAL_DIG __FLT_DECIMAL_DIG__
#define DBL_DECIMAL_DIG __DBL_DECIMAL_DIG__
#define LDBL_DECIMAL_DIG __LDBL_DECIMAL_DIG__
#define FLT_TRUE_MIN __FLT_DENORM_MIN__
#define DBL_TRUE_MIN __DBL_DENORM_MIN__
#define LDBL_TRUE_MIN __LDBL_DENORM_MIN__
#define FLT_HAS_SUBNORM __FLT_HAS_DENORM__
#define DBL_HAS_SUBNORM __DBL_HAS_DENORM__
#define LDBL_HAS_SUBNORM __LDBL_HAS_DENORM__
#endif

#if defined(__STDC_VERSION__) && __STDC_VERSION__ >= 202311L
#ifdef __FLT_NORM_MAX__
#define FLT_NORM_MAX __FLT_NORM_MAX__
#else
#define FLT_NORM_MAX FLT_MAX
#endif
#ifdef __DBL_NORM_MAX__
#define DBL_NORM_MAX __DBL_NORM_MAX__
#else
#define DBL_NORM_MAX DBL_MAX
#endif
#ifdef __LDBL_NORM_MAX__
#define LDBL_NORM_MAX __LDBL_NORM_MAX__
#else
#define LDBL_NORM_MAX LDBL_MAX
#endif
#define FLT_IS_IEC_60559 1
#define DBL_IS_IEC_60559 1
#if LDBL_MANT_DIG == 53 || LDBL_MANT_DIG == 113
#define LDBL_IS_IEC_60559 1
#else
#define LDBL_IS_IEC_60559 0
#endif
#define FLT_SNAN (__builtin_nansf(""))
#define DBL_SNAN (__builtin_nans(""))
#define LDBL_SNAN (__builtin_nansl(""))
#define INFINITY (__builtin_inff())
#define NAN (__builtin_nanf(""))
#ifdef __STDC_WANT_IEC_60559_BFP_EXT__
#define CR_DECIMAL_DIG (LDBL_DECIMAL_DIG + 3)
#endif
#endif

#endif /* _SILK_FLOAT_H */
