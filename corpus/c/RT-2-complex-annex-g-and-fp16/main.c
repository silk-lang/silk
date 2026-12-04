#include <complex.h>
#include <math.h>
int main(void) {
  /* Annex G: (inf + NaN*i) * (2 + 0i) must produce an infinity (not NaN+NaNi)! */
  double _Complex inf_z = CMPLX(INFINITY, NAN) * CMPLX(2.0, 0.0);
  if (!isinf(creal(inf_z)) && !isinf(cimag(inf_z))) return 1;
  /* Complex division by large magnitude without overflow */
  double _Complex big = CMPLX(1e200, 1e200) / CMPLX(1e200, 0.0);
  if (creal(big) != 1.0 || cimag(big) != 1.0) return 2;
  return 28;
}
