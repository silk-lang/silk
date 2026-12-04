#include <limits.h>
#include <stdalign.h>
#include <stdint.h>

static_assert(CHAR_BIT == 8);
static_assert(sizeof(short) == 2);
static_assert(sizeof(int) == 4);
static_assert(sizeof(long long) == 8);

int main(void) {
  /* J.3.5: signed right shift is arithmetic (sign-extending) on x86-64/aarch64 targets. */
  volatile int neg = -8;
  if ((neg >> 1) != -4) return 1;
  /* J.3.5: two's complement representation. */
  if (((-1) & 1) != 1) return 2;
  /* J.3.13: little-endian byte order on supported targets. */
  uint32_t word = 0x04030201u;
  const unsigned char *bytes = (const unsigned char *)&word;
  if (bytes[0] != 1 || bytes[3] != 4) return 3;
  return 41;
}
