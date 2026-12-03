static int g_val = 19;
int main(void) {
  extern int g_val;
  return g_val;
}
