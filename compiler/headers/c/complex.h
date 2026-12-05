/* Silk C compiler overlay <complex.h> (ISO C99-C23, LIB-5 / TY-8).
 * Chains to the platform C library's <complex.h> via #include_next and ensures
 * C11/C23 CMPLX / CMPLXF / CMPLXL macros are always available even on SDKs
 * (such as Apple's) that guard them behind __clang__.
 */
#ifndef _SILK_COMPLEX_H_OVERLAY
#define _SILK_COMPLEX_H_OVERLAY

#if defined(__has_include_next)
#if __has_include_next(<complex.h>)
#if defined(__clang__)
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wgnu-include-next"
#endif
#include_next <complex.h>
#if defined(__clang__)
#pragma clang diagnostic pop
#endif
#endif
#endif

#ifndef complex
#define complex _Complex
#endif

#if defined(__STDC_VERSION__) && __STDC_VERSION__ >= 201112L
#ifndef CMPLX
#define CMPLX(x, y) __builtin_complex((double)(x), (double)(y))
#endif
#ifndef CMPLXF
#define CMPLXF(x, y) __builtin_complex((float)(x), (float)(y))
#endif
#ifndef CMPLXL
#define CMPLXL(x, y) __builtin_complex((long double)(x), (long double)(y))
#endif
#endif

#if defined(__STDC_VERSION__) && __STDC_VERSION__ >= 202311L
#ifndef __STDC_VERSION_COMPLEX_H__
#define __STDC_VERSION_COMPLEX_H__ 202311L
#endif
#endif

#endif /* _SILK_COMPLEX_H_OVERLAY */
