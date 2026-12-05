#include <string.h>

int main(void) {
  _Decimal32 d32 = 1.5df;
  _Decimal64 a = 1.0dd;
  _Decimal64 b = 1.00dd;
  _Decimal128 d128 = 2.5dl;
  static_assert(sizeof(_Decimal32) == 4);
  static_assert(sizeof(_Decimal64) == 8);
  static_assert(sizeof(_Decimal128) == 16);
  /* C23 6.2.5 / IEEE 754-2008: 1.0dd and 1.00dd compare equal but have distinct quanta. */
  if (!(a == b)) return 1;
  if (memcmp(&a, &b, sizeof(a)) == 0) return 2;
  _Decimal64 sum = (_Decimal64)d32 + a + (_Decimal64)d128;
  return (int)sum == 5 ? 0 : 3;
}
