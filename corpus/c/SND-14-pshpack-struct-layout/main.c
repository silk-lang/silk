#include "pshpack1.h"
struct Packed { char c; int i; };
#include "poppack.h"
struct Natural { char c; int i; };
static_assert(sizeof(struct Packed) == 5);
static_assert(sizeof(struct Natural) == 8);
