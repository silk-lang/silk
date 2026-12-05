#include <stddef.h>

static int touch_large_frame(int seed) {
  /* > 16 KiB local frame to exercise multi-page stack probing on macOS/Linux/Windows. */
  unsigned char buf[24576];
  for (size_t i = 0; i < sizeof(buf); i += 4096) {
    buf[i] = (unsigned char)((seed + (int)(i / 4096)) & 0xff);
  }
  buf[sizeof(buf) - 1] = (unsigned char)(seed + 10);
  int sum = 0;
  for (size_t i = 0; i < sizeof(buf); i += 4096) {
    sum += buf[i];
  }
  return sum + buf[sizeof(buf) - 1];
}

int main(int argc, char **argv) {
  if (argc < 1 || argv == nullptr || argv[0] == nullptr) return 1;
  int v = touch_large_frame(2);
  /* (2+3+4+5+6+7) + 12 = 27 + 12 = 39 */
  return v;
}
