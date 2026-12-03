#if defined(__STDC_VERSION__) && __STDC_VERSION__ >= 202311L
bool flag = true;
void *p = nullptr;
#else
int bool = 1;
int nullptr = 0;
#endif
