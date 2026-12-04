#include <limits.h>
#include <float.h>
int main(void) {
  if (CHAR_BIT != 8) return 1;
  if (INT_MAX < 32767 || LONG_MAX < 2147483647L) return 2;
  if (FLT_RADIX != 2 || FLT_MANT_DIG < 24 || DBL_MANT_DIG < 53) return 3;
  if (LDBL_MANT_DIG < DBL_MANT_DIG) return 4;
  return 16;
}
