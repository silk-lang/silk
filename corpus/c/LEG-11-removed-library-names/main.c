#include <stdio.h>
#if __STDC_VERSION__ >= 201112L
#include <stdatomic.h>
#endif

int main(void) {
#if __STDC_VERSION__ < 201112L
  /* C99: gets still declared; nothing called at runtime. */
  char *(*fn)(char *) = gets;
  (void)fn;
#elif __STDC_VERSION__ < 202311L
  /* C11/C17: ATOMIC_VAR_INIT still available. */
  _Atomic int x = ATOMIC_VAR_INIT(7);
  (void)x;
#else
  /* C23: direct initialization replaces ATOMIC_VAR_INIT; gets removed. */
  _Atomic int x = 7;
  (void)x;
#endif
  return 0;
}
