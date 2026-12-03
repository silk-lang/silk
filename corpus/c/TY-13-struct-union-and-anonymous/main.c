struct Node {
  struct Node *next;
  union { int i; float f; };
  struct { char a; char b; };
};
static_assert(sizeof(struct Node) >= sizeof(void *) + 4);
