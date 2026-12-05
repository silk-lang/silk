enum Kind {
#include "kinds.inc"
  KIND_COUNT
};
static_assert(KIND_A == 0 && KIND_B == 1 && KIND_COUNT == 2);
