#include <stdbool.h>
#include <stdalign.h>
#include <stdnoreturn.h>
#include <iso646.h>
int main(void) {
  bool ok = true and not false;
  return ok ? 10 : 1;
}
