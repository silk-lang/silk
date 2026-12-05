/* Silk C compiler-owned <stdbool.h> (ISO C99-C23, HDR-6). */
#ifndef _SILK_STDBOOL_H
#define _SILK_STDBOOL_H

#define __bool_true_false_are_defined 1

#if !defined(__STDC_VERSION__) || __STDC_VERSION__ < 202311L
#define bool _Bool
#define true 1
#define false 0
#endif

#endif /* _SILK_STDBOOL_H */
