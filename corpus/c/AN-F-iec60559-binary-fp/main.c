#include <math.h>

int main(void) {
  volatile double pz = 0.0;
  volatile double nz = -0.0;
  if (!(pz == nz)) return 1;
  if (!signbit(nz) || signbit(pz)) return 2;
  volatile double inf = INFINITY;
  volatile double nanv = NAN;
  if (!isinf(inf) || !isnan(nanv)) return 3;
  if (nanv == nanv || nanv < 0.0 || nanv > 0.0) return 4;
  volatile double divinf = 1.0 / pz;
  if (!isinf(divinf) || signbit(divinf)) return 5;
  volatile double divninf = 1.0 / nz;
  if (!isinf(divninf) || !signbit(divninf)) return 6;
  return 33;
}
