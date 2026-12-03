int main(void) {
  int x = 10;
  {
    int x = 20;
    x += 5;
    if (x != 25) return 1;
  }
  return x + 20;
}
