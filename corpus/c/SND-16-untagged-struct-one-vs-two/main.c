struct { int a; } x, y;
struct { int a; } u;
struct { int a; } v;
static_assert(_Generic(&x, typeof(&y): 1, default: 0) == 1);
static_assert(_Generic(&u, typeof(&v): 1, default: 0) == 0);
