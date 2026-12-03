enum { A = 1 + 2 * 3, B = (A == 7) ? 10 : 20 };
static_assert(B == 10);
