long unsigned int long a = 1ULL;
signed short int b = -1;
unsigned int c = 2U;
static_assert(sizeof(a) >= 8 && sizeof(b) >= 2 && sizeof(c) >= 2);
