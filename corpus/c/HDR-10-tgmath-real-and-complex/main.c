#include <tgmath.h>
int main(void) {
  float rf = fabs(-4.0f);
  double rd = sqrt(81.0);
  double _Complex z = CMPLX(3.0, 4.0);
  double mag = fabs(z); /* 5.0 */
  double c = ceil(6.2); /* 7.0 */
  return (int)(rf + rd + mag + c);
}
