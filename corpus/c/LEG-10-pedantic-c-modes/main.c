#if defined(__STDC_VERSION__) && __STDC_VERSION__ >= 202311L
int mode = 23;
#elif defined(__STDC_VERSION__) && __STDC_VERSION__ >= 201710L
int mode = 17;
#elif defined(__STDC_VERSION__) && __STDC_VERSION__ >= 199901L
int mode = 99;
#else
int mode = 90;
#endif
