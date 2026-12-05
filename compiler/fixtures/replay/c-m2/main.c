#include "common.h"
#include "cfg.h"

#ifndef EXTRA
#define EXTRA 0
#endif

int compute(void) {
  return BASE_SCALE * CFG_BIAS + EXTRA;
}
