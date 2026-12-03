inline int dbl(int x) { return x * 2; }
extern int dbl(int x);
int main(void) {
  int (*fp)(int) = dbl;
  return fp(8) + 1;
}
