#include "shared.h"
#include "pick.h"

int32_t c_sum_rec(struct MixedRec r) {
  int32_t acc = r.left + r.right;
  return acc + FUZZ_BIAS + SHARED_OFFSET + PICK_VALUE;
}
