#define __STDC_WANT_IEC_60559_EXT__ 1
#define __STDC_WANT_IEC_60559_TYPES_EXT__ 1
#include <stddef.h>
#include <stdint.h>
#include <limits.h>
#include <float.h>
#include <stdarg.h>
#include <stdckdint.h>
int main(void) {
  int ok = 0;
#if __STDC_VERSION__ >= 202311L
  ok += 7;
#endif
#ifdef __STDC_VERSION_STDCKDINT_H__
  if (__STDC_VERSION_STDCKDINT_H__ >= 202311L) ok += 7;
#endif
  return ok;
}
