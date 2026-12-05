#include <stdckdint.h>
#include <limits.h>
int main(void) {
  int r = 0;
  if (ckd_add(&r, 12, 20)) return 1;
  int ov = 0;
  if (!ckd_add(&ov, INT_MAX, 1)) return 2;
  unsigned u = 0;
  if (!ckd_sub(&u, 0u, 1u)) return 3;
  int m = 0;
  if (!ckd_mul(&m, INT_MAX, 2)) return 4;
  return r;
}
