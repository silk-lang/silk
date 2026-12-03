static int g_idx_evals = 0;
static int next_idx(void) { g_idx_evals += 1; return 1; }
int main(void) {
  int a[2] = { 10, 20 };
  a[next_idx()] += 15; /* LHS evaluated once: a[1] = 35, g_idx_evals = 1 */
  a[0] *= 2;
  return a[1] + g_idx_evals + (a[0] == 20 ? 1 : 0);
}
