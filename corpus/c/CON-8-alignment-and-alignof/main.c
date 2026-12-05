alignas(16) int overaligned = 0;
static_assert(alignof(overaligned) == 16);
static_assert(alignof(char) == 1);
