#pragma GCC diagnostic push
#pragma GCC diagnostic ignored "-Wmacro-redefined"
#define K 1
#pragma push_macro("K")
#undef K
#define K 2
int inner = K;
#pragma pop_macro("K")
int outer = K;
#pragma GCC diagnostic pop
