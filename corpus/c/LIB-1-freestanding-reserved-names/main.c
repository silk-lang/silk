#include <stddef.h>
/* Under -ffreestanding, non-freestanding names like strlen/puts may be defined by user code */
static int my_sum(const unsigned char *p, size_t n) {
  int s = 0;
  for (size_t i = 0; i < n; i++) s += (int)p[i];
  return s;
}
int main(void) {
  unsigned char buf[4] = { 4, 6, 8, 6 };
  return my_sum(buf, 4);
}
