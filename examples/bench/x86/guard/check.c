// Linux x86-64. Both arrays can end at an unreadable page, even for empty ranges.
#include <assert.h>
#include <stdint.h>
#include <string.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/mman.h>
#include <unistd.h>

static size_t passed, pattern, layout;
static uint64_t state = 0x2545f4914f6cdd1dULL;

static uint32_t rnd(void) {
  state = state * 6364136223846793005ULL + 1442695040888963407ULL;
  return state >> 32;
}

static void check(const char *name, size_t start, size_t n, uint32_t seed,
                  uint32_t expected, uint32_t actual) {
  if (actual != expected) {
    fprintf(stderr, "%s pattern=%zu layout=%zu start=%zu n=%zu seed=%x expected=%x actual=%x\n",
            name, pattern, layout, start, n, seed, expected, actual);
    exit(1);
  }
  passed++;
}

#define DECLARE(fn, T) extern uint32_t fn(const T *, const T *, size_t, size_t, uint32_t)
#define CHECK(fn, T, V, S, op, expr) do { \
  const T *p = (const T *)left - n; \
  const T *q = (const T *)right - n; \
  S sum = (S)seed; \
  for (size_t i=start; i<n; i++) { \
    V a=p[i], b=q[i]; \
    (void)b; \
    sum op (expr); \
  } \
  check(#fn, start, n, seed, (uint32_t)sum, fn(p, q, start, n, seed)); \
} while(0)
#include "cases.h"

extern uint32_t mix8(const uint32_t *, const uint8_t *, size_t, size_t, uint32_t);
extern uint32_t mix16(const uint32_t *, const uint16_t *, size_t, size_t, uint32_t);
DECLARE(quoted, uint8_t);
extern uint32_t changes(const uint8_t *, size_t, size_t, uint32_t);
extern uint32_t equalPairs(const uint8_t *, size_t, size_t, uint32_t);
extern size_t strided(uint8_t *, size_t, size_t, size_t, uint8_t);
extern uint32_t packedProduct(const uint32_t *, const uint8_t *, size_t, size_t, uint32_t);
extern uint32_t carryProduct(const uint32_t *, const uint8_t *, size_t, size_t, uint32_t);

static void extra(const uint8_t *left, const uint8_t *right, size_t n, size_t start, uint32_t seed) {
  const uint32_t *p = (const uint32_t *)left - n;
  const uint8_t *b = right - n;
  const uint16_t *h = (const uint16_t *)right - n;
  uint32_t s8 = seed, s16 = seed, commas = seed;
  for (size_t i=start; i<n; i++) {
    s8 += p[i] * b[i];
    s16 += p[i] * h[i];
  }
  uint32_t runs=seed, equal=seed, small=seed, carry=seed;
  for (size_t i=start; i<n; i++) {
    runs += (i == start || (((b[i]^b[i-1]) >> 3) & 21) != 0);
    equal += (b[i] & 195U) == (i == start ? seed : (b[i-1] & 195U));
    small += (p[i] & 0xfdeb0101U)*b[i];
    carry += (p[i] & 0xfdeb0102U)*b[i];
  }
  check("changes", start, n, seed, runs, changes(b, start, n, seed));
  check("equalPairs", start, n, seed, equal, equalPairs(b, start, n, seed));
  check("packedProduct", start, n, seed, small, packedProduct(p, b, start, n, seed));
  check("carryProduct", start, n, seed, carry, carryProduct(p, b, start, n, seed));
  int quote = 0;
  for (size_t i=start; i<n; i++) {
    if (b[i] == 92) i++;
    else if (b[i] == 34) quote ^= 1;
    else if (b[i] == 44 && !quote) commas++;
  }
  check("mix8", start, n, seed, s8, mix8(p, b, start, n, seed));
  check("mix16", start, n, seed, s16, mix16(p, h, start, n, seed));
  check("quoted", start, n, seed, commas, quoted(b, b, start, n, seed));
}

static uint8_t *guard(size_t page) {
  uint8_t *p = mmap(NULL, 4*page, PROT_NONE, MAP_PRIVATE|MAP_ANONYMOUS, -1, 0);
  assert(p != MAP_FAILED);
  return p+page;
}

extern uint32_t alignedRange(const uint32_t *, size_t, size_t, uint32_t);

int main(void) {
  // Sweep the aligned exclusion boundaries through every lane and tail.
  const uint32_t edges[] = {0xd7ff, 0xd800, 0xd801, 0xdfff, 0xe000,
                            0x10ffff, 0x110000, UINT32_MAX, 0x20d800};
  uint32_t values[64];
  for (size_t i=0; i<64; i++) values[i] = edges[i % (sizeof(edges)/sizeof(*edges))];
  for (size_t start=0; start<16; start++) {
    uint32_t expected = UINT32_MAX;
    for (size_t n=start; n<=64; n++) {
      check("alignedRange", start, n, UINT32_MAX, expected, alignedRange(values, start, n, UINT32_MAX));
      if (n<64) {
        uint32_t v = values[n] % 0x200000;
        expected += v < 0x110000 && v - 0xd800U >= 2048;
      }
    }
  }
  size_t page = sysconf(_SC_PAGESIZE);
  assert(page >= 4096);
  size_t size = 2*page;
  uint8_t *x=guard(page), *y=guard(page);
  static const uint8_t marks[]={92,34,44,92,92,34,44,34,44,44,92,44,0,255,1,92,34};
  for (pattern=0; pattern<7; pattern++) {
    assert(!mprotect(x,size,PROT_READ|PROT_WRITE));
    assert(!mprotect(y,size,PROT_READ|PROT_WRITE));
    for (size_t i=0; i<size; i++) {
      switch (pattern) {
        case 0: x[i] = rnd(); y[i] = rnd(); break;
        case 1: x[i] = 255; y[i] = 0; break;
        case 2: x[i] = 0; y[i] = 255; break;
        case 3: x[i] = y[i] = i%2 ? 128 : 0; break; // signed halfword minimum
        case 4: x[i] = y[i] = 255; break;
        case 5: x[i] = i; y[i] = marks[i%sizeof(marks)]; break;
        case 6: x[i] = rnd(); y[i] = i%31 ? 'a' : marks[(i/31)%sizeof(marks)]; break;
      }
    }
    assert(!mprotect(x,size,PROT_READ));
    assert(!mprotect(y,size,PROT_READ));
    for (layout=0; layout<4; layout++) {
      // Both tails against guards, exact alias, partial overlap, and differing alignments.
      const uint8_t *left = x+size-(layout==3 ? 12 : 0);
      const uint8_t *right = layout==1 ? left : layout==2 ? left-4 : y+size;
      for (size_t n=0; n<=1025; n++) {
        if (n>130 && ((n+1)&127)>2) continue;
        size_t starts[]={0,1,3,7,16,n,n+1,SIZE_MAX};
        for (size_t j=0; j<sizeof(starts)/sizeof(starts[0]); j++) {
          size_t start=starts[j];
          uint32_t seed = j==1 ? UINT32_MAX : j==2 ? 0 : rnd();
          cases(left,right,n,start,seed);
          extra(left,right,n,start,seed);
        }
      }
    }
  }
  assert(!mprotect(x,size,PROT_READ|PROT_WRITE));
  uint8_t expected[1024];
  const size_t strides[] = {1, 2, 3, 5, 7, 8, 17, 31, 63, 129, 1024, SIZE_MAX/8+1};
  for (size_t n=0; n<=512; n++) {
    for (size_t j=0; j<sizeof(strides)/sizeof(*strides); j++) {
      size_t start = j % 5, step = strides[j], i = start;
      memset(expected, 0xaa, sizeof(expected));
      uint8_t *out = x + size - sizeof(expected);
      memset(out, 0xaa, sizeof(expected));
      for (; i<n; i+=step) expected[sizeof(expected)-n+i] = 0x55;
      size_t got = strided(x+size-n, start, n, step, 0x55);
      assert(got == i && !memcmp(expected, out, sizeof(expected)));
      passed++;
    }
  }
  assert(!munmap(x-page,4*page));
  assert(!munmap(y-page,4*page));
  printf("%zu independent native checks passed, 46 functions\n",passed);
}
