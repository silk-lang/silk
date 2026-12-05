struct S { int a; int b[2]; };
struct S s = { .b[1] = 9, .a = 3, .b[0] = 4 };
