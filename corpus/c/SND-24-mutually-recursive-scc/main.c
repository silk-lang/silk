static int scc_odd(int n);

static int scc_even(int n) {
  if (n <= 0) return 1;
  return scc_odd(n - 1) + 2;
}

static int scc_odd(int n) {
  if (n <= 0) return 0;
  return scc_even(n - 1) + 3;
}

int main(void) {
  return scc_even(6) + scc_odd(5) + 12;
}
