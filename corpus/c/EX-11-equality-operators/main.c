int main(void) {
  int x = 7;
  int *p = &x;
  int *nullp = nullptr;
  int r = 0;
  r += (x == 7) ? 1 : 0;
  r += (x != 8) ? 2 : 0;
  r += (p != nullp) ? 4 : 0;
  r += (nullp == nullptr) ? 8 : 0;
  return r;
}
