const volatile int x = 1;
const const int dup_ok = 2;
int *restrict rp = nullptr;
typedef int Arr[3];
static_assert(_Generic((const Arr *)0, const int (*)[3]: 1, default: 0) == 1);
