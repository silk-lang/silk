/* A block parameter must not share a register with a value that the block's
   first instruction still reads: here `pf` and `gs` meet at the call to `add`. */
typedef struct { void *a, *b; } GS;
static GS gsbuf;
__attribute__((noinline)) void *xmalloc(void *c, long n) { (void)c; (void)n; return &gsbuf; }
__attribute__((noinline)) void *add(void *c, void *p, unsigned prop, int pf) { (void)c; (void)prop; *(int *)p = pf; return p; }
__attribute__((noinline)) void *mkref(void *c, int k) { (void)k; return c; }
__attribute__((noinline)) void rel(void *c, void *v) { (void)c; (void)v; }
__attribute__((noinline)) int create(void *ctx, long *p, unsigned prop, int flags) {
  int pf; void *pr; void *vr = 0; GS *gs = 0;
  if (flags & 0x1800) pf = (flags & 5) | 16;
  else { pf = flags & 7; if (p[1] == 52) { vr = mkref(ctx, 0); if (!vr) return -1; pf |= 32; } }
  if (flags & 0x1800) { gs = xmalloc(ctx, 16); if (!gs) return -1; }
  pr = add(ctx, p, prop, pf);
  if (!pr) { if (vr) rel(ctx, vr); rel(ctx, gs); return -1; }
  if (flags & 0x1800) { *(void **)(p + 2) = gs; gs->a = 0; gs->b = 0; }
  else if (p[1] == 52) *(void **)(p + 2) = vr;
  return 1;
}
int main(void) {
  long p[3] = {0, 0, 0};
  create(p, p, 1, 0x1805);
  if ((int)p[0] != 21) return 1;
  if ((void *)p[2] != (void *)&gsbuf) return 2;
  return 42;
}
