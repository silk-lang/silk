#include <assert.h>
#include <complex.h>
#include <ctype.h>
#include <errno.h>
#include <fenv.h>
#include <inttypes.h>
#include <locale.h>
#include <math.h>
#include <setjmp.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <wchar.h>
#include <wctype.h>
int main(void) {
  char buf[32];
  int n = snprintf(buf, sizeof(buf), "%" PRId32, (int32_t)35);
  if (n != 2 || !isdigit((unsigned char)buf[0])) return 1;
  return atoi(buf);
}
