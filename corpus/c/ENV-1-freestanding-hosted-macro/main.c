#if __STDC_HOSTED__ != 0
#error expected __STDC_HOSTED__ == 0 under -ffreestanding
#endif
int main(void) { return 11; }
