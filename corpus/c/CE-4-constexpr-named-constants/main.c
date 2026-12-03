constexpr int N = 8;
struct P { int x; int y; };
constexpr struct P pt = { 3, 4 };
union U { int i; double d; };
constexpr union U u = { .i = 9 };
static_assert(N == 8 && pt.x + pt.y == 7 && u.i == 9);
