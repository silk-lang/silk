#include <fenv.h>

#pragma STDC FP_CONTRACT OFF
#pragma STDC FENV_ACCESS ON

static double mul_add_uncontracted(double a, double b, double c) {
  return a * b + c;
}

int main(void) {
  int saved = fegetround();
  if (fesetround(FE_TOWARDZERO) != 0) return 1;
  volatile double x = 1.0;
  volatile double y = 3.0;
  double q1 = x / y;
  if (fesetround(FE_UPWARD) != 0) return 2;
  double q2 = x / y;
  fesetround(saved);
  if (!(q1 < q2)) return 3;
  volatile double p = 1.0 + 0x1p-52;
  volatile double m = -1.0;
  double r = mul_add_uncontracted(p, p, m);
  return r > 0.0 ? 21 : 4;
}
