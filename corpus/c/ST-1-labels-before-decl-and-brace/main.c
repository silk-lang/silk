int main(void) {
  int r = 0;
  goto start;
start:
  int v = 14;
  {
    r = v;
    goto inner_done;
  inner_done:
  }
  return r;
}
