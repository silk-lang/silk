alignas(0) alignas(8) alignas(16) int a = 0;
alignas(double) char buf[8];
static_assert(alignof(a) == 16 && alignof(buf) == alignof(double));
