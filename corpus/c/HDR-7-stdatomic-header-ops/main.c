#include <stdatomic.h>
int main(void) {
  atomic_flag fl = ATOMIC_FLAG_INIT;
  if (atomic_flag_test_and_set(&fl)) return 1;
  if (!atomic_flag_test_and_set(&fl)) return 2;
  atomic_flag_clear(&fl);
  atomic_int v;
  atomic_init(&v, 10);
  atomic_fetch_add(&v, 20);
  atomic_fetch_or(&v, 1);
  int old = atomic_exchange(&v, 38);
  atomic_thread_fence(memory_order_seq_cst);
  if (old != 31) return 3;
  return atomic_load(&v);
}
