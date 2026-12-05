struct WideBits {
  unsigned _BitInt(129) lo : 65;
  unsigned _BitInt(129) hi : 64;
};

int main(void) {
  _BitInt(256) a = ((_BitInt(256))1 << 200) + 29;
  _BitInt(256) b = ((_BitInt(256))1 << 200);
  _BitInt(256) diff = a - b;
  unsigned _BitInt(512) big = ((unsigned _BitInt(512))1 << 300) + 13;
  unsigned _BitInt(512) base = ((unsigned _BitInt(512))1 << 300);
  unsigned _BitInt(512) rem = big % base;
  struct WideBits wb = { 5uwb, 7uwb };
  static_assert(sizeof(_BitInt(256)) == 32);
  static_assert(sizeof(unsigned _BitInt(512)) == 64);
  if ((int)wb.lo + (int)wb.hi != 12) return 3;
  /* 29 + 13 = 42 */
  return (int)diff + (int)rem;
}
