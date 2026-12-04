#include <stdatomic.h>
int main(void) {
  _Atomic int x = 10;
  x += 5;      /* 15 */
  int prev = x++; /* 15, x = 16 */
  ++x;         /* 17 */
  int expected = 17;
  if (!atomic_compare_exchange_strong(&x, &expected, 30)) return 1;
  return prev + atomic_load(&x);
}
