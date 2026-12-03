static int side = 0;
static int pick(int c) { return c ? (side += 10, 12) : (side += 100, 99); }
int main(void) {
  int v = pick(1);
  return v + side;
}
