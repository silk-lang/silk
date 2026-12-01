#include <stdint.h>
#include "c-output.h"
static char events[16];
static unsigned count;
void silk_recovery_event(int32_t id) {
  silk_test_character('0' + id);
  if (count < sizeof(events) - 1) events[count++] = (char)('0' + id);
}
// Ends the line, compares the record, and clears it, so the next program that records events in this
// process starts from an empty record.
int32_t silk_recovery_verify(void) {
  silk_test_line("");
  int32_t result = silk_test_equal(events, "7231") ? 42 : 0;
  for (unsigned index = 0; index < sizeof(events); ++index) events[index] = 0;
  count = 0;
  return result;
}
