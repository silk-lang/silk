static int vla_size(int n) {
  int arr[n];
  arr[0] = n;
  return (int)sizeof(arr) + arr[0];
}
int main(void) {
  int a = vla_size(8); /* 32 + 8 = 40 */
  int b = (int)alignof(int); /* 4 */
  return a + b;
}
