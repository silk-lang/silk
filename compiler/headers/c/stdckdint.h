/* Silk C compiler-owned <stdckdint.h> (ISO C23, HDR-9). */
#ifndef _SILK_STDCKDINT_H
#define _SILK_STDCKDINT_H

#if defined(__STDC_VERSION__) && __STDC_VERSION__ >= 202311L
#define __STDC_VERSION_STDCKDINT_H__ 202311L
#endif

#if defined(__STDC_VERSION__) && __STDC_VERSION__ >= 199901L
#define ckd_add(res, lhs, rhs) ((_Bool)__builtin_add_overflow((lhs), (rhs), (res)))
#define ckd_sub(res, lhs, rhs) ((_Bool)__builtin_sub_overflow((lhs), (rhs), (res)))
#define ckd_mul(res, lhs, rhs) ((_Bool)__builtin_mul_overflow((lhs), (rhs), (res)))
#else
#define ckd_add(res, lhs, rhs) (__builtin_add_overflow((lhs), (rhs), (res)) != 0)
#define ckd_sub(res, lhs, rhs) (__builtin_sub_overflow((lhs), (rhs), (res)) != 0)
#define ckd_mul(res, lhs, rhs) (__builtin_mul_overflow((lhs), (rhs), (res)) != 0)
#endif

#endif /* _SILK_STDCKDINT_H */
