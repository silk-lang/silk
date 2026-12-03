enum Forward : unsigned short;
enum Forward : unsigned short { F_A = 1, F_B = 65535, };
enum Wide { W_BIG = 1LL << 40 };
static_assert(sizeof(enum Forward) == sizeof(unsigned short));
static_assert(W_BIG == (1LL << 40));
