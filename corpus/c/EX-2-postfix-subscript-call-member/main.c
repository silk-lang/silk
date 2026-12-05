struct Pair { int a; int b; };
static int sum_pair(struct Pair p) { return p.a + p.b; }
int main(void) {
  struct Pair arr[2] = { { 10, 5 }, { 8, 9 } };
  struct Pair *p = &arr[1];
  int r = sum_pair(arr[0]) + p->a + p->b;
  int x = 1;
  int post = x++;
  return r + post;
}
