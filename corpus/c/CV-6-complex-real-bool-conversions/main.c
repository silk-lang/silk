#include <complex.h>
int main(void) {
  double _Complex z = CMPLX(0.0, 5.0);
  double _Complex z0 = CMPLX(0.0, 0.0);
  bool b1 = (bool)z;   /* 1 because imag != 0 */
  bool b0 = (bool)z0;  /* 0 */
  double _Complex from_int = 7;
  double real_only = (double)CMPLX(14.0, 99.0); /* discards imag -> 14 */
  if (!b1 || b0) return 1;
  if (cimag(from_int) != 0.0) return 2;
  return (int)real_only + (int)creal(from_int) + (int)b1;
}
