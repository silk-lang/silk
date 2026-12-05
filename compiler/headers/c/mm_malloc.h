/* Silk C compiler-owned <mm_malloc.h> compatibility header for MinGW/hosted toolchains. */
#ifndef _SILK_MM_MALLOC_H
#define _SILK_MM_MALLOC_H

#include <stdlib.h>

static __inline__ void *_mm_malloc(size_t __size, size_t __align) {
  (void)__align;
  return malloc(__size);
}

static __inline__ void _mm_free(void *__ptr) {
  free(__ptr);
}

#endif /* _SILK_MM_MALLOC_H */
