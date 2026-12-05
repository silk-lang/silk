#include <setjmp.h>
static jmp_buf g_jb;
static void jump_back(int val) {
  longjmp(g_jb, val);
}
int main(void) {
  int unmodified = 20;
  volatile int updated = 5;
  int jumped = setjmp(g_jb);
  if (jumped == 0) {
    updated = 15;
    jump_back(7);
  }
  return unmodified + updated + jumped;
}
