#include <stdint.h>
int main(void) {
  int32_t a = INT32_C(10);
  uint64_t b = UINT64_C(15);
  if (sizeof(int64_t) != 8 || sizeof(uint16_t) != 2) return 1;
  return (int)(a + (int32_t)b);
}
