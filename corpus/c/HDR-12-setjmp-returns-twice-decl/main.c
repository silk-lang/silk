typedef long silk_jmp_buf[32];
static int mock_setjmp(silk_jmp_buf env) { env[0] = 12; return (int)env[0]; }
int main(void) {
  silk_jmp_buf buf;
  return mock_setjmp(buf);
}
