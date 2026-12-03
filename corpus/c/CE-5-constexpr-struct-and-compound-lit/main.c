struct S { int a; int b; };
constexpr struct S s1 = { .a = 1, .b = 2 };
constexpr struct S s2 = s1;
static_assert(s2.a == 1 && s2.b == 2);
