/* Silk C compiler-owned <tgmath.h> (ISO C99-C23, HDR-10). */
#ifndef _SILK_TGMATH_H
#define _SILK_TGMATH_H

#include <math.h>

#if defined(__has_include)
#if __has_include(<complex.h>)
#include <complex.h>
#endif
#endif

#if defined(__STDC_VERSION__) && __STDC_VERSION__ >= 202311L
#define __STDC_VERSION_TGMATH_H__ 202311L
#endif

#if defined(__STDC_VERSION__) && __STDC_VERSION__ >= 201112L

/* ISO C23 7.27 argument-type promotion helpers (integers map to double). */
#define __SILK_TG_REAL_KEY(x) \
  _Generic((x),               \
    float: (float)0,          \
    long double: (long double)0, \
    default: (double)0        \
  )

#ifndef __STDC_NO_COMPLEX__
#define __SILK_TG_RC_KEY(x)                  \
  _Generic((x),                              \
    float: (float)0,                         \
    long double: (long double)0,             \
    float _Complex: (float _Complex)0,       \
    double _Complex: (double _Complex)0,     \
    long double _Complex: (long double _Complex)0, \
    default: (double)0                       \
  )

#define __SILK_TG_DISPATCH_RC1(FN, CFN, X) \
  _Generic(__SILK_TG_RC_KEY(X),            \
    float: FN##f,                          \
    double: FN,                            \
    long double: FN##l,                    \
    float _Complex: CFN##f,                \
    double _Complex: CFN,                  \
    long double _Complex: CFN##l           \
  )(X)

#define __SILK_TG_DISPATCH_RC2(FN, CFN, X, Y)              \
  _Generic(__SILK_TG_RC_KEY(X) + __SILK_TG_RC_KEY(Y),      \
    float: FN##f,                                          \
    double: FN,                                            \
    long double: FN##l,                                    \
    float _Complex: CFN##f,                                \
    double _Complex: CFN,                                  \
    long double _Complex: CFN##l                           \
  )((X), (Y))

#define __SILK_TG_DISPATCH_C1(CFN, Z)      \
  _Generic(__SILK_TG_RC_KEY(Z),            \
    float: CFN##f,                         \
    float _Complex: CFN##f,                \
    long double: CFN##l,                   \
    long double _Complex: CFN##l,          \
    default: CFN                           \
  )(Z)
#else
#define __SILK_TG_DISPATCH_RC1(FN, CFN, X) __SILK_TG_DISPATCH_R1(FN, (X))
#define __SILK_TG_DISPATCH_RC2(FN, CFN, X, Y) __SILK_TG_DISPATCH_R2(FN, (X), (Y))
#endif

#define __SILK_TG_DISPATCH_R1(FN, X) \
  _Generic(__SILK_TG_REAL_KEY(X),    \
    float: FN##f,                    \
    long double: FN##l,              \
    default: FN                      \
  )(X)

#define __SILK_TG_DISPATCH_R2(FN, X, Y)                      \
  _Generic(__SILK_TG_REAL_KEY(X) + __SILK_TG_REAL_KEY(Y),    \
    float: FN##f,                                            \
    long double: FN##l,                                      \
    default: FN                                              \
  )((X), (Y))

#define __SILK_TG_DISPATCH_R3(FN, X, Y, Z)                                        \
  _Generic(__SILK_TG_REAL_KEY(X) + __SILK_TG_REAL_KEY(Y) + __SILK_TG_REAL_KEY(Z), \
    float: FN##f,                                                                 \
    long double: FN##l,                                                           \
    default: FN                                                                   \
  )((X), (Y), (Z))

#define __SILK_TG_DISPATCH_R1_A1(FN, X, A) \
  _Generic(__SILK_TG_REAL_KEY(X),          \
    float: FN##f,                          \
    long double: FN##l,                    \
    default: FN                            \
  )((X), (A))

#define __SILK_TG_DISPATCH_R1_A2(FN, X, A, B) \
  _Generic(__SILK_TG_REAL_KEY(X),             \
    float: FN##f,                             \
    long double: FN##l,                       \
    default: FN                               \
  )((X), (A), (B))

#define __SILK_TG_DISPATCH_R2_A1(FN, X, Y, A)                \
  _Generic(__SILK_TG_REAL_KEY(X) + __SILK_TG_REAL_KEY(Y),    \
    float: FN##f,                                            \
    long double: FN##l,                                      \
    default: FN                                              \
  )((X), (Y), (A))

/* Real + complex type-generic macros */
#define acos(x)  __SILK_TG_DISPATCH_RC1(acos, cacos, (x))
#define asin(x)  __SILK_TG_DISPATCH_RC1(asin, casin, (x))
#define atan(x)  __SILK_TG_DISPATCH_RC1(atan, catan, (x))
#define acosh(x) __SILK_TG_DISPATCH_RC1(acosh, cacosh, (x))
#define asinh(x) __SILK_TG_DISPATCH_RC1(asinh, casinh, (x))
#define atanh(x) __SILK_TG_DISPATCH_RC1(atanh, catanh, (x))
#define cos(x)   __SILK_TG_DISPATCH_RC1(cos, ccos, (x))
#define sin(x)   __SILK_TG_DISPATCH_RC1(sin, csin, (x))
#define tan(x)   __SILK_TG_DISPATCH_RC1(tan, ctan, (x))
#define cosh(x)  __SILK_TG_DISPATCH_RC1(cosh, ccosh, (x))
#define sinh(x)  __SILK_TG_DISPATCH_RC1(sinh, csinh, (x))
#define tanh(x)  __SILK_TG_DISPATCH_RC1(tanh, ctanh, (x))
#define exp(x)   __SILK_TG_DISPATCH_RC1(exp, cexp, (x))
#define log(x)   __SILK_TG_DISPATCH_RC1(log, clog, (x))
#define pow(x, y) __SILK_TG_DISPATCH_RC2(pow, cpow, (x), (y))
#define sqrt(x)  __SILK_TG_DISPATCH_RC1(sqrt, csqrt, (x))
#define fabs(x)  __SILK_TG_DISPATCH_RC1(fabs, cabs, (x))

/* Complex-only type-generic macros */
#ifndef __STDC_NO_COMPLEX__
#define carg(z)  __SILK_TG_DISPATCH_C1(carg, (z))
#define cimag(z) __SILK_TG_DISPATCH_C1(cimag, (z))
#define conj(z)  __SILK_TG_DISPATCH_C1(conj, (z))
#define cproj(z) __SILK_TG_DISPATCH_C1(cproj, (z))
#define creal(z) __SILK_TG_DISPATCH_C1(creal, (z))
#endif

/* Real-only C99/C11/C17 type-generic macros */
#define atan2(y, x)      __SILK_TG_DISPATCH_R2(atan2, (y), (x))
#define cbrt(x)          __SILK_TG_DISPATCH_R1(cbrt, (x))
#define ceil(x)          __SILK_TG_DISPATCH_R1(ceil, (x))
#define copysign(x, y)   __SILK_TG_DISPATCH_R2(copysign, (x), (y))
#define erf(x)           __SILK_TG_DISPATCH_R1(erf, (x))
#define erfc(x)          __SILK_TG_DISPATCH_R1(erfc, (x))
#define exp2(x)          __SILK_TG_DISPATCH_R1(exp2, (x))
#define expm1(x)         __SILK_TG_DISPATCH_R1(expm1, (x))
#define fdim(x, y)       __SILK_TG_DISPATCH_R2(fdim, (x), (y))
#define floor(x)         __SILK_TG_DISPATCH_R1(floor, (x))
#define fma(x, y, z)     __SILK_TG_DISPATCH_R3(fma, (x), (y), (z))
#define fmax(x, y)       __SILK_TG_DISPATCH_R2(fmax, (x), (y))
#define fmin(x, y)       __SILK_TG_DISPATCH_R2(fmin, (x), (y))
#define fmod(x, y)       __SILK_TG_DISPATCH_R2(fmod, (x), (y))
#define frexp(x, p)      __SILK_TG_DISPATCH_R1_A1(frexp, (x), (p))
#define hypot(x, y)      __SILK_TG_DISPATCH_R2(hypot, (x), (y))
#define ilogb(x)         __SILK_TG_DISPATCH_R1(ilogb, (x))
#define ldexp(x, n)      __SILK_TG_DISPATCH_R1_A1(ldexp, (x), (n))
#define lgamma(x)        __SILK_TG_DISPATCH_R1(lgamma, (x))
#define llrint(x)        __SILK_TG_DISPATCH_R1(llrint, (x))
#define llround(x)       __SILK_TG_DISPATCH_R1(llround, (x))
#define log10(x)         __SILK_TG_DISPATCH_R1(log10, (x))
#define log1p(x)         __SILK_TG_DISPATCH_R1(log1p, (x))
#define log2(x)          __SILK_TG_DISPATCH_R1(log2, (x))
#define logb(x)          __SILK_TG_DISPATCH_R1(logb, (x))
#define lrint(x)         __SILK_TG_DISPATCH_R1(lrint, (x))
#define lround(x)        __SILK_TG_DISPATCH_R1(lround, (x))
#define nearbyint(x)     __SILK_TG_DISPATCH_R1(nearbyint, (x))
#define nextafter(x, y)  __SILK_TG_DISPATCH_R2(nextafter, (x), (y))
#define nexttoward(x, y) __SILK_TG_DISPATCH_R1_A1(nexttoward, (x), (y))
#define remainder(x, y)  __SILK_TG_DISPATCH_R2(remainder, (x), (y))
#define remquo(x, y, q)  __SILK_TG_DISPATCH_R2_A1(remquo, (x), (y), (q))
#define rint(x)          __SILK_TG_DISPATCH_R1(rint, (x))
#define round(x)         __SILK_TG_DISPATCH_R1(round, (x))
#define scalbln(x, n)    __SILK_TG_DISPATCH_R1_A1(scalbln, (x), (n))
#define scalbn(x, n)     __SILK_TG_DISPATCH_R1_A1(scalbn, (x), (n))
#define tgamma(x)        __SILK_TG_DISPATCH_R1(tgamma, (x))
#define trunc(x)         __SILK_TG_DISPATCH_R1(trunc, (x))

/* C23 additional real-only and narrowing type-generic macros */
#if __STDC_VERSION__ >= 202311L
#define acospi(x)             __SILK_TG_DISPATCH_R1(acospi, (x))
#define asinpi(x)             __SILK_TG_DISPATCH_R1(asinpi, (x))
#define atanpi(x)             __SILK_TG_DISPATCH_R1(atanpi, (x))
#define atan2pi(y, x)         __SILK_TG_DISPATCH_R2(atan2pi, (y), (x))
#define cospi(x)              __SILK_TG_DISPATCH_R1(cospi, (x))
#define sinpi(x)              __SILK_TG_DISPATCH_R1(sinpi, (x))
#define tanpi(x)              __SILK_TG_DISPATCH_R1(tanpi, (x))
#define exp10(x)              __SILK_TG_DISPATCH_R1(exp10, (x))
#define exp10m1(x)            __SILK_TG_DISPATCH_R1(exp10m1, (x))
#define exp2m1(x)             __SILK_TG_DISPATCH_R1(exp2m1, (x))
#define log10p1(x)            __SILK_TG_DISPATCH_R1(log10p1, (x))
#define log2p1(x)             __SILK_TG_DISPATCH_R1(log2p1, (x))
#define logp1(x)              __SILK_TG_DISPATCH_R1(logp1, (x))
#define rsqrt(x)              __SILK_TG_DISPATCH_R1(rsqrt, (x))
#define compoundn(x, n)       __SILK_TG_DISPATCH_R1_A1(compoundn, (x), (n))
#define pown(x, n)            __SILK_TG_DISPATCH_R1_A1(pown, (x), (n))
#define powr(x, y)            __SILK_TG_DISPATCH_R2(powr, (x), (y))
#define rootn(x, n)           __SILK_TG_DISPATCH_R1_A1(rootn, (x), (n))
#define fmaximum(x, y)        __SILK_TG_DISPATCH_R2(fmaximum, (x), (y))
#define fminimum(x, y)        __SILK_TG_DISPATCH_R2(fminimum, (x), (y))
#define fmaximum_num(x, y)    __SILK_TG_DISPATCH_R2(fmaximum_num, (x), (y))
#define fminimum_num(x, y)    __SILK_TG_DISPATCH_R2(fminimum_num, (x), (y))
#define fmaximum_mag(x, y)    __SILK_TG_DISPATCH_R2(fmaximum_mag, (x), (y))
#define fminimum_mag(x, y)    __SILK_TG_DISPATCH_R2(fminimum_mag, (x), (y))
#define fmaximum_mag_num(x, y) __SILK_TG_DISPATCH_R2(fmaximum_mag_num, (x), (y))
#define fminimum_mag_num(x, y) __SILK_TG_DISPATCH_R2(fminimum_mag_num, (x), (y))
#define roundeven(x)          __SILK_TG_DISPATCH_R1(roundeven, (x))
#define fromfp(x, r, w)       __SILK_TG_DISPATCH_R1_A2(fromfp, (x), (r), (w))
#define ufromfp(x, r, w)      __SILK_TG_DISPATCH_R1_A2(ufromfp, (x), (r), (w))
#define fromfpx(x, r, w)      __SILK_TG_DISPATCH_R1_A2(fromfpx, (x), (r), (w))
#define ufromfpx(x, r, w)     __SILK_TG_DISPATCH_R1_A2(ufromfpx, (x), (r), (w))
#define llogb(x)              __SILK_TG_DISPATCH_R1(llogb, (x))
#define nextup(x)             __SILK_TG_DISPATCH_R1(nextup, (x))
#define nextdown(x)           __SILK_TG_DISPATCH_R1(nextdown, (x))

#define __SILK_TG_NARROW2(FN, X, Y)                          \
  _Generic(__SILK_TG_REAL_KEY(X) + __SILK_TG_REAL_KEY(Y),    \
    long double: FN##l,                                      \
    default: FN                                              \
  )((X), (Y))

#define __SILK_TG_NARROW3(FN, X, Y, Z)                                            \
  _Generic(__SILK_TG_REAL_KEY(X) + __SILK_TG_REAL_KEY(Y) + __SILK_TG_REAL_KEY(Z), \
    long double: FN##l,                                                           \
    default: FN                                                                   \
  )((X), (Y), (Z))

#define __SILK_TG_NARROW1(FN, X) \
  _Generic(__SILK_TG_REAL_KEY(X), \
    long double: FN##l,           \
    default: FN                   \
  )(X)

#define fadd(x, y)    __SILK_TG_NARROW2(fadd, (x), (y))
#define fsub(x, y)    __SILK_TG_NARROW2(fsub, (x), (y))
#define fmul(x, y)    __SILK_TG_NARROW2(fmul, (x), (y))
#define fdiv(x, y)    __SILK_TG_NARROW2(fdiv, (x), (y))
#define ffma(x, y, z) __SILK_TG_NARROW3(ffma, (x), (y), (z))
#define fsqrt(x)      __SILK_TG_NARROW1(fsqrt, (x))
#define dadd(x, y)    __SILK_TG_NARROW2(dadd, (x), (y))
#define dsub(x, y)    __SILK_TG_NARROW2(dsub, (x), (y))
#define dmul(x, y)    __SILK_TG_NARROW2(dmul, (x), (y))
#define ddiv(x, y)    __SILK_TG_NARROW2(ddiv, (x), (y))
#define dfma(x, y, z) __SILK_TG_NARROW3(dfma, (x), (y), (z))
#define dsqrt(x)      __SILK_TG_NARROW1(dsqrt, (x))
#endif /* C23 */

#endif /* C11+ */

#endif /* _SILK_TGMATH_H */
