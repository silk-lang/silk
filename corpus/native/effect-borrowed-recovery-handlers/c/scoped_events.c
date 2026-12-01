#include <stdint.h>
#include "c-output.h"
static char events[32];
static unsigned count;
void silk_scoped_event(int32_t id) {
  silk_test_character('0' + id);
  if (count < sizeof(events) - 1) events[count++] = (char)('0' + id);
}
int32_t silk_scoped_verify(void) {
  silk_test_line("");
  int32_t result = silk_test_equal(events, "75842175421") ? 42 : 0;
  for (unsigned index = 0; index < sizeof(events); ++index) events[index] = 0;
  count = 0;
  return result;
}
