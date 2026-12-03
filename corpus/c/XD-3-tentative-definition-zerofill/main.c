int g_tent;
int g_tent;
static int s_tent;
static int s_tent;
int main(void) {
  if (g_tent != 0 || s_tent != 0) return 1;
  g_tent = 6;
  s_tent = 7;
  return g_tent + s_tent;
}
