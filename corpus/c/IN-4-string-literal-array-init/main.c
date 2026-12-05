char exact[3] = "abc";
unsigned char u8a[] = u8"hi";
static_assert(sizeof(exact) == 3 && sizeof(u8a) == 3);
