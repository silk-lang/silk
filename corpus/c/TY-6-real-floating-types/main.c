float f = 1.5f;
double d = 2.5;
long double ld = 3.5L;
static_assert(sizeof(float) == 4 && sizeof(double) == 8 && sizeof(long double) >= 8);
