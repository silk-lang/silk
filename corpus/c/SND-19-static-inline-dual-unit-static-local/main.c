#include "counter.h"
int main(void) {
  int a1 = inc_local(); /* 11 */
  int b1 = tu2_tick();  /* 11 (distinct static local!) */
  int a2 = inc_local(); /* 12 */
  int distinct = (fn_addr() != tu2_addr()) ? 8 : 0;
  return a1 + b1 + a2 + distinct;
}
