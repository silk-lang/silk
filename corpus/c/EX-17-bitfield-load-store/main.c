struct BF {
  signed int s : 5;
  unsigned int u : 6;
};
int main(void) {
  struct BF b = { -3, 23u };
  b.s -= 2; /* -5 */
  b.u += 2u; /* 25 */
  return b.s + (int)b.u;
}
