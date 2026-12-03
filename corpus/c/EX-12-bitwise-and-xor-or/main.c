int main(void) {
  unsigned a = 0x3Au;
  unsigned b = 0x1Fu;
  unsigned x = (a & b);       /* 0x1A = 26 */
  unsigned y = (0x0Cu ^ 0x0Fu); /* 3 */
  unsigned z = (0x02u | 0x04u); /* 6 */
  return (int)(x + y - z + 4);
}
