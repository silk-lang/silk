struct S;
struct S *forward_ptr = nullptr;
struct S { int x; int y; };
static_assert(sizeof(struct S) == 2 * sizeof(int));
