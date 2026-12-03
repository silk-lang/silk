int x = 10;
int f(int x, int a[sizeof(x)]);
static_assert(sizeof(x) == sizeof(int));
