int main(void) {
  int s = 0;
  for (int i = 0; i < 10; i++) {
    if (i % 2 == 0) continue;
    if (i > 7) break;
    s += i; /* 1 + 3 + 5 + 7 = 16 */
  }
  goto finish;
  s = 99;
finish:
  return s + 8;
}
