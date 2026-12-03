#include <limits.h>
int main(void) {
  if (CHAR_BIT != 8) return 1;
  if (INT_MAX < 32767) return 2;
  if (UCHAR_MAX != 255) return 3;
  return 16;
}
