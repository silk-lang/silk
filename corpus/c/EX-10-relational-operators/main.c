int main(void) {
  int r = 0;
  r += (-1 < 0) ? 1 : 0;
  r += (5 > 2) ? 2 : 0;
  r += (3 <= 3) ? 4 : 0;
  r += (4 >= 4) ? 8 : 0;
  return r;
}
