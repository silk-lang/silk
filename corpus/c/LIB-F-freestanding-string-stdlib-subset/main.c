#include <stddef.h>
#include <stdint.h>
int main(void) {
  unsigned char a[8] = { 1, 2, 3, 4, 5, 6, 7, 8 };
  unsigned char b[8] = { 0 };
  __builtin_memcpy(b, a, 8);
  if (__builtin_memcmp(a, b, 8) != 0) return 1;
  __builtin_memset(b, 5, 6);
  int s = 0;
  for (int i = 0; i < 6; i++) s += (int)b[i];
  return s;
}
