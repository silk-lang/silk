struct Bits {
  bool flag : 1;
  unsigned a : 3;
  int : 0;
  signed int b : 5;
  unsigned _BitInt(7) c : 7;
};
static_assert(sizeof(struct Bits) >= 4);
