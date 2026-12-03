static int g_hits = 0;
static int bump(int v) { g_hits += 1; return v; }
int main(void) {
  int a = (0 && bump(1)) ? 100 : 10;
  int b = (1 || bump(1)) ? 10 : 100;
  int c = (1 && bump(1)) ? 1 : 0;
  return a + b + (g_hits == 1 ? c : 99);
}
