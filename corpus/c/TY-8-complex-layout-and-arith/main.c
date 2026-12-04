#include <complex.h>
int main(void) {
  double _Complex z = CMPLX(3.0, 4.0);
  double _Complex w = CMPLX(1.0, 2.0);
  double _Complex p = z * w; /* (3-8) + (6+4)i = -5 + 10i */
  double _Complex s = z + w; /* 4 + 6i */
  double parts[2];
  if (sizeof(double _Complex) != 2 * sizeof(double)) return 1;
  parts[0] = creal(p);
  parts[1] = cimag(p);
  /* -5 + 10 + 4 + 6 + 14 = 29 */
  return (int)(parts[0] + parts[1] + creal(s) + cimag(s)) + 14;
}
