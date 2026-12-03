typedef struct { int a; } SharedAnon;
SharedAnon s1, s2;
struct { int a; } distinct1;
struct { int a; } distinct2;
static_assert(_Generic(&s1, typeof(&s2): 1, default: 0) == 1);
static_assert(_Generic(&distinct1, typeof(&distinct2): 1, default: 0) == 0);
