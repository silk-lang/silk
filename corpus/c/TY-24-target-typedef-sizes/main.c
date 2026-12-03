static_assert(sizeof(sizeof(int)) >= 4);
static_assert(sizeof(u8"a"[0]) == 1);
static_assert(sizeof(u"a"[0]) == 2);
static_assert(sizeof(U"a"[0]) == 4);
