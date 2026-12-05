/* Silk C compiler-owned <stdarg.h> (ISO C89-C23, HDR-4). */
#ifndef _SILK_STDARG_H
#define _SILK_STDARG_H

#if defined(__STDC_VERSION__) && __STDC_VERSION__ >= 202311L
#define __STDC_VERSION_STDARG_H__ 202311L
#endif

#ifndef _VA_LIST_DEFINED
#define _VA_LIST_DEFINED
typedef __builtin_va_list va_list;
#endif

#ifndef __GNUC_VA_LIST
#define __GNUC_VA_LIST
typedef __builtin_va_list __gnuc_va_list;
#endif

#if defined(__STDC_VERSION__) && __STDC_VERSION__ >= 202311L
#define va_start(ap, ...) __builtin_c23_va_start(ap)
#else
#define va_start(ap, param) __builtin_va_start(ap, param)
#endif

#define va_arg(ap, type) __builtin_va_arg(ap, type)
#define va_end(ap) __builtin_va_end(ap)

#if defined(__STDC_VERSION__) && __STDC_VERSION__ >= 199901L
#define va_copy(dest, src) __builtin_va_copy(dest, src)
#endif

#endif /* _SILK_STDARG_H */
