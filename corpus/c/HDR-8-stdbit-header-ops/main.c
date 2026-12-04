#include <stdbit.h>
int main(void) {
  unsigned int x = 0x00100040u; /* bits 6 and 20 */
  unsigned int lz = stdc_leading_zeros(x);  /* 11 */
  unsigned int tz = stdc_trailing_zeros(x); /* 6 */
  unsigned int pop = stdc_count_ones(x);    /* 2 */
  unsigned int bw = stdc_bit_width(16u);    /* 5 */
  unsigned int bf = stdc_bit_floor(13u);    /* 8 */
  unsigned int bc = stdc_bit_ceil(5u);      /* 8 -> /2 = 4 */
  if (!stdc_has_single_bit(16u) || stdc_has_single_bit(x)) return 1;
  if (__STDC_ENDIAN_NATIVE__ != __STDC_ENDIAN_LITTLE__ && __STDC_ENDIAN_NATIVE__ != __STDC_ENDIAN_BIG__) return 2;
  return (int)(lz + tz + pop + bw + bf + (bc / 2u));
}
