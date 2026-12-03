int main(void) {
  int s = 0;
  for (int i = 1; i <= 5; i++) s += i; /* 15 */
  int j = 5;
  while (j > 0) { s += j; j--; }       /* +15 = 30 */
  int k = 4;
  do { s += k; k--; } while (k > 0);   /* +10 = 40 */
  return s;
}
