#include "defs.h"

static int inlined_callee(int x) {
  return x * OPT_SCALE + OPT_BIAS;
}

int enum_caller(int x) {
  return inlined_callee(x) + 2;
}

static int scc_odd(int n);

static int scc_even(int n) {
  if (n <= 0) return 1;
  return scc_odd(n - 1) + 2;
}

static int scc_odd(int n) {
  if (n <= 0) return 0;
  return scc_even(n - 1) + 3;
}

static int after_callee(int x);

int after_caller(int x) {
  return after_callee(x) * 2;
}

static int after_callee(int x) {
  return x + 7;
}

int untouched_leaf(int x) {
  return x * 5 + 1;
}

int main(void) {
  return enum_caller(4) + scc_even(4) + after_caller(5) + untouched_leaf(2);
}
