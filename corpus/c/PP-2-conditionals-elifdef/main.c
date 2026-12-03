#define B 1
#ifdef A
int r = 1;
#elifdef B
int r = 2;
#elifndef C
int r = 3;
#else
int r = 4;
#endif
