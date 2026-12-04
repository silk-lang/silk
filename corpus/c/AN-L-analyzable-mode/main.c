#include <stdint.h>

int safe_add(int a, int b) {
  return a + b;
}

int main(void) {
#ifdef __STDC_ANALYZABLE__
  static_assert(__STDC_ANALYZABLE__ == 1);
#endif
  return safe_add(10, 20) == 30 ? 0 : 1;
}
