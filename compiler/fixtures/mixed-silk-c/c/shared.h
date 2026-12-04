#ifndef MIXED_SHARED_H
#define MIXED_SHARED_H
#include <stdint.h>

#define SHARED_OFFSET 5
#define SHARED_MASK 255

struct MixedRec {
  int32_t left;
  int32_t right;
};

int32_t c_compute(int32_t x);
int32_t c_sum_rec(struct MixedRec r);
#endif
