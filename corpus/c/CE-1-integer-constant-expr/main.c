enum { E1 = 1 + (2 << 3) - (10 / 3), E2 = sizeof(int[4]) };
static_assert(E1 == 14 && E2 == 4 * sizeof(int));
