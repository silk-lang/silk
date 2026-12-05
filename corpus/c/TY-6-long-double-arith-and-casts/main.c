#include <float.h>
int main(void) {
  long double a = 12.5L;
  long double b = 2.0L;
  long double c = a * b + 8.0L;
  if (sizeof(long double) < sizeof(double)) return 1;
  if (LDBL_MANT_DIG < 53) return 2;
  return (int)c;
}
