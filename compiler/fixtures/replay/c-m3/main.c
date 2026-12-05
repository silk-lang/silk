#include "types.h"
#include "stable.h"

struct Widget g_widget = { 1, 2 };
struct Other g_other = { 3L };

int widget_size(void) {
  return (int)sizeof(struct Widget);
}

int other_size(void) {
  return (int)sizeof(struct Other);
}
