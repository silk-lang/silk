/* Silk C compiler-owned <float.h> (ISO C89-C23 binary, decimal, and Annex H families, HDR-3). */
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
#if defined(__STDC_WANT_IEC_60559_BFP_EXT__) || defined(__STDC_WANT_IEC_60559_EXT__)
#define CR_DECIMAL_DIG (LDBL_DECIMAL_DIG + 3)
#endif

/* ============================================================================
 * ISO C23 5.2.4.2.3 Decimal floating-point families (DEC32_, DEC64_, DEC128_)
 * ============================================================================ */
#if defined(__STDC_IEC_60559_DFP__) || defined(__STDC_WANT_IEC_60559_DFP_EXT__) || defined(__STDC_WANT_IEC_60559_TYPES_EXT__)

#ifndef DEC_EVAL_METHOD
#ifdef __DEC_EVAL_METHOD__
#define DEC_EVAL_METHOD __DEC_EVAL_METHOD__
#else
#define DEC_EVAL_METHOD 0
#endif
#endif

#ifdef __DEC_INFINITY__
#define DEC_INFINITY __DEC_INFINITY__
#else
#define DEC_INFINITY ((_Decimal32)(__builtin_inff()))
#endif

#ifdef __DEC_NAN__
#define DEC_NAN __DEC_NAN__
#else
#define DEC_NAN ((_Decimal32)(__builtin_nanf("")))
#endif

/* _Decimal32 (IEEE 754 decimal32 / BID32) */
#ifdef __DEC32_MANT_DIG__
#define DEC32_MANT_DIG __DEC32_MANT_DIG__
#else
#define DEC32_MANT_DIG 7
#endif
#ifdef __DEC32_MIN_EXP__
#define DEC32_MIN_EXP __DEC32_MIN_EXP__
#else
#define DEC32_MIN_EXP (-94)
#endif
#ifdef __DEC32_MAX_EXP__
#define DEC32_MAX_EXP __DEC32_MAX_EXP__
#else
#define DEC32_MAX_EXP 97
#endif
#ifdef __DEC32_MAX__
#define DEC32_MAX __DEC32_MAX__
#else
#define DEC32_MAX 9.999999E96DF
#endif
#ifdef __DEC32_EPSILON__
#define DEC32_EPSILON __DEC32_EPSILON__
#else
#define DEC32_EPSILON 1E-6DF
#endif
#ifdef __DEC32_MIN__
#define DEC32_MIN __DEC32_MIN__
#else
#define DEC32_MIN 1E-95DF
#endif
#ifdef __DEC32_SUBNORMAL_MIN__
#define DEC32_TRUE_MIN __DEC32_SUBNORMAL_MIN__
#else
#define DEC32_TRUE_MIN 0.000001E-95DF
#endif
#ifdef __DEC32_SNAN__
#define DEC32_SNAN __DEC32_SNAN__
#else
#define DEC32_SNAN ((_Decimal32)(__builtin_nansf("")))
#endif

/* _Decimal64 (IEEE 754 decimal64 / BID64) */
#ifdef __DEC64_MANT_DIG__
#define DEC64_MANT_DIG __DEC64_MANT_DIG__
#else
#define DEC64_MANT_DIG 16
#endif
#ifdef __DEC64_MIN_EXP__
#define DEC64_MIN_EXP __DEC64_MIN_EXP__
#else
#define DEC64_MIN_EXP (-382)
#endif
#ifdef __DEC64_MAX_EXP__
#define DEC64_MAX_EXP __DEC64_MAX_EXP__
#else
#define DEC64_MAX_EXP 385
#endif
#ifdef __DEC64_MAX__
#define DEC64_MAX __DEC64_MAX__
#else
#define DEC64_MAX 9.999999999999999E384DD
#endif
#ifdef __DEC64_EPSILON__
#define DEC64_EPSILON __DEC64_EPSILON__
#else
#define DEC64_EPSILON 1E-15DD
#endif
#ifdef __DEC64_MIN__
#define DEC64_MIN __DEC64_MIN__
#else
#define DEC64_MIN 1E-383DD
#endif
#ifdef __DEC64_SUBNORMAL_MIN__
#define DEC64_TRUE_MIN __DEC64_SUBNORMAL_MIN__
#else
#define DEC64_TRUE_MIN 0.000000000000001E-383DD
#endif
#ifdef __DEC64_SNAN__
#define DEC64_SNAN __DEC64_SNAN__
#else
#define DEC64_SNAN ((_Decimal64)(__builtin_nans("")))
#endif

/* _Decimal128 (IEEE 754 decimal128 / BID128) */
#ifdef __DEC128_MANT_DIG__
#define DEC128_MANT_DIG __DEC128_MANT_DIG__
#else
#define DEC128_MANT_DIG 34
#endif
#ifdef __DEC128_MIN_EXP__
#define DEC128_MIN_EXP __DEC128_MIN_EXP__
#else
#define DEC128_MIN_EXP (-6142)
#endif
#ifdef __DEC128_MAX_EXP__
#define DEC128_MAX_EXP __DEC128_MAX_EXP__
#else
#define DEC128_MAX_EXP 6145
#endif
#ifdef __DEC128_MAX__
#define DEC128_MAX __DEC128_MAX__
#else
#define DEC128_MAX 9.999999999999999999999999999999999E6144DL
#endif
#ifdef __DEC128_EPSILON__
#define DEC128_EPSILON __DEC128_EPSILON__
#else
#define DEC128_EPSILON 1E-33DL
#endif
#ifdef __DEC128_MIN__
#define DEC128_MIN __DEC128_MIN__
#else
#define DEC128_MIN 1E-6143DL
#endif
#ifdef __DEC128_SUBNORMAL_MIN__
#define DEC128_TRUE_MIN __DEC128_SUBNORMAL_MIN__
#else
#define DEC128_TRUE_MIN 0.000000000000000000000000000000001E-6143DL
#endif
#ifdef __DEC128_SNAN__
#define DEC128_SNAN __DEC128_SNAN__
#else
#define DEC128_SNAN ((_Decimal128)(__builtin_nansl("")))
#endif

#ifdef __STDC_WANT_IEC_60559_DFP_EXT__
#define DEC32_SUBNORMAL_MIN DEC32_TRUE_MIN
#define DEC64_SUBNORMAL_MIN DEC64_TRUE_MIN
#define DEC128_SUBNORMAL_MIN DEC128_TRUE_MIN
#endif

#endif /* DFP */

/* ============================================================================
 * ISO C23 Annex H Interchange & Extended Floating Families (AN-H / HDR-3)
 * ============================================================================ */
#if defined(__STDC_WANT_IEC_60559_TYPES_EXT__) || defined(__STDC_IEC_60559_TYPES__)

/* _Float16 (IEEE 754 binary16) */
#define FLT16_MANT_DIG 11
#define FLT16_DIG 3
#define FLT16_DECIMAL_DIG 5
#define FLT16_MIN_EXP (-13)
#define FLT16_MIN_10_EXP (-4)
#define FLT16_MAX_EXP 16
#define FLT16_MAX_10_EXP 4
#define FLT16_HAS_SUBNORM 1
#define FLT16_IS_IEC_60559 1
#ifdef __FLT16_MAX__
#define FLT16_MAX __FLT16_MAX__
#define FLT16_NORM_MAX __FLT16_MAX__
#define FLT16_MIN __FLT16_MIN__
#define FLT16_TRUE_MIN __FLT16_DENORM_MIN__
#define FLT16_EPSILON __FLT16_EPSILON__
#else
#define FLT16_MAX 6.5504e+4F16
#define FLT16_NORM_MAX 6.5504e+4F16
#define FLT16_MIN 6.103515625e-5F16
#define FLT16_TRUE_MIN 5.9604644775390625e-8F16
#define FLT16_EPSILON 9.765625e-4F16
#endif
#define FLT16_SNAN ((_Float16)(__builtin_nansf("")))

/* _Float32 (IEEE 754 binary32) */
#define FLT32_MANT_DIG FLT_MANT_DIG
#define FLT32_DIG FLT_DIG
#define FLT32_DECIMAL_DIG FLT_DECIMAL_DIG
#define FLT32_MIN_EXP FLT_MIN_EXP
#define FLT32_MIN_10_EXP FLT_MIN_10_EXP
#define FLT32_MAX_EXP FLT_MAX_EXP
#define FLT32_MAX_10_EXP FLT_MAX_10_EXP
#define FLT32_MAX FLT_MAX
#define FLT32_NORM_MAX FLT_NORM_MAX
#define FLT32_MIN FLT_MIN
#define FLT32_TRUE_MIN FLT_TRUE_MIN
#define FLT32_EPSILON FLT_EPSILON
#define FLT32_HAS_SUBNORM FLT_HAS_SUBNORM
#define FLT32_IS_IEC_60559 1
#define FLT32_SNAN FLT_SNAN

/* _Float64 (IEEE 754 binary64) */
#define FLT64_MANT_DIG DBL_MANT_DIG
#define FLT64_DIG DBL_DIG
#define FLT64_DECIMAL_DIG DBL_DECIMAL_DIG
#define FLT64_MIN_EXP DBL_MIN_EXP
#define FLT64_MIN_10_EXP DBL_MIN_10_EXP
#define FLT64_MAX_EXP DBL_MAX_EXP
#define FLT64_MAX_10_EXP DBL_MAX_10_EXP
#define FLT64_MAX DBL_MAX
#define FLT64_NORM_MAX DBL_NORM_MAX
#define FLT64_MIN DBL_MIN
#define FLT64_TRUE_MIN DBL_TRUE_MIN
#define FLT64_EPSILON DBL_EPSILON
#define FLT64_HAS_SUBNORM DBL_HAS_SUBNORM
#define FLT64_IS_IEC_60559 1
#define FLT64_SNAN DBL_SNAN

/* _Float128 (IEEE 754 binary128) */
#define FLT128_MANT_DIG 113
#define FLT128_DIG 33
#define FLT128_DECIMAL_DIG 36
#define FLT128_MIN_EXP (-16381)
#define FLT128_MIN_10_EXP (-4931)
#define FLT128_MAX_EXP 16384
#define FLT128_MAX_10_EXP 4932
#define FLT128_HAS_SUBNORM 1
#define FLT128_IS_IEC_60559 1
#ifdef __FLT128_MAX__
#define FLT128_MAX __FLT128_MAX__
#define FLT128_NORM_MAX __FLT128_MAX__
#define FLT128_MIN __FLT128_MIN__
#define FLT128_TRUE_MIN __FLT128_DENORM_MIN__
#define FLT128_EPSILON __FLT128_EPSILON__
#else
#define FLT128_MAX 1.18973149535723176508575932662800702e+4932F128
#define FLT128_NORM_MAX 1.18973149535723176508575932662800702e+4932F128
#define FLT128_MIN 3.36210314311209350626267781732175260e-4932F128
#define FLT128_TRUE_MIN 6.47517511943802511092443895822764655e-4966F128
#define FLT128_EPSILON 1.92592994438723585305597794258492732e-34F128
#endif
#ifdef __FLT128_SNAN__
#define FLT128_SNAN __FLT128_SNAN__
#else
#define FLT128_SNAN ((_Float128)(__builtin_nansl("")))
#endif

/* _Float32x (extended binary32 -> IEEE 754 binary64 per Annex H H.2.2) */
#define FLT32X_MANT_DIG FLT64_MANT_DIG
#define FLT32X_DIG FLT64_DIG
#define FLT32X_DECIMAL_DIG FLT64_DECIMAL_DIG
#define FLT32X_MIN_EXP FLT64_MIN_EXP
#define FLT32X_MIN_10_EXP FLT64_MIN_10_EXP
#define FLT32X_MAX_EXP FLT64_MAX_EXP
#define FLT32X_MAX_10_EXP FLT64_MAX_10_EXP
#define FLT32X_MAX FLT64_MAX
#define FLT32X_NORM_MAX FLT64_NORM_MAX
#define FLT32X_MIN FLT64_MIN
#define FLT32X_TRUE_MIN FLT64_TRUE_MIN
#define FLT32X_EPSILON FLT64_EPSILON
#define FLT32X_HAS_SUBNORM FLT64_HAS_SUBNORM
#define FLT32X_IS_IEC_60559 1
#define FLT32X_SNAN FLT64_SNAN

/* _Float64x (extended binary64 -> target x87/binary128 long double when >= 64 bits, else binary128) */
#if LDBL_MANT_DIG >= 64
#define FLT64X_MANT_DIG LDBL_MANT_DIG
#define FLT64X_DIG LDBL_DIG
#define FLT64X_DECIMAL_DIG LDBL_DECIMAL_DIG
#define FLT64X_MIN_EXP LDBL_MIN_EXP
#define FLT64X_MIN_10_EXP LDBL_MIN_10_EXP
#define FLT64X_MAX_EXP LDBL_MAX_EXP
#define FLT64X_MAX_10_EXP LDBL_MAX_10_EXP
#define FLT64X_MAX LDBL_MAX
#define FLT64X_NORM_MAX LDBL_NORM_MAX
#define FLT64X_MIN LDBL_MIN
#define FLT64X_TRUE_MIN LDBL_TRUE_MIN
#define FLT64X_EPSILON LDBL_EPSILON
#define FLT64X_HAS_SUBNORM LDBL_HAS_SUBNORM
#define FLT64X_IS_IEC_60559 LDBL_IS_IEC_60559
#define FLT64X_SNAN LDBL_SNAN
#else
#define FLT64X_MANT_DIG FLT128_MANT_DIG
#define FLT64X_DIG FLT128_DIG
#define FLT64X_DECIMAL_DIG FLT128_DECIMAL_DIG
#define FLT64X_MIN_EXP FLT128_MIN_EXP
#define FLT64X_MIN_10_EXP FLT128_MIN_10_EXP
#define FLT64X_MAX_EXP FLT128_MAX_EXP
#define FLT64X_MAX_10_EXP FLT128_MAX_10_EXP
#define FLT64X_MAX FLT128_MAX
#define FLT64X_NORM_MAX FLT128_NORM_MAX
#define FLT64X_MIN FLT128_MIN
#define FLT64X_TRUE_MIN FLT128_TRUE_MIN
#define FLT64X_EPSILON FLT128_EPSILON
#define FLT64X_HAS_SUBNORM FLT128_HAS_SUBNORM
#define FLT64X_IS_IEC_60559 1
#define FLT64X_SNAN FLT128_SNAN
#endif

/* _Float128x (extended binary128) */
#define FLT128X_MANT_DIG FLT128_MANT_DIG
#define FLT128X_DIG FLT128_DIG
#define FLT128X_DECIMAL_DIG FLT128_DECIMAL_DIG
#define FLT128X_MIN_EXP FLT128_MIN_EXP
#define FLT128X_MIN_10_EXP FLT128_MIN_10_EXP
#define FLT128X_MAX_EXP FLT128_MAX_EXP
#define FLT128X_MAX_10_EXP FLT128_MAX_10_EXP
#define FLT128X_MAX FLT128_MAX
#define FLT128X_NORM_MAX FLT128_NORM_MAX
#define FLT128X_MIN FLT128_MIN
#define FLT128X_TRUE_MIN FLT128_TRUE_MIN
#define FLT128X_EPSILON FLT128_EPSILON
#define FLT128X_HAS_SUBNORM FLT128_HAS_SUBNORM
#define FLT128X_IS_IEC_60559 1
#define FLT128X_SNAN FLT128_SNAN

/* _Decimal64x & _Decimal128x (Annex H extended decimal -> decimal128 characteristics) */
#if defined(__STDC_IEC_60559_DFP__) || defined(__STDC_WANT_IEC_60559_DFP_EXT__) || defined(__STDC_WANT_IEC_60559_TYPES_EXT__)
#define DEC64X_MANT_DIG DEC128_MANT_DIG
#define DEC64X_MIN_EXP DEC128_MIN_EXP
#define DEC64X_MAX_EXP DEC128_MAX_EXP
#define DEC64X_MAX DEC128_MAX
#define DEC64X_EPSILON DEC128_EPSILON
#define DEC64X_MIN DEC128_MIN
#define DEC64X_TRUE_MIN DEC128_TRUE_MIN
#define DEC64X_SNAN DEC128_SNAN

#define DEC128X_MANT_DIG DEC128_MANT_DIG
#define DEC128X_MIN_EXP DEC128_MIN_EXP
#define DEC128X_MAX_EXP DEC128_MAX_EXP
#define DEC128X_MAX DEC128_MAX
#define DEC128X_EPSILON DEC128_EPSILON
#define DEC128X_MIN DEC128_MIN
#define DEC128X_TRUE_MIN DEC128_TRUE_MIN
#define DEC128X_SNAN DEC128_SNAN
#endif

#endif /* Annex H types */

#endif /* C23 */

#endif /* _SILK_FLOAT_H */
