static int g_eval = 0;
static int bump(void) { g_eval += 1; return 4; }
static int take(int n, int arr[n + bump()]) {
  return arr[0] + n;
}
int main(void) {
  int buf[8] = { 19, 0, 0, 0, 0, 0, 0, 0 };
  int r = take(4, buf);
  return r + g_eval;
}
