#include "dir_a/sub.h"
int a = SUB_VAL;
#undef SUB_VAL
#include "dir_b/sub.h"
int b = SUB_VAL;
