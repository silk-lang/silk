#include "shared.h"
static int local_bias(void) { return 5; }
int main(void) { return tu2_compute(20) + tu2_global + local_bias(); }
