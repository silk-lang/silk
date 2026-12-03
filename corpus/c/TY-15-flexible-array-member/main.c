struct Flex { int len; unsigned char data[]; };
static_assert(sizeof(struct Flex) >= sizeof(int));
