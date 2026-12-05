int main(void) {
  unsigned u = 1u << 4; /* 16 */
  unsigned r = u >> 2;  /* 4 */
  int s = -16;
  int sr = s >> 2;      /* -4 on two's complement */
  return (int)(u + r) + (sr < 0 ? 6 : 0);
}
