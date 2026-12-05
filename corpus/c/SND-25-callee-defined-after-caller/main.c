static int later_callee(int x);

int earlier_caller(int x) {
  return later_callee(x) * 3;
}

static int later_callee(int x) {
  return x + 10;
}

int main(void) {
  return earlier_caller(4);
}
