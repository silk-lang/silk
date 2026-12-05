struct SplitBF {
  unsigned a : 5;
  unsigned : 0;
  unsigned b : 6;
};
int main(void) {
  struct SplitBF s = { 7u, 16u };
  if (sizeof(struct SplitBF) < 8) return 1;
  return (int)(s.a + s.b);
}
