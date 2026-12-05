#include "shared.h"
#include "pick.h"

static int32_t helper_step(int32_t v) {
  return v + 2;
}

int32_t c_compute(int32_t x) {
  int32_t base = x * FUZZ_SCALE + FUZZ_BIAS;
  return (base + SHARED_OFFSET + PICK_VALUE + helper_step(4)) & SHARED_MASK;
}
