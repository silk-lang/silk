#include <float.h>
int main(void) {
  if (FLT_RADIX != 2) return 1;
  if (DBL_MANT_DIG < 53) return 2;
  return 16;
}
