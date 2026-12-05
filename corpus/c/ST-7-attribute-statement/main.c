int main(void) {
  int x = 1;
  switch (x) {
    case 1:
      x += 5;
      [[fallthrough]];
    case 2:
      x += 5;
      break;
    default:
      x = 0;
  }
  return x;
}
