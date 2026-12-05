#include <stdio.h>
#include <string.h>
static int len_nonnull(const char * _Nonnull s) {
  return (int)strlen(s);
}
int main(void) {
  char buf[32];
  int n = snprintf(buf, sizeof(buf), "silk-c23-%d", 42);
  return n + len_nonnull(buf) - 1; /* 11 + 11 + 1? len("silk-c23-42")=11 -> 11+11-1=21? */
}
