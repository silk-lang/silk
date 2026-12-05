struct S { int S; };
int S = 42;
static_assert(sizeof(struct S) == sizeof(int));
