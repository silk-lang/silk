#include <stdarg.h>
static int sum_n(int n, ...) {
  va_list ap;
  va_list cp;
  va_start(ap, n);
  va_copy(cp, ap);
  int total = 0;
  for (int i = 0; i < n; i++) total += va_arg(ap, int);
  int first = va_arg(cp, int);
  va_end(cp);
  va_end(ap);
  return total + first;
}
int main(void) {
  return sum_n(4, 5, 6, 7, 7);
}
