static volatile int g_reg = 10;
int main(void) {
  volatile int local = 4;
  g_reg = g_reg + 5;
  local = local + g_reg;
  return local;
}
