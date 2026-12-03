const int x = 1;
int arr[4];
static_assert(_Generic(x, int: 1, default: 0) == 1);
static_assert(_Generic(arr, int *: 1, default: 0) == 1);
static_assert(sizeof(arr) == 4 * sizeof(int));
