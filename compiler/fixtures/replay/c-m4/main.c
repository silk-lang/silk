#include "api.h"

static int helper(int x) {
  return x + 1;
}

int caller(int x) {
  return (int)helper(x) * 2;
}

int untouched(struct M4Box box) {
  return box.a + box.b + 10;
}

int main(void) {
  struct M4Box b = { 2, 3 };
  return caller(5) + untouched(b);
}
