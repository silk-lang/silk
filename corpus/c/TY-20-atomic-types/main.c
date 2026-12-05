_Atomic(int) a1 = 0;
_Atomic int a2 = 0;
struct S { int x; int y; };
_Atomic(struct S) as;
static_assert(sizeof(a1) >= sizeof(int));
