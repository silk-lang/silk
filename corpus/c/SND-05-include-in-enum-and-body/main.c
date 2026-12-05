enum Codes {
#include "items.inc"
};
int sum(void) {
  int s = 0;
#include "body.inc"
  return s;
}
