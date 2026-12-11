#include "mylib.h"
// Implemented in Vel via `pub export fn vel_double(x: i32) -> i32`.
extern int vel_double(int x);

int vec2_dot(Vec2 a, Vec2 b) {
  return a.x * b.x + a.y * b.y;
}

int call_vel_hook(int x) {
  return vel_double(x) + MYLIB_BIAS;
}
