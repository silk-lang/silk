#pragma once

#define MYLIB_BIAS 7
typedef struct Vec2 {
  int x;
  int y;
}
Vec2;

int vec2_dot(Vec2 a, Vec2 b);
int call_silk_hook(int x);
