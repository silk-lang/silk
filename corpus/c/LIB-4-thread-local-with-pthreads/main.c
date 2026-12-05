#include <pthread.h>
#include <stdint.h>
static thread_local int tls_val = 10;
static void *worker(void *arg) {
  int add = *(int *)arg;
  tls_val += add; /* 10 + 21 = 31 in worker thread, does not touch main's tls_val */
  return (void *)(intptr_t)tls_val;
}
int main(void) {
  pthread_t th;
  int arg = 21;
  if (pthread_create(&th, nullptr, worker, &arg) != 0) return 1;
  void *ret = nullptr;
  if (pthread_join(th, &ret) != 0) return 2;
  int worker_res = (int)(intptr_t)ret;
  return worker_res + tls_val; /* 31 + 10 = 41 */
}
