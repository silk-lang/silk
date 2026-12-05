static_assert(1 == 1);
static_assert(2 + 2 == 4, "math works");
struct S { int a; static_assert(sizeof(int) >= 2); };
