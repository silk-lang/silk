__pragma(pack(push, 1))
struct MsvcPacked { __int8 a; __int32 b; __int64 c; };
__pragma(pack(pop))
_Static_assert(sizeof(struct MsvcPacked) == 13, "pack(1)");
