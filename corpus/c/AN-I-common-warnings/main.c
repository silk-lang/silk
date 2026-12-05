int annex_i_warnings(int cond, unsigned int u) {
  int unused_local = 7;
  int x = 1;
  if (cond > 0)
    if (cond > 1)
      x = 2;
    else
      x = 3;
  if (cond < (int)u) {
    x += 1;
  }
  return x;
}
