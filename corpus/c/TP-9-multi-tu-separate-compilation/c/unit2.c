#include "shared.h"
static int local_bias(void) { return 3; }
int tu2_global = 7;
int tu2_compute(int x) { return x * 2 + local_bias(); }
