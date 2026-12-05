#include <stdatomic.h>
struct BigAtomic {
  long a;
  long b;
  long c;
  long d;
};
int main(void) {
  _Atomic struct BigAtomic slot;
  struct BigAtomic v1 = { 10, 11, 12, 14 };
  atomic_init(&slot, v1);
  struct BigAtomic got = atomic_load(&slot);
  struct BigAtomic v2 = { 1, 2, 3, 4 };
  struct BigAtomic old = atomic_exchange(&slot, v2);
  if (got.a != 10 || old.d != 14) return 1;
  struct BigAtomic cur = atomic_load(&slot);
  if (cur.a != 1 || cur.d != 4) return 2;
  return (int)(got.a + got.b + got.c + got.d);
}
