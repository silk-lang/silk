/*
 * The part of libc that small C programs need on top of `start.c`: buffered files, formatted output,
 * strings, character classes, number parsing, sorting, and `exit`.
 *
 * The linker only adds this file to programs from `silk cc`. The rules of `start.c` hold here too: a
 * program that needs anything that neither file has links with glibc, so there is one thread and the
 * locale is always "C". Results, error numbers and output are meant to be those of glibc.
 */

#include <emmintrin.h>
#include <stdarg.h>

typedef unsigned char u8;
typedef unsigned short u16;
typedef unsigned int u32;
typedef unsigned long u64;
typedef long i64;
typedef unsigned __int128 u128;

#define HIDDEN __attribute__((visibility("hidden")))
#define INLINE static inline __attribute__((always_inline))
#define NULL ((void *)0)
#define EOF (-1)
#define INT_MAX 0x7fffffff

void *memcpy(void *to, const void *from, u64 size);
void *memmove(void *to, const void *from, u64 size);
void *memset(void *to, int byte, u64 size);
int memcmp(const void *a, const void *b, u64 size);
void *memchr(const void *data, int byte, u64 size);
u64 strlen(const char *text);
int *__errno_location(void);
void *malloc(u64 size);
void *calloc(u64 count, u64 size);
void *realloc(void *data, u64 size);
void free(void *data);
i64 read(int fd, void *data, u64 size);
i64 write(int fd, const void *data, u64 size);
i64 lseek(int fd, i64 offset, int from);
int open(const char *path, int flags, u32 mode);
int close(int fd);
int fcntl(int fd, int command, i64 argument);
int isatty(int fd);
int unlink(const char *path);
int rmdir(const char *path);
int clock_gettime(int clock, void *out);
void _exit(int status) __attribute__((noreturn));
void abort(void) __attribute__((noreturn));

#define errno (*__errno_location())
enum { EBADF = 9, EAGAIN = 11, ENOMEM = 12, EISDIR = 21, EINVAL = 22, ESPIPE = 29, ERANGE = 34, EOVERFLOW = 75, EILSEQ = 84 };

/* Let the heap use ordinary pages only, as glibc does. */
HIDDEN const int __silk_rt_ordinary_pages = 1;
/* The first argument of the program, set by `start.c`. */
HIDDEN extern const char *__silk_rt_program;

/* ---- Strings ---- */

int strcmp(const char *a, const char *b) {
  const u8 *x = (const u8 *)a;
  const u8 *y = (const u8 *)b;
  for (;;) {
    int left = 16;
    /* A load of 16 bytes that stays within a page cannot fault. */
    while (((u64)x & 4095) <= 4080 && ((u64)y & 4095) <= 4080) {
      const __m128i p = _mm_loadu_si128((const __m128i *)x);
      const __m128i same = _mm_cmpeq_epi8(p, _mm_loadu_si128((const __m128i *)y));
      const u32 stops = (u32)_mm_movemask_epi8(_mm_cmpeq_epi8(_mm_min_epu8(p, same), _mm_setzero_si128()));
      if (stops != 0) {
        const int at = __builtin_ctz(stops);
        return x[at] - y[at];
      }
      x += 16;
      y += 16;
    }
    for (; left > 0; left--, x++, y++) {
      if (*x != *y || *x == 0) { return *x - *y; }
    }
  }
}

int strncmp(const char *a, const char *b, u64 size) {
  const u8 *x = (const u8 *)a;
  const u8 *y = (const u8 *)b;
  for (; size != 0; size--, x++, y++) {
    if (*x != *y || *x == 0) { return *x - *y; }
  }
  return 0;
}

INLINE int lower(int c) { return c >= 'A' && c <= 'Z' ? c + 32 : c; }

int strcasecmp(const char *a, const char *b) {
  const u8 *x = (const u8 *)a;
  const u8 *y = (const u8 *)b;
  while (lower(*x) == lower(*y) && *x != 0) { x++; y++; }
  return lower(*x) - lower(*y);
}

int strncasecmp(const char *a, const char *b, u64 size) {
  const u8 *x = (const u8 *)a;
  const u8 *y = (const u8 *)b;
  for (; size != 0; size--, x++, y++) {
    if (lower(*x) != lower(*y) || *x == 0) { return lower(*x) - lower(*y); }
  }
  return 0;
}

u64 strnlen(const char *text, u64 limit) {
  const char *end = memchr(text, 0, limit);
  return end == NULL ? limit : (u64)(end - text);
}

char *stpcpy(char *to, const char *from) {
  const u64 length = strlen(from);
  memcpy(to, from, length + 1);
  return to + length;
}

char *strcpy(char *to, const char *from) {
  memcpy(to, from, strlen(from) + 1);
  return to;
}

char *strncpy(char *to, const char *from, u64 size) {
  const u64 length = strnlen(from, size);
  memcpy(to, from, length);
  memset(to + length, 0, size - length);
  return to;
}

char *strcat(char *to, const char *from) {
  strcpy(to + strlen(to), from);
  return to;
}

char *strncat(char *to, const char *from, u64 size) {
  const u64 length = strnlen(from, size);
  char *end = to + strlen(to);
  memcpy(end, from, length);
  end[length] = 0;
  return to;
}

char *strchrnul(const char *text, int byte) {
  const __m128i wanted = _mm_set1_epi8((char)byte);
  const __m128i *at = (const __m128i *)((u64)text & ~15ul);
  /* Skip what comes before the text in the first aligned block. */
  u32 ignored = (1u << ((u64)text & 15)) - 1;
  for (;; at++, ignored = 0) {
    const __m128i block = _mm_load_si128(at);
    const __m128i found = _mm_or_si128(_mm_cmpeq_epi8(block, wanted), _mm_cmpeq_epi8(block, _mm_setzero_si128()));
    const u32 stops = (u32)_mm_movemask_epi8(found) & ~ignored;
    if (stops != 0) { return (char *)at + __builtin_ctz(stops); }
  }
}

char *strchr(const char *text, int byte) {
  char *found = strchrnul(text, byte);
  return *found == (char)byte ? found : NULL;
}

void *memrchr(const void *data, int byte, u64 size) {
  const u8 *at = (const u8 *)data + size;
  while (size-- != 0) {
    if (*--at == (u8)byte) { return (void *)at; }
  }
  return NULL;
}

char *strrchr(const char *text, int byte) {
  return memrchr(text, byte, strlen(text) + 1);
}

typedef struct { u64 bits[4]; } Bytes;

static void addBytes(Bytes *set, const char *text) {
  const u8 *at = (const u8 *)text;
  for (; *at != 0; at++) { set->bits[*at >> 6] |= 1ul << (*at & 63); }
}

INLINE int hasByte(const Bytes *set, u8 byte) { return (set->bits[byte >> 6] >> (byte & 63)) & 1; }

u64 strspn(const char *text, const char *accepted) {
  Bytes set = {{0, 0, 0, 0}};
  const u8 *at = (const u8 *)text;
  addBytes(&set, accepted);
  while (hasByte(&set, *at)) { at++; }
  return (u64)(at - (const u8 *)text);
}

u64 strcspn(const char *text, const char *rejected) {
  Bytes set = {{1, 0, 0, 0}};
  const u8 *at = (const u8 *)text;
  addBytes(&set, rejected);
  while (!hasByte(&set, *at)) { at++; }
  return (u64)(at - (const u8 *)text);
}

char *strpbrk(const char *text, const char *accepted) {
  text += strcspn(text, accepted);
  return *text != 0 ? (char *)text : NULL;
}

char *strtok_r(char *text, const char *separators, char **state) {
  char *end;
  if (text == NULL) { text = *state; }
  text += strspn(text, separators);
  if (*text == 0) {
    *state = text;
    return NULL;
  }
  end = text + strcspn(text, separators);
  if (*end != 0) { *end++ = 0; }
  *state = end;
  return text;
}
char *__strtok_r(char *text, const char *separators, char **state) { return strtok_r(text, separators, state); }

char *strtok(char *text, const char *separators) {
  static char *state;
  return strtok_r(text, separators, &state);
}

static char *copyText(const char *text, u64 length) {
  char *out = malloc(length + 1);
  if (out == NULL) { return NULL; }
  memcpy(out, text, length);
  out[length] = 0;
  return out;
}

char *strdup(const char *text) { return copyText(text, strlen(text)); }
char *__strdup(const char *text) { return copyText(text, strlen(text)); }
char *strndup(const char *text, u64 limit) { return copyText(text, strnlen(text, limit)); }
void *mempcpy(void *to, const void *from, u64 size) { return (u8 *)memcpy(to, from, size) + size; }

/* The start of the largest suffix of `text` in the given order, and its period. */
static u64 largestSuffix(const u8 *text, u64 size, int reversed, u64 *period) {
  u64 start = 0;
  u64 at = 1;
  u64 k = 0;
  *period = 1;
  while (at + k < size) {
    const u8 a = text[at + k];
    const u8 b = text[start + k];
    if (a == b) {
      if (++k == *period) { at += k; k = 0; }
    } else if (reversed ? a > b : a < b) {
      at += k + 1;
      k = 0;
      *period = at - start;
    } else {
      start = at++;
      k = 0;
      *period = 1;
    }
  }
  return start;
}

/* The two-way algorithm of Crochemore and Perrin, which never takes more than linear time. */
void *memmem(const void *data, u64 size, const void *wanted, u64 length) {
  const u8 *text = data;
  const u8 *needle = wanted;
  const u8 *end = text + size;
  u64 period;
  u64 other;
  u64 cut;
  u64 second;
  u64 known = 0;
  int periodic;
  if (length == 0) { return (void *)text; }
  if (size < length) { return NULL; }
  text = memchr(text, needle[0], size);
  if (text == NULL || length == 1) { return (void *)text; }
  if ((u64)(end - text) < length) { return NULL; }
  cut = largestSuffix(needle, length, 0, &period);
  second = largestSuffix(needle, length, 1, &other);
  if (second > cut) { cut = second; period = other; }
  periodic = cut + period <= length && memcmp(needle, needle + period, cut) == 0;
  if (!periodic) { period = (cut > length - cut ? cut : length - cut) + 1; }
  while ((u64)(end - text) >= length) {
    u64 i = cut > known ? cut : known;
    while (i < length && needle[i] == text[i]) { i++; }
    if (i < length) {
      text += i - cut + 1;
      known = 0;
      continue;
    }
    i = cut;
    while (i > known && needle[i - 1] == text[i - 1]) { i--; }
    if (i <= known) { return (void *)text; }
    text += period;
    known = periodic ? length - period : 0;
  }
  return NULL;
}

char *strstr(const char *text, const char *wanted) {
  const u64 length = strlen(wanted);
  u64 step = 2 * length + 256;
  if (length == 0) { return (char *)text; }
  text = strchr(text, wanted[0]);
  if (text == NULL) { return NULL; }
  /* Look for the end of the text as the search goes on. A match may be near and the end far away. */
  for (;;) {
    const u64 size = strnlen(text, step);
    char *found = memmem(text, size, wanted, length);
    if (found != NULL || size < step) { return found; }
    text += size - (length - 1);
    step *= 2;
  }
}

/* ---- Character classes ---- */

enum {
  UPPER = 1 << 8, LOWER = 1 << 9, ALPHA = 1 << 10, DIGIT = 1 << 11, XDIGIT = 1 << 12, SPACE = 1 << 13,
  PRINT = 1 << 14, GRAPH = 1 << 15, BLANK = 1 << 0, CONTROL = 1 << 1, PUNCT = 1 << 2, ALNUM = 1 << 3
};

static int classOf(int c) {
  int bits = 0;
  if (c < 0 || c > 127) { return 0; }
  if (c >= 'A' && c <= 'Z') { bits |= UPPER | ALPHA | ALNUM; }
  if (c >= 'a' && c <= 'z') { bits |= LOWER | ALPHA | ALNUM; }
  if (c >= '0' && c <= '9') { bits |= DIGIT | XDIGIT | ALNUM; }
  if ((c >= 'A' && c <= 'F') || (c >= 'a' && c <= 'f')) { bits |= XDIGIT; }
  if (c == ' ' || (c >= 9 && c <= 13)) { bits |= SPACE; }
  if (c == ' ' || c == 9) { bits |= BLANK; }
  if (c < 32 || c == 127) { return bits | CONTROL; }
  bits |= PRINT;
  if (c != ' ') { bits |= GRAPH; }
  if (c != ' ' && !(bits & ALNUM)) { bits |= PUNCT; }
  return bits;
}

int isupper(int c) { return classOf(c) & UPPER; }
int islower(int c) { return classOf(c) & LOWER; }
int isalpha(int c) { return classOf(c) & ALPHA; }
int isdigit(int c) { return classOf(c) & DIGIT; }
int isxdigit(int c) { return classOf(c) & XDIGIT; }
int isspace(int c) { return classOf(c) & SPACE; }
int isprint(int c) { return classOf(c) & PRINT; }
int isgraph(int c) { return classOf(c) & GRAPH; }
int isblank(int c) { return classOf(c) & BLANK; }
int iscntrl(int c) { return classOf(c) & CONTROL; }
int ispunct(int c) { return classOf(c) & PUNCT; }
int isalnum(int c) { return classOf(c) & ALNUM; }
/* A negative `char` other than `EOF` gives the byte, as in glibc. */
int tolower(int c) { return c >= -128 && c < -1 ? c + 256 : lower(c); }
int toupper(int c) { return c >= -128 && c < -1 ? c + 256 : c >= 'a' && c <= 'z' ? c - 32 : c; }

/* The macros of <ctype.h> index these tables with -128 to 255. */
const u16 **__ctype_b_loc(void) {
  static u16 table[384];
  static const u16 *start;
  if (start == NULL) {
    int c;
    for (c = 0; c < 128; c++) { table[128 + c] = (u16)classOf(c); }
    start = table + 128;
  }
  return &start;
}

static const int *caseTable(int *table, int (*change)(int)) {
  int c;
  for (c = -128; c < 256; c++) { table[128 + c] = change(c); }
  return table + 128;
}

const int **__ctype_tolower_loc(void) {
  static int table[384];
  static const int *start;
  if (start == NULL) { start = caseTable(table, tolower); }
  return &start;
}

const int **__ctype_toupper_loc(void) {
  static int table[384];
  static const int *start;
  if (start == NULL) { start = caseTable(table, toupper); }
  return &start;
}

/* ---- Integers from text ---- */

/* `BINARY` allows 0b as well. */
enum { SIGNED = 1, BINARY = 2 };

static u64 parseInteger(const char *text, char **end, int base, int flags) {
  const char *at = text;
  const char *digits;
  u64 value = 0;
  int negative = 0;
  int over = 0;
  if (base < 0 || base == 1 || base > 36) {
    errno = EINVAL;
    return 0;
  }
  if (end != NULL) { *end = (char *)text; }
  while (*at == ' ' || (*at >= 9 && *at <= 13)) { at++; }
  if (*at == '-' || *at == '+') { negative = *at++ == '-'; }
  if (*at == '0' && lower(at[1]) == 'x' && (base == 0 || base == 16)) {
    /* Without a digit after it, only the zero counts. */
    const int next = lower(at[2]);
    if ((next >= '0' && next <= '9') || (next >= 'a' && next <= 'f')) { at += 2; }
    base = 16;
  } else if ((flags & BINARY) && *at == '0' && lower(at[1]) == 'b' && (base == 0 || base == 2)) {
    if (at[2] == '0' || at[2] == '1') { at += 2; }
    base = 2;
  } else if (base == 0) {
    base = *at == '0' ? 8 : 10;
  }
  for (digits = at;; at++) {
    const int c = lower((u8)*at);
    int digit;
    u128 next;
    if (c >= '0' && c <= '9') {
      digit = c - '0';
    } else if (c >= 'a' && c <= 'z') {
      digit = c - 'a' + 10;
    } else {
      break;
    }
    if (digit >= base) { break; }
    next = (u128)value * (u32)base + (u32)digit;
    if (next >> 64) { over = 1; }
    value = (u64)next;
  }
  if (at == digits) { return 0; }
  if (end != NULL) { *end = (char *)at; }
  if (flags & SIGNED) {
    const u64 limit = (1ul << 63) - !negative;
    if (over || value > limit) {
      errno = ERANGE;
      return limit;
    }
  } else if (over) {
    errno = ERANGE;
    return ~0ul;
  }
  return negative ? -value : value;
}

i64 strtol(const char *text, char **end, int base) { return (i64)parseInteger(text, end, base, SIGNED); }
i64 strtoll(const char *text, char **end, int base) { return (i64)parseInteger(text, end, base, SIGNED); }
i64 strtoimax(const char *text, char **end, int base) { return (i64)parseInteger(text, end, base, SIGNED); }
u64 strtoul(const char *text, char **end, int base) { return parseInteger(text, end, base, 0); }
u64 strtoull(const char *text, char **end, int base) { return parseInteger(text, end, base, 0); }
u64 strtoumax(const char *text, char **end, int base) { return parseInteger(text, end, base, 0); }
/* What the headers call instead in C23 and with `_GNU_SOURCE`. */
i64 __isoc23_strtol(const char *text, char **end, int base) { return (i64)parseInteger(text, end, base, SIGNED | BINARY); }
i64 __isoc23_strtoll(const char *text, char **end, int base) { return (i64)parseInteger(text, end, base, SIGNED | BINARY); }
i64 __isoc23_strtoimax(const char *text, char **end, int base) { return (i64)parseInteger(text, end, base, SIGNED | BINARY); }
u64 __isoc23_strtoul(const char *text, char **end, int base) { return parseInteger(text, end, base, BINARY); }
u64 __isoc23_strtoull(const char *text, char **end, int base) { return parseInteger(text, end, base, BINARY); }
u64 __isoc23_strtoumax(const char *text, char **end, int base) { return parseInteger(text, end, base, BINARY); }
int atoi(const char *text) { return (int)parseInteger(text, NULL, 10, SIGNED); }
i64 atol(const char *text) { return (i64)parseInteger(text, NULL, 10, SIGNED); }
i64 atoll(const char *text) { return (i64)parseInteger(text, NULL, 10, SIGNED); }

/* ---- Sorting ---- */

typedef int Compare(const void *a, const void *b);
typedef int CompareWith(const void *a, const void *b, void *with);

typedef struct {
  u64 width;
  CompareWith *compare;
  void *with;
} Sorting;

INLINE void moveItem(u8 *to, const u8 *from, u64 width) {
  if (width == 8) {
    *(u64 *)to = *(const u64 *)from;
  } else if (width == 4) {
    *(u32 *)to = *(const u32 *)from;
  } else {
    memcpy(to, from, width);
  }
}

/* Equal items keep their order as they do with glibc, whichever way below they are sorted. */

/* How many of the `count` sorted items at `from` go before `other`, with those equal to it if they
   are the `earlier` ones. Takes few comparisons if there are few. */
static u64 countBefore(const Sorting *s, const u8 *from, u64 count, const u8 *other, int earlier) {
  const int most = earlier ? 0 : -1;
  u64 low = 0;
  u64 high;
  u64 step = 1;
  while (step <= count - low && s->compare(from + (low + step - 1) * s->width, other, s->with) <= most) {
    low += step;
    step *= 2;
  }
  high = step - 1 < count - low ? low + step - 1 : count;
  while (low < high) {
    const u64 half = low + (high - low) / 2;
    if (s->compare(from + half * s->width, other, s->with) <= most) { low = half + 1; } else { high = half; }
  }
  return low;
}

/* Merges the sorted `half` items at `items` with the sorted rest. Long stretches from one side are
   found by bisection and move at once. `room` has space for `half` items. */
static void mergeHalves(const Sorting *s, u8 *items, u64 half, u64 count, u8 *room) {
  const u64 width = s->width;
  u8 *left = room;
  u8 *leftEnd = room + half * width;
  u8 *right = items + half * width;
  u8 *end = items + count * width;
  u8 *out = items;
  u64 run = 0;
  int wasLeft = 0;
  if (s->compare(right - width, right, s->with) <= 0) { return; }
  memcpy(room, items, half * width);
  while (left < leftEnd && right < end) {
    const int isLeft = s->compare(left, right, s->with) <= 0;
    moveItem(out, isLeft ? left : right, width);
    left += isLeft ? width : 0;
    right += isLeft ? 0 : width;
    out += width;
    run = isLeft == wasLeft ? run + 1 : 1;
    wasLeft = isLeft;
    if (run == 8 && left < leftEnd && right < end) {
      u8 *from = isLeft ? left : right;
      const u64 rest = (u64)((isLeft ? leftEnd : end) - from) / width;
      const u64 size = countBefore(s, from, rest, isLeft ? right : left, isLeft) * width;
      memmove(out, from, size);
      left += isLeft ? size : 0;
      right += isLeft ? 0 : size;
      out += size;
      run = 0;
    }
  }
  memcpy(out, left, (u64)(leftEnd - left));
}

/* `room` has space for half of the items. */
static void mergeSort(const Sorting *s, u8 *items, u64 count, u8 *room) {
  const u64 half = count / 2;
  if (half > 1) { mergeSort(s, items, half, room); }
  if (count - half > 1) { mergeSort(s, items + half * s->width, count - half, room); }
  mergeHalves(s, items, half, count, room);
}

/* Ranges below this many items are merged. */
#define SHORT_RANGE 24

static const u8 *middle(const Sorting *s, const u8 *a, const u8 *b, const u8 *c) {
  if (s->compare(a, b, s->with) < 0) {
    if (s->compare(b, c, s->with) < 0) { return b; }
    return s->compare(a, c, s->with) < 0 ? c : a;
  }
  if (s->compare(a, c, s->with) < 0) { return a; }
  return s->compare(b, c, s->with) < 0 ? c : b;
}

/* An item with about half of the others below it, from ever more of them the larger `step` is, the
   number of items from `a`, `b` and `c` each to look at. */
static const u8 *choosePivot(const Sorting *s, const u8 *a, const u8 *b, const u8 *c, u64 step) {
  if (step >= 8) {
    const u64 width = s->width;
    step /= 8;
    a = choosePivot(s, a, a + step * 4 * width, a + step * 7 * width, step);
    b = choosePivot(s, b, b + step * 4 * width, b + step * 7 * width, step);
    c = choosePivot(s, c, c + step * 4 * width, c + step * 7 * width, step);
  }
  return middle(s, a, b, c);
}

/* Whether most neighbours are in order already, which a merge sort makes more of. */
static int isNearlySorted(const Sorting *s, const u8 *items, u64 count) {
  const u64 stride = count / 16;
  u64 i;
  u32 wrong = 0;
  for (i = 0; i < 16; i++) {
    const u8 *at = items + i * stride * s->width;
    wrong += s->compare(at, at + s->width, s->with) > 0;
  }
  return wrong <= 1;
}

/* Whether the items are in order, for which a range in which each is above the next is reversed. */
static int putInOrder(const Sorting *s, u8 *items, u64 count, u8 *spare) {
  const u64 width = s->width;
  const int falling = s->compare(items, items + width, s->with) > 0;
  u8 *end = items + (count - 1) * width;
  u8 *at;
  for (at = items + width; at < end; at += width) {
    if ((s->compare(at, at + width, s->with) > 0) != falling) { return 0; }
  }
  for (at = items; falling && at < end; at += width, end -= width) {
    memcpy(spare, at, width);
    memcpy(at, end, width);
    memcpy(end, spare, width);
  }
  return 1;
}

/* Divides by a pivot until a range is in order, which takes few rounds when many items are equal
   except for their places. `room` has space for all items, `pivot` for one. After `rounds` bad
   pivots a merge sort does the rest. */
INLINE void divideWide(const Sorting *s, u8 *items, u64 count, u8 *room, u8 *pivot, u32 rounds, const u64 width,
                       void (*divide)(const Sorting *, u8 *, u64, u8 *, u8 *, u32)) {
  while (count >= SHORT_RANGE && rounds != 0) {
    const u64 step = count / 8;
    u8 *end = items + count * width;
    u8 *low = items;
    u8 *high = room;
    u8 *at = items + width;
    while (at < end && s->compare(at - width, at, s->with) <= 0) { at += width; }
    if (at == end) { return; }
    rounds--;
    memcpy(pivot, choosePivot(s, items, items + step * 4 * width, items + step * 7 * width, step), width);
    if (width == 8 || width == 4) {
      for (at = items; at < end; at += width) {
        const int below = s->compare(at, pivot, s->with) < 0;
        moveItem(high, at, width);
        moveItem(low, at, width);
        low += below ? width : 0;
        high += below ? 0 : width;
      }
    } else {
      for (at = items; at < end; at += width) {
        if (s->compare(at, pivot, s->with) < 0) {
          if (low != at) { memcpy(low, at, width); }
          low += width;
        } else {
          memcpy(high, at, width);
          high += width;
        }
      }
    }
    if (low == items) {
      /* The pivot is the lowest: those equal to it are done. */
      u8 *kept = room;
      for (at = room; at < high; at += width) {
        if (s->compare(at, pivot, s->with) <= 0) {
          memcpy(low, at, width);
          low += width;
        } else {
          if (kept != at) { memcpy(kept, at, width); }
          kept += width;
        }
      }
      memcpy(low, room, (u64)(kept - room));
    } else {
      memcpy(low, room, (u64)(high - room));
      divide(s, items, (u64)(low - items) / width, room, pivot, rounds);
    }
    items = low;
    count = (u64)(end - low) / width;
  }
  if (count > 1) { mergeSort(s, items, count, room); }
}

static void divide4(const Sorting *s, u8 *items, u64 count, u8 *room, u8 *pivot, u32 rounds) {
  divideWide(s, items, count, room, pivot, rounds, 4, divide4);
}

static void divide8(const Sorting *s, u8 *items, u64 count, u8 *room, u8 *pivot, u32 rounds) {
  divideWide(s, items, count, room, pivot, rounds, 8, divide8);
}

static void divideAny(const Sorting *s, u8 *items, u64 count, u8 *room, u8 *pivot, u32 rounds) {
  divideWide(s, items, count, room, pivot, rounds, s->width, divideAny);
}

static void sortItems(const Sorting *s, u8 *items, u64 count, u8 *room) {
  const u64 half = count / 2;
  u8 *pivot = room + (count - half) * s->width;
  u8 *right = items + half * s->width;
  if (count < 2 * SHORT_RANGE) {
    mergeSort(s, items, count, room);
  } else if (putInOrder(s, items, count, pivot)) {
    return;
  } else if (isNearlySorted(s, items, count)) {
    mergeSort(s, items, count, room);
  } else {
    /* Merging takes fewer comparisons and more moves. Large items gain only from dividing when a
       few rounds are enough. The two halves are divided on their own, as there is room for one. */
    const u32 rounds = s->width > 16 ? 8 : 2 * (64 - (u32)__builtin_clzl(count));
    void (*divide)(const Sorting *, u8 *, u64, u8 *, u8 *, u32) = s->width == 8 ? divide8 : s->width == 4 ? divide4 : divideAny;
    divide(s, items, half, room, pivot, rounds);
    divide(s, right, count - half, room, pivot, rounds);
    mergeHalves(s, items, half, count, room);
  }
}

static void exchange(u8 *a, u8 *b, u64 width) {
  for (; width != 0; width--, a++, b++) {
    const u8 byte = *a;
    *a = *b;
    *b = byte;
  }
}

/* Without memory for a merge sort: a heap sort, which needs none. */
static void heapSort(const Sorting *s, u8 *items, u64 count) {
  const u64 width = s->width;
  u64 start = count / 2;
  while (count > 1) {
    u64 at;
    if (start > 0) {
      start--;
    } else {
      count--;
      exchange(items, items + count * width, width);
    }
    for (at = start;;) {
      u64 child = 2 * at + 1;
      if (child >= count) { break; }
      if (child + 1 < count
          && s->compare(items + child * width, items + (child + 1) * width, s->with) < 0) { child++; }
      if (s->compare(items + at * width, items + child * width, s->with) >= 0) { break; }
      exchange(items + at * width, items + child * width, width);
      at = child;
    }
  }
}

/* Items wider than `WIDE` that would need more than `MUCH_ROOM` to move are sorted by their addresses. */
#define WIDE 64
#define MUCH_ROOM (256ul << 10)
#define AHEAD 8

static int compareAt(const void *a, const void *b, void *with) {
  const Sorting *s = with;
  return s->compare(*(void *const *)a, *(void *const *)b, s->with);
}

/* Sorts the addresses of the items, and then moves each item once. Answers 0 without memory for that. */
static int sortPlaces(const Sorting *s, u8 *items, u64 count) {
  const u64 width = s->width;
  const Sorting byPlace = {sizeof(u8 *), compareAt, (void *)s};
  const int before = errno;
  /* The addresses, the room to sort them, and the room for one item. */
  u8 **places = malloc((count + (count - count / 2 + 1)) * sizeof(u8 *) + width);
  u8 *spare;
  u64 i;
  errno = before;
  if (places == NULL) { return 0; }
  for (i = 0; i < count; i++) { places[i] = items + i * width; }
  sortItems(&byPlace, (u8 *)places, count, (u8 *)(places + count));
  spare = (u8 *)(places + count);
  for (i = 0; i < count; i++) {
    /* The items form circles: each goes to where another was. Where the next ones are is known, so ask for
       them early. `ahead` may go around the circle, which does no harm. */
    u8 *const first = items + i * width;
    u8 *hole = first;
    u8 *from = places[i];
    u8 *ahead = from;
    u64 at = i;
    u32 k;
    if (from == hole) { continue; }
    for (k = 0; k < AHEAD; k++) { ahead = places[(u64)(ahead - items) / width]; }
    memcpy(spare, hole, width);
    do {
      __builtin_prefetch(ahead);
      __builtin_prefetch(ahead + width - 1);
      ahead = places[(u64)(ahead - items) / width];
      memcpy(hole, from, width);
      places[at] = hole;
      hole = from;
      at = (u64)(from - items) / width;
      from = places[at];
    } while (from != first);
    memcpy(hole, spare, width);
    places[at] = hole;
  }
  free(places);
  return 1;
}

void qsort_r(void *items, u64 count, u64 width, CompareWith *compare, void *with) {
  const Sorting s = {width, compare, with};
  u64 space[128];
  u64 size;
  u8 *room = (u8 *)space;
  if (count < 2 || width == 0) { return; }
  size = (count - count / 2 + 1) * width;
  if (width > WIDE && size > MUCH_ROOM && sortPlaces(&s, items, count)) { return; }
  if (size > sizeof(space)) {
    const int before = errno;
    room = malloc(size);
    errno = before;
    if (room == NULL) {
      heapSort(&s, items, count);
      return;
    }
  }
  sortItems(&s, items, count, room);
  if (room != (u8 *)space) { free(room); }
}

void qsort(void *items, u64 count, u64 width, Compare *compare) {
  /* The extra argument is in a register that `compare` ignores. */
  qsort_r(items, count, width, (CompareWith *)(void *)compare, NULL);
}

void *bsearch(const void *key, const void *items, u64 count, u64 width, Compare *compare) {
  u64 low = 0;
  while (low < count) {
    const u64 middle = (low + count) / 2;
    const u8 *item = (const u8 *)items + middle * width;
    const int order = compare(key, item);
    if (order == 0) { return (void *)item; }
    if (order < 0) {
      count = middle;
    } else {
      low = middle + 1;
    }
  }
  return NULL;
}

/* ---- Small functions ---- */

int abs(int value) { return value < 0 ? (int)-(u32)value : value; }
i64 labs(i64 value) { return value < 0 ? (i64)-(u64)value : value; }
i64 llabs(i64 value) { return labs(value); }

i64 time(i64 *out) {
  i64 now[2];
  clock_gettime(5, now); /* the clock with the resolution of a timer tick, as in glibc */
  if (out != NULL) { *out = now[0]; }
  return now[0];
}

int gettimeofday(i64 *out, void *zone) {
  i64 now[2];
  if (zone != NULL) { memset(zone, 0, 8); }
  clock_gettime(0, now);
  out[0] = now[0];
  out[1] = now[1] / 1000;
  return 0;
}

int remove(const char *path) {
  if (unlink(path) == 0) { return 0; }
  return errno == EISDIR ? rmdir(path) : -1;
}

/* The sequence of glibc: each number is the sum of the ones 3 and 31 before it. */
static u32 sequence[31];
static u32 sequenceAt = 31;

void srandom(u32 seed) {
  i64 value = seed == 0 ? 1 : (int)seed;
  int i;
  for (i = 0; i < 31; i++) {
    sequence[i] = (u32)value;
    value = (16807 * (i64)(int)value) % 2147483647;
    if (value < 0) { value += 2147483647; }
  }
  sequenceAt = 0;
  for (i = 0; i < 310; i++) {
    sequence[(sequenceAt + 3) % 31] += sequence[sequenceAt];
    sequenceAt = (sequenceAt + 1) % 31;
  }
}

i64 random(void) {
  u32 next;
  if (sequenceAt == 31) { srandom(1); }
  next = (sequenceAt + 3) % 31;
  sequence[next] += sequence[sequenceAt];
  sequenceAt = (sequenceAt + 1) % 31;
  return sequence[next] >> 1;
}

void srand(u32 seed) { srandom(seed); }
int rand(void) { return (int)random(); }

/* ---- Files ----
 *
 * <stdio.h> shows programs the members of a `FILE`, and some look at them. Those up to `fd` are
 * where glibc has them and mean the same. Bytes `read` to `readEnd` were read ahead, and bytes
 * `writeBase` to `write` are still to be written. One of the two is always empty.
 */

enum {
  UNBUFFERED = 0x2, NO_READS = 0x4, NO_WRITES = 0x8, AT_END = 0x10, FAILED = 0x20, LINES = 0x200,
  WRITING = 0x800, APPENDING = 0x1000,
  OWN_BUFFER = 0x10000, OWN_FILE = 0x20000, KNOWN = 0x40000 /* the kind of buffering is settled */
};

#define BUFFER_SIZE 16384ul

typedef struct File {
  int flags;
  u8 *read;
  u8 *readEnd;
  u8 *readBase;
  u8 *writeBase;
  u8 *write;
  u8 *writeEnd;          /* `fputc` may store up to here */
  u8 *buffer;
  u8 *bufferEnd;
  u64 saved[4];
  struct File *next;
  int fd;
  struct File *back;
  u8 small[8];           /* the buffer of a file without one */
  u64 rest[10];
} File;

_Static_assert(__builtin_offsetof(File, buffer) == 56 && __builtin_offsetof(File, fd) == 112 && sizeof(File) == 216,
  "the members of a FILE are those of glibc");

static File standard[3] = {
  {.flags = NO_WRITES, .fd = 0}, {.flags = NO_READS, .fd = 1}, {.flags = NO_READS | UNBUFFERED | KNOWN, .fd = 2}
};
File *stdin = &standard[0];
File *stdout = &standard[1];
File *stderr = &standard[2];
static File *files; /* those that `fopen` made */

INLINE u64 waiting(const File *f) { return (u64)(f->write - f->writeBase); }
INLINE u64 ahead(const File *f) { return (u64)(f->readEnd - f->read); }

/* Tell how far `fputc` may go. With lines or no buffer it has to look at each byte. */
static void limitWrites(File *f) {
  f->writeEnd = (f->flags & (WRITING | UNBUFFERED | LINES)) == WRITING ? f->bufferEnd : f->writeBase;
}

/* Start again with an empty buffer. */
static void empty(File *f) {
  f->read = f->readEnd = f->readBase = f->writeBase = f->write = f->buffer;
  limitWrites(f);
}

/* Use `buffer`, or the small one when it is NULL. */
static void useBuffer(File *f, u8 *buffer, u64 size) {
  if (f->flags & OWN_BUFFER) { free(f->buffer); }
  f->flags &= ~OWN_BUFFER;
  f->buffer = buffer != NULL ? buffer : f->small;
  f->bufferEnd = f->buffer + (buffer != NULL ? size : 1);
  empty(f);
}

/* Whether reading a terminal has to show what a program wrote to another one first. */
INLINE int hasPrompt(void) { return stdout != NULL && (stdout->flags & (LINES | WRITING)) == (LINES | WRITING); }

/* Choose the kind of buffering at the first use. For a file that is only read, whether it is a
   terminal can wait until it matters. */
static void settle(File *f) {
  u8 *block = NULL;
  if (!(f->flags & KNOWN) && (!(f->flags & NO_WRITES) || hasPrompt())) {
    const int before = errno;
    f->flags |= KNOWN;
    if (isatty(f->fd)) { f->flags |= LINES; }
    errno = before;
  }
  if (f->buffer != NULL) { return; }
  if (!(f->flags & UNBUFFERED)) { block = malloc(BUFFER_SIZE); }
  useBuffer(f, block, BUFFER_SIZE);
  if (block != NULL) { f->flags |= OWN_BUFFER; }
}

/* Write everything, or mark the file as failed and tell how much was written. */
static u64 writeAll(File *f, const u8 *data, u64 size) {
  u64 done = 0;
  while (done < size) {
    const i64 count = write(f->fd, data + done, size - done);
    if (count < 0) {
      f->flags |= FAILED;
      break;
    }
    done += (u64)count;
  }
  return done;
}

/* Write what is waiting. What could not be written is lost, as in glibc. */
static int flushOut(File *f) {
  const u64 size = waiting(f);
  f->write = f->writeBase;
  return writeAll(f, f->writeBase, size) == size ? 0 : EOF;
}

/* Forget what was read ahead and move the file back to the place the program has reached. */
static int dropAhead(File *f) {
  if (ahead(f) != 0) {
    const int before = errno;
    if (lseek(f->fd, -(i64)ahead(f), 1) < 0) {
      if (errno != ESPIPE) { return EOF; }
      errno = before;
      return 0;
    }
    empty(f);
  }
  return 0;
}

static int startWriting(File *f) {
  if (f->flags & WRITING) { return 0; }
  if (f->flags & NO_WRITES) {
    f->flags |= FAILED;
    errno = EBADF;
    return EOF;
  }
  settle(f);
  dropAhead(f);
  f->flags |= WRITING;
  empty(f);
  return 0;
}

/* What `put` returns when all bytes reached the buffer but not the file. For `fwrite` that is enough. */
#define NOT_SENT (~0ul)

/* Tell how much was written. As in glibc, that includes what filled a buffer that then got lost. */
static u64 put(File *f, const u8 *data, u64 size) {
  u64 done = 0;
  u64 now = size;
  u64 room;
  if (size == 0) { return 0; }
  if (startWriting(f) != 0) { return 0; }
  if (f->flags & UNBUFFERED) { return writeAll(f, data, size); }
  if (f->flags & LINES) {
    const u8 *last = memrchr(data, '\n', size);
    now = last == NULL ? 0 : (u64)(last - data) + 1;
    if (now != 0) {
      if (now <= (u64)(f->bufferEnd - f->write)) {
        memcpy(f->write, data, now);
        f->write += now;
        if (flushOut(f) != 0) { return now == size ? NOT_SENT : now; }
      } else {
        const u64 part = (u64)(f->bufferEnd - f->write);
        if (flushOut(f) != 0) { return part; }
        done = writeAll(f, data, now);
        if (done < now) { return done; }
      }
      done = now;
    }
  }
  data += done;
  now = size - done;
  room = (u64)(f->bufferEnd - f->buffer);
  if (now > (u64)(f->bufferEnd - f->write)) {
    /* Fill the buffer first, so that writes keep the size of the buffer. */
    const u64 part = (u64)(f->bufferEnd - f->write);
    if (waiting(f) != 0) {
      memcpy(f->write, data, part);
      f->write += part;
      if (flushOut(f) != 0) { return done + part; }
      data += part;
      done += part;
      now -= part;
    }
    if (now >= room) {
      const u64 whole = now - now % room;
      const u64 written = writeAll(f, data, whole);
      done += written;
      if (written < whole) { return done; }
      data += whole;
      now -= whole;
    }
  }
  memcpy(f->write, data, now);
  f->write += now;
  return done + now;
}

/* Get ready to read. */
static int startReading(File *f) {
  if (f->flags & NO_READS) {
    f->flags |= FAILED;
    errno = EBADF;
    return EOF;
  }
  settle(f);
  if (f->flags & WRITING) {
    if (flushOut(f) != 0) { return EOF; }
    f->flags &= ~WRITING;
    empty(f);
  }
  return 0;
}

static i64 readSome(File *f, u8 *out, u64 size) {
  i64 count;
  /* Show a prompt before waiting for the answer. */
  if ((f->flags & (LINES | UNBUFFERED)) && hasPrompt()) { flushOut(stdout); }
  count = read(f->fd, out, size);
  if (count <= 0) { f->flags |= count == 0 ? AT_END : FAILED; }
  return count;
}

/* Read the next part of the file into the empty buffer. */
static int fill(File *f) {
  i64 count;
  if (startReading(f) != 0 || (f->flags & AT_END)) { return EOF; }
  empty(f);
  count = readSome(f, f->buffer, f->flags & UNBUFFERED ? 1 : (u64)(f->bufferEnd - f->buffer));
  if (count <= 0) { return EOF; }
  f->readEnd += count;
  return 0;
}

int fgetc(File *f) {
  if (f->read == f->readEnd && fill(f) != 0) { return EOF; }
  return *f->read++;
}
int getc(File *f) { return fgetc(f); }
int _IO_getc(File *f) { return fgetc(f); }
int getchar(void) { return fgetc(stdin); }

int ungetc(int c, File *f) {
  if (c == EOF || startReading(f) != 0) { return EOF; }
  if (f->read == f->buffer) {
    /* Move what was read ahead to the end of the buffer, or of a larger one when it is full. */
    const u64 kept = ahead(f);
    const u8 *from = f->read;
    const u64 size = (u64)(f->bufferEnd - f->buffer);
    if (kept == size) {
      u8 *block = malloc(2 * size + 64);
      if (block == NULL) { return EOF; }
      memcpy(block + size + 64, from, kept);
      useBuffer(f, block, 2 * size + 64);
      f->flags |= OWN_BUFFER;
    } else {
      memmove(f->bufferEnd - kept, from, kept);
    }
    f->readEnd = f->bufferEnd;
    f->read = f->readEnd - kept;
  }
  f->flags &= ~AT_END;
  *--f->read = (u8)c;
  return (u8)c;
}

u64 fread(void *data, u64 width, u64 count, File *f) {
  u8 *out = data;
  u64 left = width * count;
  if (left == 0) { return 0; }
  for (;;) {
    u64 ready = ahead(f);
    u64 block;
    if (ready > left) { ready = left; }
    if (ready != 0) {
      memcpy(out, f->read, ready);
      f->read += ready;
      out += ready;
      left -= ready;
    }
    if (left == 0) { return count; }
    if (startReading(f) != 0 || (f->flags & AT_END)) { break; }
    block = f->flags & UNBUFFERED ? 1 : (u64)(f->bufferEnd - f->buffer);
    if (left >= block) {
      const i64 now = readSome(f, out, left - left % block);
      if (now <= 0) { break; }
      out += now;
      left -= (u64)now;
    } else if (fill(f) != 0) {
      break;
    }
  }
  return (width * count - left) / width;
}

char *fgets(char *out, int size, File *f) {
  u64 left = (u64)size - 1;
  char *to = out;
  if (size <= 0) { return NULL; }
  while (left != 0) {
    u64 ready;
    const u8 *from;
    const u8 *line;
    if (f->read == f->readEnd && fill(f) != 0) {
      /* An error loses what was read. The end of the file does not, nor does having to wait. */
      if (to == out || (!(f->flags & AT_END) && errno != EAGAIN)) { return NULL; }
      break;
    }
    from = f->read;
    ready = ahead(f);
    if (ready > left) { ready = left; }
    line = memchr(from, '\n', ready);
    if (line != NULL) { ready = (u64)(line - from) + 1; }
    memcpy(to, from, ready);
    f->read += ready;
    to += ready;
    left -= ready;
    if (line != NULL) { break; }
  }
  *to = 0;
  return out;
}

i64 getdelim(char **text, u64 *size, int byte, File *f) {
  u64 length = 0;
  if (text == NULL || size == NULL) {
    f->flags |= FAILED;
    errno = EINVAL;
    return -1;
  }
  /* As in glibc, an earlier error stops it. */
  if (f->flags & FAILED) { return -1; }
  if (*text == NULL || *size == 0) {
    char *block = realloc(*text, 120);
    if (block == NULL) {
      f->flags |= FAILED;
      return -1;
    }
    *text = block;
    *size = 120;
  }
  for (;;) {
    u64 ready;
    const u8 *from;
    const u8 *last;
    if (f->read == f->readEnd && fill(f) != 0) { break; }
    from = f->read;
    ready = ahead(f);
    last = memchr(from, byte, ready);
    if (last != NULL) { ready = (u64)(last - from) + 1; }
    if (length + ready + 1 > *size) {
      const u64 more = length + ready + 1 > 2 * *size ? length + ready + 1 : 2 * *size;
      char *block = realloc(*text, more);
      if (block == NULL) {
        f->flags |= FAILED;
        return -1;
      }
      *text = block;
      *size = more;
    }
    memcpy(*text + length, from, ready);
    f->read += ready;
    length += ready;
    (*text)[length] = 0;
    if (last != NULL) { break; }
  }
  return length == 0 ? -1 : (i64)length;
}
i64 getline(char **text, u64 *size, File *f) { return getdelim(text, size, '\n', f); }
i64 __getdelim(char **text, u64 *size, int byte, File *f) { return getdelim(text, size, byte, f); }

int fputc(int c, File *f) {
  const u8 byte = (u8)c;
  if (f->write < f->writeEnd) {
    *f->write++ = byte;
    return byte;
  }
  return put(f, &byte, 1) == 1 ? byte : EOF;
}
int putc(int c, File *f) { return fputc(c, f); }
int _IO_putc(int c, File *f) { return fputc(c, f); }
int putchar(int c) { return fputc(c, stdout); }

u64 fwrite(const void *data, u64 width, u64 count, File *f) {
  const u64 size = width * count;
  u64 done;
  if (size == 0) { return 0; }
  done = put(f, data, size);
  return done == size || done == NOT_SENT ? count : done / width;
}

int fputs(const char *text, File *f) {
  const u64 size = strlen(text);
  return put(f, (const u8 *)text, size) == size ? 1 : EOF;
}

int puts(const char *text) {
  const u64 size = strlen(text);
  if (put(stdout, (const u8 *)text, size) != size || fputc('\n', stdout) == EOF) { return EOF; }
  return size + 1 > INT_MAX ? INT_MAX : (int)(size + 1);
}

int fflush(File *f) {
  int result = 0;
  if (f != NULL) { return f->flags & WRITING ? flushOut(f) : dropAhead(f); }
  for (f = files; f != NULL; f = f->next) {
    if (flushOut(f) != 0) { result = EOF; }
  }
  /* The program may have put other files in `stdout` and `stderr`. */
  if (flushOut(&standard[2]) != 0) { result = EOF; }
  if (flushOut(&standard[1]) != 0) { result = EOF; }
  return result;
}

static int openFlags(const char *mode, int *flags) {
  int how;
  int i;
  *flags = 0;
  switch (*mode) {
    case 'r': how = 0; *flags = NO_WRITES; break;
    case 'w': how = 1 | 0x40 | 0x200; *flags = NO_READS; break;
    case 'a': how = 1 | 0x40 | 0x400; *flags = NO_READS | APPENDING; break;
    default: errno = EINVAL; return -1;
  }
  for (i = 1; i < 7 && mode[i] != 0 && mode[i] != ','; i++) {
    if (mode[i] == '+') {
      how = (how & ~3) | 2;
      *flags &= APPENDING;
    } else if (mode[i] == 'x') {
      how |= 0x80;
    } else if (mode[i] == 'e') {
      how |= 0x80000;
    }
  }
  return how;
}

static File *newFile(int fd, int flags) {
  File *f = calloc(1, sizeof(File));
  if (f == NULL) { return NULL; }
  f->flags = flags | OWN_FILE;
  f->fd = fd;
  f->next = files;
  if (files != NULL) { files->back = f; }
  files = f;
  return f;
}

File *fopen(const char *path, const char *mode) {
  int flags;
  int fd;
  File *f;
  const int how = openFlags(mode, &flags);
  if (how < 0) { return NULL; }
  fd = open(path, how, 0666);
  if (fd < 0) { return NULL; }
  if ((flags & (APPENDING | NO_READS)) == (APPENDING | NO_READS)) { lseek(fd, 0, 2); }
  f = newFile(fd, flags);
  if (f == NULL) { close(fd); }
  return f;
}
File *fopen64(const char *path, const char *mode) { return fopen(path, mode); }

File *fdopen(int fd, const char *mode) {
  int flags;
  int now;
  const int how = openFlags(mode, &flags);
  if (how < 0) { return NULL; }
  now = fcntl(fd, 3, 0);
  if (now < 0) { return NULL; }
  if (((now & 3) == 0 && !(flags & NO_WRITES)) || ((now & 3) == 1 && !(flags & NO_READS))) {
    errno = EINVAL;
    return NULL;
  }
  if ((flags & APPENDING) && !(now & 0x400) && fcntl(fd, 4, now | 0x400) < 0) { return NULL; }
  if ((flags & (APPENDING | NO_READS)) == (APPENDING | NO_READS) && !(now & 0x400)) { lseek(fd, 0, 2); }
  return newFile(fd, flags);
}

int fclose(File *f) {
  int result = fflush(f);
  if (close(f->fd) != 0) { result = EOF; }
  if (f->flags & OWN_BUFFER) { free(f->buffer); }
  if (f->flags & OWN_FILE) {
    if (f->next != NULL) { f->next->back = f->back; }
    if (f->back != NULL) {
      f->back->next = f->next;
    } else {
      files = f->next;
    }
    free(f);
  } else {
    f->flags = NO_READS | NO_WRITES | KNOWN | UNBUFFERED;
    f->fd = -1;
    f->buffer = f->bufferEnd = NULL;
    empty(f);
  }
  return result;
}

int ferror(File *f) { return (f->flags & FAILED) != 0; }
int feof(File *f) { return (f->flags & AT_END) != 0; }
void clearerr(File *f) { f->flags &= ~(AT_END | FAILED); }

int fileno(File *f) {
  if (f->fd < 0) { errno = EBADF; }
  return f->fd;
}

int setvbuf(File *f, char *buffer, int kind, u64 size) {
  if (kind < 0 || kind > 2) { return EOF; }
  f->flags = (f->flags & ~(UNBUFFERED | LINES)) | KNOWN | (kind == 2 ? UNBUFFERED : kind == 1 ? LINES : 0);
  if (kind != 2 && buffer == NULL) {
    /* Only the kind changes. Bytes that are in the buffer stay there. */
    settle(f);
    limitWrites(f);
    return 0;
  }
  if (flushOut(f) != 0 || dropAhead(f) != 0) { return EOF; }
  if (size == 0) { f->flags |= UNBUFFERED; }
  useBuffer(f, f->flags & UNBUFFERED ? NULL : (u8 *)buffer, size);
  return 0;
}
void setbuf(File *f, char *buffer) { setvbuf(f, buffer, buffer == NULL ? 2 : 0, 8192); }
void setlinebuf(File *f) { setvbuf(f, NULL, 1, 0); }

i64 ftello(File *f) {
  i64 at;
  if ((f->flags & (WRITING | APPENDING)) == (WRITING | APPENDING) && waiting(f) != 0) {
    at = lseek(f->fd, 0, 2);
  } else {
    at = lseek(f->fd, 0, 1);
  }
  if (at < 0) { return -1; }
  at += (i64)waiting(f) - (i64)ahead(f);
  if (at < 0) {
    /* Some devices have no position. */
    errno = EINVAL;
    return -1;
  }
  return at;
}
i64 ftell(File *f) { return ftello(f); }
i64 ftello64(File *f) { return ftello(f); }

int fseeko(File *f, i64 offset, int from) {
  if (from < 0 || from > 2) {
    errno = EINVAL;
    return -1;
  }
  if (flushOut(f) != 0) { return -1; }
  if (from == 1) { offset -= (i64)ahead(f); }
  if (lseek(f->fd, offset, from) < 0) { return -1; }
  f->flags &= ~(AT_END | WRITING);
  empty(f);
  return 0;
}
int fseek(File *f, i64 offset, int from) { return fseeko(f, offset, from); }
int fseeko64(File *f, i64 offset, int from) { return fseeko(f, offset, from); }

void rewind(File *f) {
  fseeko(f, 0, 0);
  clearerr(f);
}

/* ---- Error messages ---- */

#include "errors.h"

char *strerror(int number) {
  static char unknown[40];
  const char *text = errorTexts;
  int left = number;
  if (number >= 0 && number < ERROR_COUNT) {
    while (left-- > 0) { text += strlen(text) + 1; }
    if (*text != 0) { return (char *)text; }
  }
  {
    char digits[12];
    char *at = digits + 12;
    u32 value = number < 0 ? -(u32)number : (u32)number;
    char *end = stpcpy(unknown, "Unknown error ");
    do { *--at = (char)('0' + value % 10); value /= 10; } while (value != 0);
    if (number < 0) { *end++ = '-'; }
    memcpy(end, at, (u64)(digits + 12 - at));
    end[digits + 12 - at] = 0;
  }
  return unknown;
}

/* ---- Digits of floating-point numbers ----
 *
 * Every binary fraction has an exact decimal expansion. `expand` writes all of it, and rounding then
 * only has to look at digits. Numbers of ordinary size take a short way with 64-bit arithmetic.
 */

typedef struct {
  u64 mantissa;   /* the value is mantissa * 2^exponent */
  int exponent;
  int negative;
  int special;    /* 1: infinite, 2: not a number */
  int lead;       /* the exponent of the leading bit as stored, for `%a` */
  int wide;       /* from a `long double` */
} Real;

typedef struct {
  char *digits;   /* without leading zeros */
  int count;
  int point;      /* the number of digits before the decimal point; negative for zeros after it */
} Decimal;

#define BILLION 1000000000u

/* A `long double` has up to 4933 digits before its point, or 16445 after it. The slot before the
   first digit is for a carry. */
static char digitSpace[1 + 9 + 16445 + 4933 + 9];
static u32 limbs[2400];

static void expand(const Real *r, Decimal *out) {
  char *const start = digitSpace + 1;
  char *to = start;
  u64 mantissa = r->mantissa;
  int exponent = r->exponent;
  out->digits = start;
  out->count = 0;
  out->point = 0;
  if (mantissa == 0) { return; }
  while (!(mantissa & 1)) {
    mantissa >>= 1;
    exponent++;
  }
  if (exponent <= 0 && exponent >= -60) {
    const int shift = -exponent;
    const u64 mask = (1ul << shift) - 1;
    u64 whole = mantissa >> shift;
    u64 part = mantissa & mask;
    char text[20];
    char *at = text + 20;
    while (whole != 0) { *--at = (char)('0' + whole % 10); whole /= 10; }
    memcpy(to, at, (u64)(text + 20 - at));
    to += text + 20 - at;
    out->point = (int)(to - start);
    while (part != 0) {
      part *= 10;
      *to++ = (char)('0' + (part >> shift));
      part &= mask;
    }
  } else {
    /* `limbs[first]` to `limbs[last - 1]` are digits in base 10^9, the highest first. The point is
       after `limbs[point - 1]`. */
    int first;
    int last;
    int point;
    int i;
    if (exponent > 0) {
      first = last = point = 2400;
      while (mantissa != 0) { limbs[--first] = (u32)(mantissa % BILLION); mantissa /= BILLION; }
      while (exponent > 0) {
        const int shift = exponent > 29 ? 29 : exponent;
        u32 carry = 0;
        for (i = last - 1; i >= first; i--) {
          const u64 value = ((u64)limbs[i] << shift) + carry;
          limbs[i] = (u32)(value % BILLION);
          carry = (u32)(value / BILLION);
        }
        if (carry != 0) { limbs[--first] = carry; }
        exponent -= shift;
      }
    } else {
      first = last = point = 3;
      while (mantissa != 0) { limbs[--first] = (u32)(mantissa % BILLION); mantissa /= BILLION; }
      while (exponent < 0) {
        const int shift = exponent < -9 ? 9 : -exponent;
        const u32 mask = (1u << shift) - 1;
        const u32 unit = BILLION >> shift;
        u32 carry = 0;
        for (i = first; i < last; i++) {
          const u32 low = limbs[i] & mask;
          limbs[i] = (limbs[i] >> shift) + carry;
          carry = low * unit;
        }
        if (carry != 0) { limbs[last++] = carry; }
        while (first < last && limbs[first] == 0) { first++; }
        exponent += shift;
      }
    }
    for (i = first; i < last; i++) {
      u32 value = limbs[i];
      int k;
      for (k = 8; k >= 0; k--) { to[k] = (char)('0' + value % 10); value /= 10; }
      to += 9;
    }
    out->point = (point - first) * 9;
  }
  while (out->digits < to && *out->digits == '0') { out->digits++; out->point--; }
  while (to > out->digits && to[-1] == '0') { to--; }
  out->count = (int)(to - out->digits);
}

/* Keep `count` digits. A half goes to the even neighbour. */
static void roundTo(Decimal *d, i64 count) {
  char *digits = d->digits;
  int up;
  i64 i;
  if (count >= d->count) { return; }
  if (count < 0) {
    d->count = 0;
    return;
  }
  up = digits[count] > '5' || (digits[count] == '5'
    && (d->count > count + 1 || (count > 0 && ((digits[count - 1] - '0') & 1))));
  i = count;
  if (up) {
    while (i > 0 && digits[i - 1] == '9') { i--; }
    if (i > 0) {
      digits[i - 1]++;
    } else {
      *--d->digits = '1';
      d->point++;
      i = 1;
    }
  } else {
    while (i > 0 && digits[i - 1] == '0') { i--; }
  }
  d->count = (int)i;
}

static Real fromDouble(double value) {
  Real r;
  union { double d; u64 u; } bits = {value};
  const int stored = (int)(bits.u >> 52) & 0x7ff;
  r.mantissa = bits.u & ((1ul << 52) - 1);
  r.negative = (int)(bits.u >> 63);
  r.special = stored == 0x7ff ? (r.mantissa != 0 ? 2 : 1) : 0;
  r.wide = 0;
  r.lead = stored == 0 ? (r.mantissa == 0 ? 0 : -1022) : stored - 1023;
  r.exponent = (stored == 0 ? 1 : stored) - 1075;
  if (stored != 0) { r.mantissa |= 1ul << 52; }
  return r;
}

static Real fromLongDouble(long double value) {
  Real r;
  union { long double d; struct { u64 mantissa; u16 top; } u; } bits;
  int stored;
  bits.d = value;
  stored = bits.u.top & 0x7fff;
  r.mantissa = bits.u.mantissa;
  r.negative = bits.u.top >> 15;
  r.special = stored == 0x7fff ? (r.mantissa << 1 != 0 ? 2 : 1) : 0;
  r.wide = 1;
  r.exponent = (stored == 0 ? 1 : stored) - 16383 - 63;
  r.lead = r.mantissa == 0 ? 0 : r.exponent + 60;
  return r;
}

/* ---- Formatted output ---- */

typedef struct {
  File *file;     /* or NULL to write to `to` */
  char *to;
  u64 room;       /* for text and the final zero */
  u64 total;
  int failed;
  u32 waiting;    /* bytes in `hold`, which collects the output for a file without a buffer */
  u8 hold[512];
} Out;

static void sendHeld(Out *o) {
  if (o->waiting != 0 && !o->failed && put(o->file, o->hold, o->waiting) != o->waiting) { o->failed = 1; }
  o->waiting = 0;
}

static void emit(Out *o, const char *data, u64 size) {
  if (o->file == NULL) {
    if (o->total < o->room) {
      const u64 space = o->room - o->total;
      memcpy(o->to + o->total, data, size < space ? size : space);
    }
  } else if (o->failed) {
    /* Nothing follows after an error. */
  } else if (o->file->flags & UNBUFFERED) {
    if (size > sizeof(o->hold) - o->waiting) { sendHeld(o); }
    if (size > sizeof(o->hold)) {
      if (put(o->file, (const u8 *)data, size) != size) { o->failed = 1; }
    } else {
      memcpy(o->hold + o->waiting, data, size);
      o->waiting += (u32)size;
    }
  } else if (put(o->file, (const u8 *)data, size) != size) {
    o->failed = 1;
  }
  o->total += size;
}

static void pad(Out *o, char byte, i64 count) {
  char block[64];
  if (count <= 0) { return; }
  /* The rest only has to be counted once the result cannot be used any more. */
  if (o->total > INT_MAX || (o->file == NULL && o->total >= o->room)) {
    o->total += (u64)count;
    return;
  }
  memset(block, byte, sizeof(block));
  for (; count > 0; count -= 64) { emit(o, block, count < 64 ? (u64)count : 64); }
}

enum { MINUS = 1, PLUS = 2, BLANKS = 4, HASH = 8, ZEROS = 16 };
enum { SIZE_INT, SIZE_CHAR, SIZE_SHORT, SIZE_LONG, SIZE_REAL };

typedef struct {
  int flags;
  int size;
  i64 width;
  i64 precision;   /* -1 when absent */
  char kind;
  int argument;    /* the number of the argument, and of those for `*`, or 0 */
  int widthArgument;
  int precisionArgument;
} Spec;

/* Write `body` after `prefix`, filled up to the width. */
static void field(Out *o, const Spec *s, const char *prefix, u64 prefixSize, i64 zeros, const char *body, u64 size) {
  i64 fill = s->width - (i64)(prefixSize + size) - zeros;
  if (fill > 0 && (s->flags & (MINUS | ZEROS)) == ZEROS) {
    zeros += fill;
    fill = 0;
  }
  if (!(s->flags & MINUS)) { pad(o, ' ', fill); }
  if (prefixSize != 0) { emit(o, prefix, prefixSize); }
  pad(o, '0', zeros);
  emit(o, body, size);
  if (s->flags & MINUS) { pad(o, ' ', fill); }
}

static const char pairs[201] =
  "00010203040506070809101112131415161718192021222324252627282930313233343536373839404142434445464748"
  "49505152535455565758596061626364656667686970717273747576777879808182838485868788899091929394959697"
  "9899";

static void integer(Out *o, Spec *s, u64 value, int negative) {
  char text[72];
  char prefix[2];
  u64 prefixSize = 0;
  char *at = text + 72;
  i64 zeros = 0;
  u64 size;
  const char kind = s->kind;
  if (kind == 'x' || kind == 'X') {
    const char *digits = kind == 'x' ? "0123456789abcdef" : "0123456789ABCDEF";
    u64 left = value;
    for (; left != 0; left >>= 4) { *--at = digits[left & 15]; }
    if ((s->flags & HASH) && value != 0) { prefix[0] = '0'; prefix[1] = kind; prefixSize = 2; }
  } else if (kind == 'b' || kind == 'B') {
    u64 left = value;
    for (; left != 0; left >>= 1) { *--at = (char)('0' + (left & 1)); }
    if ((s->flags & HASH) && value != 0) { prefix[0] = '0'; prefix[1] = kind; prefixSize = 2; }
  } else if (kind == 'o') {
    u64 left = value;
    for (; left != 0; left >>= 3) { *--at = (char)('0' + (left & 7)); }
  } else {
    u64 left = value;
    while (left >= 100) {
      const u64 pair = left % 100;
      left /= 100;
      at -= 2;
      memcpy(at, pairs + 2 * pair, 2);
    }
    if (left >= 10) {
      at -= 2;
      memcpy(at, pairs + 2 * left, 2);
    } else if (left != 0) {
      *--at = (char)('0' + left);
    }
    if (negative) {
      prefix[prefixSize++] = '-';
    } else if (s->flags & PLUS) {
      prefix[prefixSize++] = '+';
    } else if (s->flags & BLANKS) {
      prefix[prefixSize++] = ' ';
    }
  }
  size = (u64)(text + 72 - at);
  if (s->precision >= 0) {
    zeros = s->precision - (i64)size;
    s->flags &= ~ZEROS;
  } else if (size == 0) {
    zeros = 1;
  }
  if (zeros < 0) { zeros = 0; }
  if (kind == 'o' && (s->flags & HASH) && zeros == 0) { zeros = 1; }
  field(o, s, prefix, prefixSize, zeros, at, size);
}

static void hexadecimal(Out *o, Spec *s, const Real *r, char *prefix, u64 prefixSize) {
  const int big = s->kind == 'A';
  const char *digits = big ? "0123456789ABCDEF" : "0123456789abcdef";
  const int all = r->wide ? 15 : 13;      /* digits after the point */
  u64 mantissa = r->mantissa;
  int exponent = r->lead;
  char text[24];
  char tail[8];
  u64 size = 0;
  u64 tailSize = 0;
  i64 zeros = 0;
  i64 fill;
  int count = all;
  u64 lead;
  prefix[prefixSize++] = '0';
  prefix[prefixSize++] = big ? 'X' : 'x';
  if (s->precision >= 0 && s->precision < all) {
    const int drop = 4 * (all - (int)s->precision);
    const u64 half = 1ul << (drop - 1);
    const u64 low = mantissa & ((half << 1) - 1);
    mantissa >>= drop;
    if (low > half || (low == half && (mantissa & 1))) { mantissa++; }
    count = (int)s->precision;
  } else if (s->precision < 0) {
    while (count > 0 && !(mantissa & 15)) { mantissa >>= 4; count--; }
  } else {
    zeros = s->precision - all;
  }
  lead = mantissa >> (4 * count);
  if (lead > 15) {
    lead = 1;
    exponent += 4;
  }
  text[size++] = digits[lead];
  if (count > 0 || zeros > 0 || (s->flags & HASH)) { text[size++] = '.'; }
  for (; count > 0; count--) { text[size++] = digits[(mantissa >> (4 * (count - 1))) & 15]; }
  tail[tailSize++] = big ? 'P' : 'p';
  tail[tailSize++] = exponent < 0 ? '-' : '+';
  if (exponent < 0) { exponent = -exponent; }
  {
    char number[6];
    int length = 0;
    do { number[length++] = (char)('0' + exponent % 10); exponent /= 10; } while (exponent != 0);
    while (length > 0) { tail[tailSize++] = number[--length]; }
  }
  fill = s->width - (i64)(prefixSize + size + tailSize) - zeros;
  if (!(s->flags & (MINUS | ZEROS))) { pad(o, ' ', fill); }
  emit(o, prefix, prefixSize);
  if ((s->flags & (MINUS | ZEROS)) == ZEROS) { pad(o, '0', fill); }
  emit(o, text, size);
  pad(o, '0', zeros);
  emit(o, tail, tailSize);
  if (s->flags & MINUS) { pad(o, ' ', fill); }
}

static void real(Out *o, Spec *s, const Real *r) {
  const int big = s->kind < 'a';
  char kind = (char)lower(s->kind);
  char prefix[4];
  u64 prefixSize = 0;
  char tail[8];
  u64 tailSize = 0;
  Decimal d;
  i64 precision = s->precision < 0 ? 6 : s->precision;
  i64 before;      /* digits before the point */
  i64 fill;
  i64 i;
  if (r->negative) {
    prefix[prefixSize++] = '-';
  } else if (s->flags & PLUS) {
    prefix[prefixSize++] = '+';
  } else if (s->flags & BLANKS) {
    prefix[prefixSize++] = ' ';
  }
  if (r->special) {
    s->flags &= ~ZEROS;
    field(o, s, prefix, prefixSize, 0, r->special == 1 ? (big ? "INF" : "inf") : (big ? "NAN" : "nan"), 3);
    return;
  }
  if (kind == 'a') {
    hexadecimal(o, s, r, prefix, prefixSize);
    return;
  }
  expand(r, &d);
  if (kind == 'g') {
    i64 exponent;
    if (precision == 0) { precision = 1; }
    roundTo(&d, precision);
    exponent = d.count == 0 ? 0 : d.point - 1;
    if (exponent < -4 || exponent >= precision) {
      kind = 'e';
      precision--;
      if (!(s->flags & HASH)) { precision = d.count == 0 ? 0 : d.count - 1; }
    } else {
      kind = 'f';
      precision -= 1 + exponent;
      if (!(s->flags & HASH)) { precision = d.count > d.point ? d.count - d.point : 0; }
    }
  } else if (kind == 'e') {
    roundTo(&d, precision + 1);
  } else {
    roundTo(&d, (i64)d.point + precision);
    if (d.count == 0) { d.point = 0; }
  }
  if (kind == 'e') {
    int exponent = d.count == 0 ? 0 : d.point - 1;
    tail[tailSize++] = big ? 'E' : 'e';
    tail[tailSize++] = exponent < 0 ? '-' : '+';
    if (exponent < 0) { exponent = -exponent; }
    if (exponent >= 1000) { tail[tailSize++] = (char)('0' + exponent / 1000); }
    if (exponent >= 100) { tail[tailSize++] = (char)('0' + exponent / 100 % 10); }
    memcpy(tail + tailSize, pairs + 2 * (exponent % 100), 2);
    tailSize += 2;
    d.point = 1;
  }
  before = d.point > 0 ? d.point : 1;
  fill = s->width - (i64)(prefixSize + tailSize) - before - (precision > 0 || (s->flags & HASH) ? 1 : 0) - precision;
  if (!(s->flags & (MINUS | ZEROS))) { pad(o, ' ', fill); }
  if (prefixSize != 0) { emit(o, prefix, prefixSize); }
  if ((s->flags & (MINUS | ZEROS)) == ZEROS) { pad(o, '0', fill); }
  if (d.point <= 0 || d.count == 0) {
    emit(o, "0", 1);
    if (d.count == 0) { pad(o, '0', before - 1); }
  } else {
    const i64 have = d.count < before ? d.count : before;
    emit(o, d.digits, (u64)have);
    pad(o, '0', before - have);
  }
  if (precision > 0 || (s->flags & HASH)) { emit(o, ".", 1); }
  if (precision > 0) {
    i64 left = precision;
    i64 from = d.point > 0 ? d.point : 0;
    if (d.point < 0 && d.count != 0) {
      i = -(i64)d.point < left ? -(i64)d.point : left;
      pad(o, '0', i);
      left -= i;
    }
    i = d.count - from;
    if (i > left) { i = left; }
    if (i > 0) {
      emit(o, d.digits + from, (u64)i);
      left -= i;
    }
    pad(o, '0', left);
  }
  if (tailSize != 0) { emit(o, tail, tailSize); }
  if (s->flags & MINUS) { pad(o, ' ', fill); }
}

/* Read a number, which stops growing before it could overflow. */
static i64 number(const char **at) {
  i64 value = 0;
  while (**at >= '0' && **at <= '9') {
    if (value <= INT_MAX) { value = value * 10 + (**at - '0'); }
    ++*at;
  }
  return value;
}

/* Read what follows a `%`. A `*` leaves the width or the precision at -2. */
static const char *readSpec(const char *at, Spec *s) {
  const char *start = at;
  s->flags = 0;
  s->size = SIZE_INT;
  s->width = 0;
  s->precision = -1;
  s->argument = s->widthArgument = s->precisionArgument = 0;
  if (*at >= '1' && *at <= '9') {
    const i64 value = number(&at);
    if (*at == '$') {
      s->argument = value > INT_MAX ? INT_MAX : (int)value;
      at++;
    } else {
      at = start;
    }
  }
  for (;; at++) {
    if (*at == '-') {
      s->flags |= MINUS;
    } else if (*at == '+') {
      s->flags |= PLUS;
    } else if (*at == ' ') {
      s->flags |= BLANKS;
    } else if (*at == '#') {
      s->flags |= HASH;
    } else if (*at == '0') {
      s->flags |= ZEROS;
    } else if (*at != '\'' && *at != 'I') { /* neither changes anything in the "C" locale */
      break;
    }
  }
  if (*at == '*') {
    at++;
    s->width = -2;
    if (*at >= '0' && *at <= '9') {
      s->widthArgument = (int)number(&at);
      if (*at == '$') { at++; }
    }
  } else {
    s->width = number(&at);
  }
  if (*at == '.') {
    at++;
    if (*at == '*') {
      at++;
      s->precision = -2;
      if (*at >= '0' && *at <= '9') {
        s->precisionArgument = (int)number(&at);
        if (*at == '$') { at++; }
      }
    } else {
      s->precision = number(&at);
    }
  }
  for (;; at++) {
    if (*at == 'h') {
      s->size = s->size == SIZE_SHORT ? SIZE_CHAR : SIZE_SHORT;
    } else if (*at == 'l') {
      s->size = SIZE_LONG;
    } else if (*at == 'j' || *at == 'z' || *at == 't' || *at == 'Z') {
      s->size = SIZE_LONG;
    } else if (*at == 'L' || *at == 'q') {
      s->size = SIZE_REAL;
    } else {
      break;
    }
  }
  s->kind = *at;
  if (*at == 0) { return at; }
  return at + 1;
}

/* An argument of any type. */
typedef union {
  i64 integer;
  double real;
  long double wide;
} Value;

enum { TAKE_NOTHING, TAKE_INT, TAKE_LONG, TAKE_DOUBLE, TAKE_LONG_DOUBLE };

static int argumentType(const Spec *s) {
  switch (s->kind) {
    case 'd': case 'i': case 'u': case 'x': case 'X': case 'o': case 'b': case 'B':
      return s->size >= SIZE_LONG ? TAKE_LONG : TAKE_INT;
    case 'c': case 'C':
      return TAKE_INT;
    case 's': case 'S': case 'p': case 'n':
      return TAKE_LONG;
    case 'e': case 'E': case 'f': case 'F': case 'g': case 'G': case 'a': case 'A':
      return s->size == SIZE_REAL ? TAKE_LONG_DOUBLE : TAKE_DOUBLE;
    default:
      return TAKE_NOTHING;
  }
}

typedef struct { va_list list; } Arguments;

static Value take(Arguments *a, int type) {
  Value v;
  v.integer = 0;
  if (type == TAKE_INT) {
    v.integer = va_arg(a->list, int);
  } else if (type == TAKE_LONG) {
    v.integer = va_arg(a->list, i64);
  } else if (type == TAKE_DOUBLE) {
    v.real = va_arg(a->list, double);
  } else if (type == TAKE_LONG_DOUBLE) {
    v.wide = va_arg(a->list, long double);
  }
  return v;
}

/* Collect the arguments of a format such as "%2$s %1$s", for which all types have to be known. */
static Value *numbered(const char *format, Arguments *a, int *count) {
  Value *values;
  u8 *types;
  Spec s;
  const char *at = format;
  int most = 0;
  int i;
  int pass;
  *count = 0;
  for (pass = 0; pass < 2; pass++) {
    if (pass == 1) {
      if (most > 4096) {
        errno = EINVAL;
        return NULL;
      }
      values = calloc((u64)most + 1, sizeof(Value) + 1);
      if (values == NULL) { return NULL; }
      types = (u8 *)(values + most + 1);
    }
    for (at = strchrnul(format, '%'); *at != 0; at = strchrnul(at, '%')) {
      at = readSpec(at + 1, &s);
      if (pass == 0) {
        if (s.argument > most) { most = s.argument; }
        if (s.widthArgument > most) { most = s.widthArgument; }
        if (s.precisionArgument > most) { most = s.precisionArgument; }
      } else {
        const int type = argumentType(&s);
        if (type != TAKE_NOTHING) { types[s.argument] = (u8)type; }
        if (s.widthArgument != 0) { types[s.widthArgument] = TAKE_INT; }
        if (s.precisionArgument != 0) { types[s.precisionArgument] = TAKE_INT; }
      }
    }
  }
  for (i = 1; i <= most; i++) { values[i] = take(a, types[i] == TAKE_NOTHING ? TAKE_INT : types[i]); }
  *count = most;
  return values;
}

static int usesNumbers(const char *format) {
  const char *at = strchrnul(format, '%');
  Spec s;
  while (*at != 0) {
    at = readSpec(at + 1, &s);
    if (s.argument != 0) { return 1; }
    if (s.kind != '%') { return 0; }
    at = strchrnul(at, '%');
  }
  return 0;
}

static int format(Out *o, const char *at, va_list list) {
  Arguments a;
  Value *values = NULL;
  int count = 0;
  int result = 0;
  const int error = errno;
  va_copy(a.list, list);
  if (usesNumbers(at)) {
    values = numbered(at, &a, &count);
    if (values == NULL) { result = -1; }
  }
  while (result == 0 && *at != 0) {
    Spec s;
    Value v;
    const char *start = at;
    int type;
    at = strchrnul(at, '%');
    if (at != start) { emit(o, start, (u64)(at - start)); }
    if (o->total > INT_MAX || *at == 0) { break; }
    start = at;
    at = readSpec(at + 1, &s);
    if (s.width == -2) {
      s.width = values != NULL ? (int)values[s.widthArgument].integer : va_arg(a.list, int);
      if (s.width < 0) {
        s.width = -s.width;
        s.flags |= MINUS;
      }
    }
    if (s.precision == -2) {
      s.precision = values != NULL ? (int)values[s.precisionArgument].integer : va_arg(a.list, int);
      if (s.precision < 0) { s.precision = -1; }
    }
    if (s.width > INT_MAX || s.precision > INT_MAX) {
      errno = EOVERFLOW;
      result = -1;
      break;
    }
    type = argumentType(&s);
    v = values != NULL ? values[s.argument] : take(&a, type);
    switch (s.kind) {
      case 'd': case 'i': {
        i64 value = v.integer;
        if (s.size == SIZE_INT) { value = (int)value; }
        if (s.size == SIZE_SHORT) { value = (short)value; }
        if (s.size == SIZE_CHAR) { value = (signed char)value; }
        integer(o, &s, value < 0 ? -(u64)value : (u64)value, value < 0);
        break;
      }
      case 'u': case 'x': case 'X': case 'o': case 'b': case 'B': {
        u64 value = (u64)v.integer;
        if (s.size == SIZE_INT) { value = (u32)value; }
        if (s.size == SIZE_SHORT) { value = (u16)value; }
        if (s.size == SIZE_CHAR) { value = (u8)value; }
        s.flags &= ~(PLUS | BLANKS);
        integer(o, &s, value, 0);
        break;
      }
      case 'c': case 'C': {
        const char byte = (char)v.integer;
        if ((s.size == SIZE_LONG || s.kind == 'C') && (u32)v.integer > 127) {
          errno = EILSEQ;
          result = -1;
          break;
        }
        s.flags &= ~ZEROS;
        field(o, &s, "", 0, 0, &byte, 1);
        break;
      }
      case 's': case 'S': {
        const char *text = (const char *)v.integer;
        s.flags &= ~ZEROS;
        if (text == NULL) {
          field(o, &s, "", 0, 0, "(null)", s.precision < 0 || s.precision >= 6 ? 6 : 0);
        } else if (s.size == SIZE_LONG || s.kind == 'S') {
          const int *wide = (const int *)text;
          i64 length = 0;
          i64 i;
          i64 fill;
          while ((s.precision < 0 || length < s.precision) && wide[length] != 0) {
            if ((u32)wide[length] > 127) {
              errno = EILSEQ;
              result = -1;
              break;
            }
            length++;
          }
          if (result != 0) { break; }
          fill = s.width - length;
          if (!(s.flags & MINUS)) { pad(o, ' ', fill); }
          for (i = 0; i < length; i++) {
            const char byte = (char)wide[i];
            emit(o, &byte, 1);
          }
          if (s.flags & MINUS) { pad(o, ' ', fill); }
        } else {
          field(o, &s, "", 0, 0, text, s.precision < 0 ? strlen(text) : strnlen(text, (u64)s.precision));
        }
        break;
      }
      case 'm': {
        const char *text = strerror(error);
        s.flags &= ~ZEROS;
        field(o, &s, "", 0, 0, text, s.precision < 0 ? strlen(text) : strnlen(text, (u64)s.precision));
        break;
      }
      case 'p':
        if (v.integer == 0) {
          s.flags &= ~ZEROS;
          field(o, &s, "", 0, 0, "(nil)", 5);
        } else {
          char sign = s.flags & PLUS ? '+' : ' ';
          s.kind = 'x';
          s.flags |= HASH;
          if (s.flags & (PLUS | BLANKS)) {
            /* Unlike `%x`, this shows a sign. */
            char text[24];
            int length = 0;
            i64 zeros;
            int shift = 60;
            while (((u64)v.integer >> shift) == 0) { shift -= 4; }
            for (; shift >= 0; shift -= 4) { text[length++] = "0123456789abcdef"[((u64)v.integer >> shift) & 15]; }
            zeros = s.precision > length ? s.precision - length : 0;
            if (s.precision >= 0) { s.flags &= ~ZEROS; }
            {
              const char prefix[3] = {sign, '0', 'x'};
              field(o, &s, prefix, 3, zeros, text, (u64)length);
            }
          } else {
            integer(o, &s, (u64)v.integer, 0);
          }
        }
        break;
      case 'n':
        if (s.size == SIZE_INT) { *(int *)v.integer = (int)o->total; }
        if (s.size == SIZE_SHORT) { *(short *)v.integer = (short)o->total; }
        if (s.size == SIZE_CHAR) { *(signed char *)v.integer = (signed char)o->total; }
        if (s.size >= SIZE_LONG) { *(i64 *)v.integer = (i64)o->total; }
        break;
      case 'e': case 'E': case 'f': case 'F': case 'g': case 'G': case 'a': case 'A': {
        const Real r = s.size == SIZE_REAL ? fromLongDouble(v.wide) : fromDouble(v.real);
        real(o, &s, &r);
        break;
      }
      case '%':
        emit(o, "%", 1);
        break;
      case 0:
        errno = EINVAL;
        result = -1;
        break;
      default:
        /* Not a conversion: show it as it is. */
        emit(o, start, (u64)(at - start));
        break;
    }
    if (o->total > INT_MAX) { break; }
  }
  va_end(a.list);
  if (values != NULL) { free(values); }
  if (o->file != NULL) { sendHeld(o); }
  if (result == 0 && o->total > INT_MAX) {
    errno = EOVERFLOW;
    result = -1;
  }
  return result != 0 || o->failed ? -1 : (int)o->total;
}

int vfprintf(File *f, const char *text, va_list list) {
  Out o;
  if (startWriting(f) != 0) { return -1; }
  o.file = f;
  o.to = NULL;
  o.room = o.total = 0;
  o.failed = 0;
  o.waiting = 0;
  return format(&o, text, list);
}

int vsnprintf(char *to, u64 size, const char *text, va_list list) {
  Out o;
  int result;
  o.file = NULL;
  o.to = to;
  o.room = size == 0 ? 0 : size - 1;
  o.total = 0;
  o.failed = 0;
  o.waiting = 0;
  result = format(&o, text, list);
  if (size != 0) { to[o.total < o.room ? o.total : o.room] = 0; }
  return result;
}

int vsprintf(char *to, const char *text, va_list list) { return vsnprintf(to, ~(u64)to, text, list); }
int vprintf(const char *text, va_list list) { return vfprintf(stdout, text, list); }

int vdprintf(int fd, const char *text, va_list list) {
  File f = {.flags = NO_READS | KNOWN, .fd = fd};
  u8 space[1024];
  int result;
  useBuffer(&f, space, sizeof(space));
  result = vfprintf(&f, text, list);
  return flushOut(&f) != 0 ? -1 : result;
}

int vasprintf(char **out, const char *text, va_list list) {
  va_list again;
  int size;
  char *block;
  va_copy(again, list);
  size = vsnprintf(NULL, 0, text, again);
  va_end(again);
  if (size < 0) { return -1; }
  block = malloc((u64)size + 1);
  if (block == NULL) { return -1; }
  *out = block;
  return vsnprintf(block, (u64)size + 1, text, list);
}

#define FORWARD(call) \
  int result; \
  va_list list; \
  va_start(list, text); \
  result = call; \
  va_end(list); \
  return result

int printf(const char *text, ...) { FORWARD(vfprintf(stdout, text, list)); }
int fprintf(File *f, const char *text, ...) { FORWARD(vfprintf(f, text, list)); }
int dprintf(int fd, const char *text, ...) { FORWARD(vdprintf(fd, text, list)); }
int sprintf(char *to, const char *text, ...) { FORWARD(vsprintf(to, text, list)); }
int snprintf(char *to, u64 size, const char *text, ...) { FORWARD(vsnprintf(to, size, text, list)); }
int asprintf(char **out, const char *text, ...) { FORWARD(vasprintf(out, text, list)); }

void perror(const char *text) {
  const char *message = strerror(errno);
  if (text != NULL && *text != 0) {
    fprintf(stderr, "%s: %s\n", text, message);
  } else {
    fprintf(stderr, "%s\n", message);
  }
}

/* ---- The end of the program ---- */

typedef struct Exit {
  struct Exit *next;
  void (*call)(void *with, int status);
  void *with;
} Exit;

HIDDEN extern void (*__fini_array_start[])(void);
HIDDEN extern void (*__fini_array_end[])(void);
HIDDEN void *__dso_handle = &__dso_handle;
static Exit *exits;
static Exit firstExits[32];
static int exitCount;

static int addExit(void (*call)(void *with, int status), void *with) {
  Exit *e = exitCount < 32 ? &firstExits[exitCount++] : malloc(sizeof(Exit));
  if (e == NULL) { return -1; }
  e->call = call;
  e->with = with;
  e->next = exits;
  exits = e;
  return 0;
}

/* The linker makes `atexit` from this. */
int __cxa_atexit(void (*call)(void *with), void *with, void *object) {
  (void)object;
  return addExit((void (*)(void *, int))(void *)call, with);
}

static void callWithStatus(void *with, int status) {
  void **both = with;
  ((void (*)(int, void *))both[0])(status, both[1]);
}

int on_exit(void (*call)(int status, void *with), void *with) {
  void **both = malloc(2 * sizeof(void *));
  if (both == NULL) { return -1; }
  both[0] = (void *)call;
  both[1] = with;
  return addExit(callWithStatus, both);
}

void exit(int status) {
  static int finished;
  void (**each)(void);
  File *f;
  while (exits != NULL) {
    Exit *e = exits;
    exits = e->next;
    e->call(e->with, status);
  }
  if (!finished) {
    finished = 1;
    for (each = __fini_array_end; each > __fini_array_start;) { (*--each)(); }
  }
  fflush(NULL);
  /* A program that shares the file goes on where this one stopped reading. */
  dropAhead(&standard[0]);
  for (f = files; f != NULL; f = f->next) { dropAhead(f); }
  _exit(status);
}

/* `start.c` ends the program with this when it is there. */
HIDDEN void __silk_rt_exit(int status) { exit(status); }

void __assert_fail(const char *what, const char *file, u32 line, const char *function) {
  const char *name = strrchr(__silk_rt_program, '/');
  name = name == NULL ? __silk_rt_program : name + 1;
  fprintf(stderr, "%s%s%s:%u: %s%sAssertion `%s' failed.\n", name, *name != 0 ? ": " : "", file, line,
    function != NULL ? function : "", function != NULL ? ": " : "", what);
  abort();
}
