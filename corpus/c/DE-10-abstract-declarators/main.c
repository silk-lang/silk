static_assert(sizeof(int (*)[4]) == sizeof(void *));
static_assert(sizeof(int (*)(int, double)) == sizeof(void *));
