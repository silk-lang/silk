int main(void) {
  _Imaginary float f = (_Imaginary float)3.0f;
  _Imaginary double a = (_Imaginary double)2.0;
  _Imaginary double b = (_Imaginary double)5.0;
  /* Product of two imaginary values is a real floating value with sign flip. */
  double real_prod = a * b;
  double _Complex c = 1.0 + a;
  (void)f;
  (void)c;
  return real_prod < 0.0 ? 0 : 1;
}
