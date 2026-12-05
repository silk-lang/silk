int f(int n) {
  goto skip;
  int vla[n];
skip:
  return (int)sizeof(vla);
}
