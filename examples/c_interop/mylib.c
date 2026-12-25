#include "mylib.h"
// Implemented in Silk via `pub unsafe export fn silk_double(x: i32) -> i32`.
extern int silk_double(int x);

int vec2_dot(Vec2 a, Vec2 b) {
  return a.x * b.x + a.y * b.y;
}

int call_silk_hook(int x) {
  return silk_double(x) + MYLIB_BIAS;
}
