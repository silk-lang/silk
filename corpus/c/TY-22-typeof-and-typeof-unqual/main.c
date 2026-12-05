const int ci = 5;
typeof(ci) c2 = 6;
typeof_unqual(ci) m = 7;
static_assert(_Generic(&c2, const int *: 1, default: 0) == 1);
static_assert(_Generic(&m, int *: 1, default: 0) == 1);
