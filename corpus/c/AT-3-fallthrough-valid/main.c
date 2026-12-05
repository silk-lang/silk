int main(void) {
  int r = 0;
  switch (2) {
    case 2:
      r += 7;
      [[fallthrough]];
    case 3:
      r += 8;
      break;
  }
  return r;
}
