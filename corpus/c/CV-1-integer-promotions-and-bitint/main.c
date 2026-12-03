short s = 1;
_BitInt(5) b = 1wb;
static_assert(_Generic(+s, int: 1, default: 0) == 1);
static_assert(_Generic(+b, _BitInt(5): 1, default: 0) == 1);
