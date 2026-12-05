static_assert(_Generic(1 + 2.0, double: 1, default: 0) == 1);
static_assert(_Generic(1u + 2L, long: 1, unsigned long: 2, default: 0) != 0);
