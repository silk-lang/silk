struct Vec2 { int x; int y; };
static int dot(struct Vec2 a, struct Vec2 b) { return a.x * b.x + a.y * b.y; }
int main(void) {
  int *p = (int[]){ 3, 4, 5 };
  return dot((struct Vec2){ 2, 3 }, (struct Vec2){ 4, 3 }) + p[0] + p[1] + p[2];
}
