int main(void) {
  int x = 1;
  int y = (x += 4, x *= 3, x + 2);
  return y;
}
