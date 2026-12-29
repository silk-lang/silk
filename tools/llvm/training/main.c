#include "parts.h"
#include <stdio.h>
#include <stdlib.h>

static const char *const text = "the set holds each word of the text once and the grid counts how long the words are";

int is_word(int letter) { return (letter >= 'a' && letter <= 'z') || (letter >= 'A' && letter <= 'Z') || letter == '_'; }

size_t next_word(const char *from, size_t at, uint32_t *hash) {
  uint32_t sum = 2166136261u;
  while (from[at] && !is_word(from[at])) at++;
  while (is_word(from[at])) sum = mix(sum ^ (uint32_t)(unsigned char)from[at++]);
  *hash = sum | 1;
  return at;
}

static int kind(uint32_t key) {
  switch (key % 7) {
    case 0: return 3;
    case 1: return 14;
    case 2: return 15;
    case 3: return 92;
    case 4: return 65;
    default: return (int)(key % 11);
  }
}

int main(void) {
  Set set = set_new(2);
  Grid grid = grid_new(24, 16);
  size_t at = 0, words = 0, kinds = 0;
  while (text[at]) {
    uint32_t hash;
    size_t from = at;
    at = next_word(text, at, &hash);
    if (!set_add(&set, hash)) printf("again after %zu words\n", words);
    words++;
    for (size_t i = from; i < at; i++) {
      int x = (int)(i % 24), y = (int)(words % 16);
      grid_put(&grid, x, y, grid_at(&grid, x, y) + kind(hash));
    }
  }
  for (uint32_t i = 1; i < 5000; i++) {
    set_add(&set, mix(i) | 1);
    if (set_has(&set, mix(i / 2) | 1)) kinds += (size_t)kind(i);
  }
  grid_smooth(&grid, 20);
  printf("%zu words, %zu keys, %zu, %.3f\n", words, set.used, kinds, grid_sum(&grid));
  set_free(&set);
  free(grid.cells);
  return 0;
}
