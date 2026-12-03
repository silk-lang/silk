#if __has_include("present.h") && !__has_include("absent_xyz.h") && __has_embed("data.bin")
int ok = 1;
#else
int ok = 0;
#endif
