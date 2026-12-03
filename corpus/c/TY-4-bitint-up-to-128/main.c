_BitInt(2) s2 = -1wb;
unsigned _BitInt(1) u1 = 1uwb;
_BitInt(17) s17 = 100wb;
unsigned _BitInt(128) u128 = 1uwb;
static_assert(sizeof(u1) >= 1 && sizeof(u128) == 16);
