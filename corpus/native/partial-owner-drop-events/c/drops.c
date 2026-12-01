#include <stdint.h>
#include "c-output.h"
static char events[32];
static unsigned count;
void silk_record_drop(int32_t value) {
  if (count < sizeof(events) - 1) events[count++] = (char)('0' + value);
}
// Prints the recorded events as one line and clears the record, so the next scenario's events start
// a new line.
int32_t silk_verify_drops(void) {
  silk_test_line(events);
  for (unsigned index = 0; index < sizeof(events); ++index) events[index] = 0;
  count = 0;
  return 42;
}
