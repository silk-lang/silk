#include <fenv.h>
#include <math.h>
int main(void) {
  int score = 0;
  if (isfinite(1.5)) score += 1;
  if (isinf(INFINITY)) score += 2;
  if (isnan(NAN)) score += 4;
  if (signbit(-1.0)) score += 8;
  if (isunordered(NAN, 1.0) && isgreater(3.0, 2.0)) score += 6;
  fenv_t env;
  if (fegetenv(&env) != 0) return 1;
  return score;
}
