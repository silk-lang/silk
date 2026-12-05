int main(void) {
  int a = 7 * 6;    /* 42 */
  int b = -25 / 4;  /* -6 */
  int c = -25 % 4;  /* -1 */
  int d = 25 / 6;   /* 4 */
  unsigned u = 100u % 11u; /* 1 */
  return a + b + c - d + (int)u - 1;
}
