static int add(int a, int b) { return a + b; }
static int mul(int a, int b) { return a * b; }
int main(void) {
  int (*ops[2])(int, int) = { add, mul };
  return ops[0](10, 4) + ops[1](4, 5);
}
