int f(void) {
  __try { return 1; } __except(1) { return 0; }
}
