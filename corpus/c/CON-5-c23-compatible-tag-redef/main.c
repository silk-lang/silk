struct Point { int x; int y; };
struct Point { int x; int y; };
static_assert(sizeof(struct Point) == 2 * sizeof(int));
