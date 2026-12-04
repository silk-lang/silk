#include <float.h>

int main(void) {
  _Float32 f32 = 1.0f32;
  _Float64 f64 = 2.0f64;
  int tag32 = _Generic(f32, _Float32: 1, _Float64: 2, default: 0);
  int tag64 = _Generic(f32 + f64, _Float32: 1, _Float64: 2, default: 0);
  return (tag32 == 1 && tag64 == 2) ? 0 : 1;
}
