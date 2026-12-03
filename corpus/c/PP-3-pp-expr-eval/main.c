#define X 10
#if (defined(X) && (X * 2 + 1 == 21)) ? true : false
int ok = 1;
#else
int ok = 0;
#endif
