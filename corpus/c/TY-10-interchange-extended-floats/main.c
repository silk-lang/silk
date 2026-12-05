static_assert(sizeof(_Float16) == 2);
static_assert(sizeof(_Float32) == 4);
static_assert(sizeof(_Float64) == 8);
static_assert(sizeof(_Float128) == 16);

int main(void) {
  _Float16 h = 1.5f16;
  _Float32 s = 2.5f32;
  _Float64 d = 3.0f64;
  _Float128 q = 4.0f128;
  _Float32x sx = 1.0f32x;
  _Float64x dx = 2.0f64x;
  _Float64 total = (_Float64)h + (_Float64)s + d + (_Float64)sx + (_Float64)dx;
  return ((int)total == 10 && (int)q == 4) ? 0 : 1;
}
