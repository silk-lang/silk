struct S { int a; int b; };
static_assert(__builtin_offsetof(struct S, b) == sizeof(int));
