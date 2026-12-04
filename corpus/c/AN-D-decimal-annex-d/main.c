#include <fenv.h>
#include <float.h>

#pragma STDC FENV_DEC_ROUND FE_DEC_TONEAREST

int main(void) {
#ifdef __STDC_IEC_60559_DFP__
  static_assert(__STDC_IEC_60559_DFP__ >= 202311L);
#endif
  _Decimal64 a = 12.50dd;
  _Decimal64 b = 0.25dd;
  _Decimal64 c = a + b;
  return c == 12.75dd ? 0 : 1;
}
