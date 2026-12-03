int main(void) {
  unsigned __int128 a = ((unsigned __int128)1 << 70) + 37;
  unsigned __int128 b = ((unsigned __int128)1 << 70);
  unsigned __int128 rem = a % b;
  _BitInt(24) x = 10;
  _BitInt(24) y = 3;
  if ((int)(x * y) != 30) return 1;
  return (int)rem;
}
