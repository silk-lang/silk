#include <string.h>
int main(void) {
  char mut_buf[16] = "hello silk c23";
  const char *ro_buf = "hello silk c23";
  char *p1 = strchr(mut_buf, 's');
  const char *p2 = strchr(ro_buf, 's');
  char *p3 = memchr(mut_buf, 'c', 14);
  const char *p4 = strstr(ro_buf, "silk");
  if (!p1 || !p2 || !p3 || !p4) return 1;
  return (int)(p1 - mut_buf) + (int)(p2 - ro_buf) + (int)(p3 - mut_buf) - (int)(p4 - ro_buf) + 2;
}
