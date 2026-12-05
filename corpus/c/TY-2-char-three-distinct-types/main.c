static_assert(_Generic((char)0, char: 1, signed char: 2, unsigned char: 3) == 1);
static_assert(_Generic((signed char)0, char: 1, signed char: 2, unsigned char: 3) == 2);
static_assert(_Generic((unsigned char)0, char: 1, signed char: 2, unsigned char: 3) == 3);
