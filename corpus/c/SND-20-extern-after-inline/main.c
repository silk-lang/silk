inline int bump(int x) { return x + 6; }
extern int bump(int x);
int main(void) {
  int (*fp)(int) = bump;
  return fp(20);
}
