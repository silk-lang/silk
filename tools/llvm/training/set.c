#include "parts.h"
#include <stdlib.h>

uint32_t mix(uint32_t value) {
  value ^= value >> 16;
  value *= 0x85ebca6bu;
  return value ^ (value >> 13);
}

static size_t place(const Set *set, uint32_t key) {
  size_t at = mix(key) & set->mask;
  while (set->slots[at] != 0 && set->slots[at] != key) at = (at + 1) & set->mask;
  return at;
}

int set_has(const Set *set, uint32_t key) { return key != 0 && set->slots[place(set, key)] == key; }

Set set_new(size_t bits) {
  Set set = {calloc((size_t)1 << bits, sizeof(uint32_t)), ((size_t)1 << bits) - 1, 0};
  if (!set.slots) abort();
  return set;
}

static void grow(Set *set) {
  Set wider = {calloc((set->mask + 1) * 2, sizeof(uint32_t)), set->mask * 2 + 1, set->used};
  if (!wider.slots) abort();
  for (size_t i = 0; i <= set->mask; i++) {
    if (set->slots[i]) wider.slots[place(&wider, set->slots[i])] = set->slots[i];
  }
  free(set->slots);
  *set = wider;
}

int set_add(Set *set, uint32_t key) {
  size_t at = place(set, key);
  if (set->slots[at] == key) return 0;
  set->slots[at] = key;
  if (++set->used * 2 > set->mask) grow(set);
  return 1;
}

void set_free(Set *set) { free(set->slots); }
