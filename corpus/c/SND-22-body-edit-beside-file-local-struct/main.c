struct LocalBox { int a; int b; };
static int untouched(struct LocalBox box) { return box.a; }
static int edited(struct LocalBox box) { return box.b + 1; }
int main(void) {
  struct LocalBox b = { 10, 20 };
  return untouched(b) + edited(b);
}
