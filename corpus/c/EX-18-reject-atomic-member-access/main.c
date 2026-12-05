struct S { int x; };
int f(_Atomic struct S s) {
  return s.x;
}
