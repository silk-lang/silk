/* ISO C 6.5.10: distinct address-taken functions with identical bodies must retain unequal
   function pointers under FragmentIcf, while non-address-taken duplicates remain foldable. */
static int ident_a(int x) { return x * 3 + 1; }
static int ident_b(int x) { return x * 3 + 1; }

static int fold_a(int x) { return x + 7; }
static int fold_b(int x) { return x + 7; }

int main(void) {
  int (*volatile pa)(int) = ident_a;
  int (*volatile pb)(int) = ident_b;
  int distinct = (pa != pb) ? 10 : 0;
  int direct = fold_a(4) + fold_b(5);
  return distinct + pa(3) + pb(3) + direct - 11;
}
