static int g_stat = 10;
static _Thread_local int g_tls = 5;
static int step(int x) {
  static int acc = 1;
  int auto_v = x + acc;
  acc += 2;
  return auto_v;
}
int main(void) {
  int a = step(3);   /* 4, acc=3 */
  int b = step(4);   /* 7, acc=5 */
  int c = step(5);   /* 10, acc=7 */
  g_tls += 0;
  return a + b + c + g_stat + g_tls;
}
