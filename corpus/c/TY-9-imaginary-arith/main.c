int main(void) {
  _Imaginary float f = 3.0fi;
  _Imaginary double a = 2.0i;
  _Imaginary double b = 5.0i;
  /* Product of two imaginary values is a real floating value with sign flip (Annex G.5.1). */
  double real_prod = a * b;
  double _Complex c = 1.0 + a;
  (void)f;
  (void)c;
  return real_prod < 0.0 ? 0 : 1;
}
