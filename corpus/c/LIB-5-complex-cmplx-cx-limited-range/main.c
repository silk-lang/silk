#include <complex.h>
#include <math.h>
static double _Complex mul_fast(double _Complex a, double _Complex b) {
#pragma STDC CX_LIMITED_RANGE ON
  return a * b;
}
int main(void) {
  double _Complex z = CMPLX(2.0, 3.0);
  double _Complex w = CMPLX(4.0, -1.0);
  double _Complex p = mul_fast(z, w); /* (8+3) + (-2+12)i = 11 + 10i */
  /* Annex G: finite / inf == 0 + 0i */
  double _Complex q = CMPLX(1.0, 2.0) / CMPLX(INFINITY, 0.0);
  if (creal(q) != 0.0 || cimag(q) != 0.0) return 1;
  return (int)(creal(p) + cimag(p)) + 13;
}
