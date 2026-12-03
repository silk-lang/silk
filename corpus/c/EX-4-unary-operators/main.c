int main(void) {
  int a = 5;
  int *p = &a;
  int b = ++(*p); /* 6 */
  int c = -(-b);  /* 6 */
  int d = (~0 == -1) ? 4 : 0;
  int e = (!0) + (!5) + (+1);
  return b + c + d + e;
}
