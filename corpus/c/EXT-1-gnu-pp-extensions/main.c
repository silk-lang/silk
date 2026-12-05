#define CALL(fmt, ...) fn(fmt, ## __VA_ARGS__)
int a = CALL(1);
int b = CALL(1, 2);
int c0 = __COUNTER__;
int c1 = __COUNTER__;
