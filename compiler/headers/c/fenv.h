/* Silk C compiler-side <fenv.h> overlay and freestanding fallback (ISO C99-C23, HDR-11). */
#ifndef _SILK_FENV_H
#define _SILK_FENV_H

#if defined(__has_include_next)
#if __has_include_next(<fenv.h>)
#if defined(__clang__)
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wgnu-include-next"
#endif
#include_next <fenv.h>
#if defined(__clang__)
#pragma clang diagnostic pop
#endif
#define _SILK_FENV_HOSTED_NEXT 1
#endif
#endif

#if defined(__STDC_VERSION__) && __STDC_VERSION__ >= 202311L
#ifndef __STDC_VERSION_FENV_H__
#define __STDC_VERSION_FENV_H__ 202311L
#endif
#endif

#ifndef _SILK_FENV_HOSTED_NEXT

/* Freestanding floating-point environment definitions (no host libc present). */
typedef unsigned int fexcept_t;
typedef struct __silk_fenv_s {
  unsigned int __rounding_mode;
  unsigned int __except_flags;
} fenv_t;

#define FE_INVALID    0x01
#define FE_DIVBYZERO  0x04
#define FE_OVERFLOW   0x08
#define FE_UNDERFLOW  0x10
#define FE_INEXACT    0x20
#define FE_ALL_EXCEPT (FE_INVALID | FE_DIVBYZERO | FE_OVERFLOW | FE_UNDERFLOW | FE_INEXACT)

#define FE_TONEAREST  0x00
#define FE_DOWNWARD   0x01
#define FE_UPWARD     0x02
#define FE_TOWARDZERO 0x03

extern const fenv_t __silk_fe_dfl_env;
#define FE_DFL_ENV (&__silk_fe_dfl_env)

int feclearexcept(int excepts);
int fegetexceptflag(fexcept_t *flagp, int excepts);
int feraiseexcept(int excepts);
int fesetexceptflag(const fexcept_t *flagp, int excepts);
int fetestexcept(int excepts);
int fegetround(void);
int fesetround(int round);
int fegetenv(fenv_t *envp);
int feholdexcept(fenv_t *envp);
int fesetenv(const fenv_t *envp);
int feupdateenv(const fenv_t *envp);

#if defined(__STDC_VERSION__) && __STDC_VERSION__ >= 202311L
int fesetexcept(int excepts);
int fetestexceptflag(const fexcept_t *flagp, int excepts);
#endif

#endif /* !_SILK_FENV_HOSTED_NEXT */

/* C23 femode_t / FE_DFL_MODE fallback when host header does not yet supply it. */
#if defined(__STDC_VERSION__) && __STDC_VERSION__ >= 202311L
#ifndef FE_DFL_MODE
typedef unsigned int femode_t;
extern const femode_t __silk_fe_dfl_mode;
#define FE_DFL_MODE (&__silk_fe_dfl_mode)
int fegetmode(femode_t *modep);
int fesetmode(const femode_t *modep);
#endif
#endif

#endif /* _SILK_FENV_H */
