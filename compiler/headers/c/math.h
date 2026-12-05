/* Silk C compiler-side <math.h> overlay and freestanding fallback (ISO C89-C23, HDR-11). */
#ifndef _SILK_MATH_H
#define _SILK_MATH_H

#if defined(__has_include_next)
#if __has_include_next(<math.h>)
#if defined(__clang__)
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wgnu-include-next"
#endif
#include_next <math.h>
#if defined(__clang__)
#pragma clang diagnostic pop
#endif
#define _SILK_MATH_HOSTED_NEXT 1
#endif
#endif

#if defined(__STDC_VERSION__) && __STDC_VERSION__ >= 202311L
#ifndef __STDC_VERSION_MATH_H__
#define __STDC_VERSION_MATH_H__ 202311L
#endif
#endif

#ifndef _SILK_MATH_HOSTED_NEXT

/* FLT_EVAL_METHOD-dependent float_t and double_t (ISO C99-C23 7.12). */
#if defined(__FLT_EVAL_METHOD__) && __FLT_EVAL_METHOD__ == 1
typedef double float_t;
typedef double double_t;
#elif defined(__FLT_EVAL_METHOD__) && __FLT_EVAL_METHOD__ == 2
typedef long double float_t;
typedef long double double_t;
#else
typedef float float_t;
typedef double double_t;
#endif

#define FP_NAN       0
#define FP_INFINITE  1
#define FP_ZERO      2
#define FP_SUBNORMAL 3
#define FP_NORMAL    4

#define MATH_ERRNO       1
#define MATH_ERREXCEPT   2
#define math_errhandling (MATH_ERREXCEPT)

/* Freestanding math function declarations backed by rt_freestanding.c. */
double fabs(double x);
float fabsf(float x);
long double fabsl(long double x);
double copysign(double x, double y);
float copysignf(float x, float y);
long double copysignl(long double x, long double y);
double fmax(double x, double y);
float fmaxf(float x, float y);
long double fmaxl(long double x, long double y);
double fmin(double x, double y);
float fminf(float x, float y);
long double fminl(long double x, long double y);
double trunc(double x);
float truncf(float x);
long double truncl(long double x);
double floor(double x);
float floorf(float x);
long double floorl(long double x);
double ceil(double x);
float ceilf(float x);
long double ceill(long double x);

#endif /* !_SILK_MATH_HOSTED_NEXT */

/* Standard compiler-backed infinity, NaN, and huge-value macros. */
#ifndef HUGE_VAL
#define HUGE_VAL (__builtin_huge_val())
#endif
#ifndef HUGE_VALF
#define HUGE_VALF (__builtin_huge_valf())
#endif
#ifndef HUGE_VALL
#define HUGE_VALL (__builtin_huge_vall())
#endif
#ifndef INFINITY
#define INFINITY (__builtin_inff())
#endif
#ifndef NAN
#define NAN (__builtin_nanf(""))
#endif

/* Classification macros backed by compiler builtins. */
#ifndef fpclassify
#define fpclassify(x) __builtin_fpclassify(FP_NAN, FP_INFINITE, FP_NORMAL, FP_SUBNORMAL, FP_ZERO, (x))
#endif
#ifndef isfinite
#define isfinite(x) __builtin_isfinite(x)
#endif
#ifndef isinf
#define isinf(x) __builtin_isinf(x)
#endif
#ifndef isnan
#define isnan(x) __builtin_isnan(x)
#endif
#ifndef isnormal
#define isnormal(x) __builtin_isnormal(x)
#endif
#ifndef signbit
#define signbit(x) __builtin_signbit(x)
#endif

/* Quiet IEEE-754 comparison macros. */
#ifndef isgreater
#define isgreater(x, y) __builtin_isgreater((x), (y))
#endif
#ifndef isgreaterequal
#define isgreaterequal(x, y) __builtin_isgreaterequal((x), (y))
#endif
#ifndef isless
#define isless(x, y) __builtin_isless((x), (y))
#endif
#ifndef islessequal
#define islessequal(x, y) __builtin_islessequal((x), (y))
#endif
#ifndef islessgreater
#define islessgreater(x, y) __builtin_islessgreater((x), (y))
#endif
#ifndef isunordered
#define isunordered(x, y) __builtin_isunordered((x), (y))
#endif

/* C23 additional classification and signaling comparison macros. */
#if defined(__STDC_VERSION__) && __STDC_VERSION__ >= 202311L
#ifndef iscanonical
#define iscanonical(x) ((void)(x), 1)
#endif
#ifndef issignaling
#define issignaling(x) __builtin_issignaling(x)
#endif
#ifndef issubnormal
#define issubnormal(x) __builtin_issubnormal(x)
#endif
#ifndef iszero
#define iszero(x) __builtin_iszero(x)
#endif
#ifndef iseqsig
static inline int __silk_iseqsig_f(float a, float b) { return (a <= b) && (b <= a); }
static inline int __silk_iseqsig_d(double a, double b) { return (a <= b) && (b <= a); }
static inline int __silk_iseqsig_l(long double a, long double b) { return (a <= b) && (b <= a); }
#define iseqsig(x, y)                       \
  _Generic((x) + (y),                       \
    float: __silk_iseqsig_f,                \
    long double: __silk_iseqsig_l,          \
    default: __silk_iseqsig_d               \
  )((x), (y))
#endif
#endif /* C23 */

#endif /* _SILK_MATH_H */
