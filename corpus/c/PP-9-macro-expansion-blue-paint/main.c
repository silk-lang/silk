#define SELF (1 + SELF)
#define A B
#define B A
#define ID(x) x
int r = SELF + ID(A);
