int main(void) {
  double x = 3.5;
  double y = 4.0;
  float f = 2.5f;
  double z = x * y + (double)f * 2.0 + 9.0; /* 14 + 5 + 9 = 28 */
  return (z == 28.0) ? (int)z : 1;
}
