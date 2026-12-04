struct FlexZero { int n; char data[0]; };
static int helper_real(int x) __asm__("_silk_ext1_alias_fn");
static int helper_real(int x) { return x + 10; }
int main(void) {
  int r = ({ int t = helper_real(5); t * 2; }); /* 30 */
  int tag = 3;
  switch (tag) {
    case 1 ... 5: r += 9; break;
    default: r = 0; break;
  }
  if (__builtin_expect(r == 39, 1)) return r;
  return 1;
}
