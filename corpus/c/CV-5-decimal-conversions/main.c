int main(void) {
  int i = -42;
  _Decimal32 d32 = (_Decimal32)i;
  _Decimal64 d64 = d32;
  _Decimal128 d128 = d64;
  double bin = (double)d64;
  _Decimal64 back = (_Decimal64)bin;
  int out = (int)back;
  return (out == -42 && d128 == -42.0dl) ? 0 : 1;
}
