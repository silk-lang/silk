#define LOG(fmt, ...) f(fmt __VA_OPT__(,) __VA_ARGS__)
int a = LOG(1);
int b = LOG(1, 2, 3);
