static auto x = 42;
static auto y = 3.5;
static_assert(_Generic(x, int: 1, default: 0) == 1);
static_assert(_Generic(y, double: 1, default: 0) == 1);
