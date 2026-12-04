#undef NDEBUG
#include <assert.h>
static_assert(sizeof(int) >= 4);
static int g_side = 0;
static int bump(void) { g_side += 10; return 1; }
int main(void) {
  assert(bump() == 1);
  int a = g_side; /* 10 */
#define NDEBUG
#include <assert.h>
  assert(bump() == 0); /* disabled by NDEBUG re-inclusion! */
  return a + (g_side == 10 ? 8 : 0);
}
