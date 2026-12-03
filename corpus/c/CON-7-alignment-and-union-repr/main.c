union Word {
  unsigned int u;
  unsigned char b[4];
};
struct Aligned {
  alignas(16) int x;
  int y;
};
int main(void) {
  union Word w;
  w.u = 0x04030201u;
  int sum = (int)w.b[0] + (int)w.b[1] + (int)w.b[2] + (int)w.b[3]; /* 10 */
  struct Aligned a = { 18, 16 };
  if (alignof(struct Aligned) != 16) return 1;
  return sum + a.x + a.y;
}
