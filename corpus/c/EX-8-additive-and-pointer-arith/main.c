int main(void) {
  int arr[5] = { 2, 4, 6, 8, 10 };
  int *p = arr + 1;
  int *q = arr + 4;
  long diff = (long)(q - p); /* 3 */
  return *p + *q + (int)diff + *(q - 2) + 1;
}
