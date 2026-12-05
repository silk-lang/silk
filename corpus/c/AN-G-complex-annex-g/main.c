#include <complex.h>
#include <math.h>

int main(void) {
  double _Complex inf_z = CMPLX(INFINITY, 0.0);
  double _Complex unit = CMPLX(1.0, 0.0);
  double _Complex prod = inf_z * unit;
  /* Annex G.5.1: (inf + 0i) * (1 + 0i) must have infinite real part (not NaN). */
  if (!isinf(creal(prod))) return 1;
  double _Complex q = CMPLX(10.0, 5.0) / CMPLX(2.0, 1.0);
  if (creal(q) != 5.0 || cimag(q) != 0.0) return 2;
  return 35;
}
