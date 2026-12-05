int f(int n) {
  static int a[n];
  return (int)sizeof(a);
}
