#include <signal.h>
#include <stdatomic.h>
static volatile sig_atomic_t g_flag = 0;
static _Atomic int g_seen = 0;
static void on_sig(int sig) {
  if (sig == SIGUSR1) {
    g_flag = 20;
    atomic_store_explicit(&g_seen, 7, memory_order_relaxed);
  }
}
int main(void) {
  if (signal(SIGUSR1, on_sig) == SIG_ERR) return 1;
  if (raise(SIGUSR1) != 0) return 2;
  return (int)g_flag + atomic_load_explicit(&g_seen, memory_order_relaxed);
}
