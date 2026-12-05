static inline int inc_local(void) {
  static int c = 10;
  c += 1;
  return c;
}
static inline void *fn_addr(void) { return (void *)&inc_local; }
int tu2_tick(void);
void *tu2_addr(void);
