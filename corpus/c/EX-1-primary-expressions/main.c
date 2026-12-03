int main(void) {
  int x = 7;
  int y = (x + 3) * 2;
  const char *s = "hello";
  return y + (int)(s[1] - 'a') + 1;
}
