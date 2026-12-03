#include <stddef.h>
struct S { char a; int b; long c; };
int main(void) {
  size_t off = offsetof(struct S, c);
  ptrdiff_t d = (ptrdiff_t)off;
  nullptr_t np = nullptr;
  (void)np;
  return (int)d + 8;
}
