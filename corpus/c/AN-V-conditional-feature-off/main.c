/* Under -fno-vla (__STDC_NO_VLA__), variably modified pointer types remain valid per C23 6.7.6.2. */
int sum_row(int n, int (*row)[n]) {
  return (*row)[0];
}
