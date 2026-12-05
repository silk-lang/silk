#define __STDC_WANT_LIB_EXT1__ 1
#include <stddef.h>
#include <stdint.h>
#include <string.h>

int main(void) {
  char dst[8] = {0};
  const char src[] = "ok";
  memcpy(dst, src, sizeof(src));
  return dst[0] == 'o' && dst[1] == 'k' ? 0 : 1;
}
