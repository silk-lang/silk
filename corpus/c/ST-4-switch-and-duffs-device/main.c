static int duff_sum(const int *src, int count) {
  int sum = 0;
  int n = (count + 3) / 4;
  switch (count % 4) {
    case 0: do { sum += *src++;
    case 3:      sum += *src++;
    case 2:      sum += *src++;
    case 1:      sum += *src++;
            } while (--n > 0);
  }
  return sum;
}
int main(void) {
  int vals[9] = { 1, 2, 3, 4, 5, 6, 7, 8, 9 };
  return duff_sum(vals, 9);
}
