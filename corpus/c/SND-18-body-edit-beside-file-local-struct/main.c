struct LocalData { int a; int b; };
static struct LocalData g_local = { 1, 2 };
int reader(void) { return g_local.a + g_local.b; }
int unrelated(void) { return 42; }
static_assert(sizeof(struct LocalData) == 2 * sizeof(int));
