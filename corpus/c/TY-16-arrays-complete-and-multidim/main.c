extern int a[];
int a[3] = {1, 2, 3};
int m[2][3] = {{1, 2, 3}, {4, 5, 6}};
static_assert(sizeof(a) == 3 * sizeof(int) && sizeof(m) == 6 * sizeof(int));
