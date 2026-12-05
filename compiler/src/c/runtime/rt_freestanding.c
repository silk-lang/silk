/*
 * Silk C Runtime Support Library: Freestanding C23 Subset (`LIB-F`, §9.15)
 *
 * Supplies the required freestanding parts of `<string.h>`, `<stdlib.h>`, `<math.h>`,
 * and `<fenv.h>` for targets without a hosted C library (e.g. `wasm32-unknown-unknown`,
 * bare-metal freestanding builds).
 *
 * Uses `SILK_RT_PREFIX(name)` so differential tests can link directly alongside host libc.
 * Compiles cleanly with `-std=c11 -nostdinc -I compiler/headers/c -Wall -Wextra -Werror -pedantic-errors`.
 */

#include <fenv.h>
#include <limits.h>
#include <math.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifndef SILK_RT_PREFIX
#define SILK_RT_PREFIX(name) name
#endif

/* ============================================================================
 * Freestanding <string.h>
 * ============================================================================ */

void *SILK_RT_PREFIX(memcpy)(void *restrict dst, const void *restrict src, size_t n) {
  unsigned char *d = (unsigned char *)dst;
  const unsigned char *s = (const unsigned char *)src;
  for (size_t i = 0; i < n; i++) {
    d[i] = s[i];
  }
  return dst;
}

void *SILK_RT_PREFIX(memmove)(void *dst, const void *src, size_t n) {
  unsigned char *d = (unsigned char *)dst;
  const unsigned char *s = (const unsigned char *)src;
  if (d == s || n == 0u) {
    return dst;
  }
  if ((uintptr_t)d < (uintptr_t)s) {
    for (size_t i = 0; i < n; i++) {
      d[i] = s[i];
    }
  } else {
    for (size_t i = n; i > 0u; i--) {
      d[i - 1u] = s[i - 1u];
    }
  }
  return dst;
}

void *SILK_RT_PREFIX(memset)(void *dst, int c, size_t n) {
  unsigned char *d = (unsigned char *)dst;
  unsigned char v = (unsigned char)c;
  for (size_t i = 0; i < n; i++) {
    d[i] = v;
  }
  return dst;
}

int SILK_RT_PREFIX(memcmp)(const void *lhs, const void *rhs, size_t n) {
  const unsigned char *a = (const unsigned char *)lhs;
  const unsigned char *b = (const unsigned char *)rhs;
  for (size_t i = 0; i < n; i++) {
    if (a[i] != b[i]) {
      return (int)a[i] - (int)b[i];
    }
  }
  return 0;
}

void *SILK_RT_PREFIX(memchr)(const void *ptr, int c, size_t n) {
  const unsigned char *p = (const unsigned char *)ptr;
  unsigned char target = (unsigned char)c;
  for (size_t i = 0; i < n; i++) {
    if (p[i] == target) {
      return (void *)(p + i);
    }
  }
  return NULL;
}

size_t SILK_RT_PREFIX(strlen)(const char *s) {
  size_t n = 0;
  while (s[n] != '\0') {
    n++;
  }
  return n;
}

int SILK_RT_PREFIX(strcmp)(const char *lhs, const char *rhs) {
  const unsigned char *a = (const unsigned char *)lhs;
  const unsigned char *b = (const unsigned char *)rhs;
  while (*a != '\0' && *a == *b) {
    a++;
    b++;
  }
  return (int)*a - (int)*b;
}

int SILK_RT_PREFIX(strncmp)(const char *lhs, const char *rhs, size_t n) {
  const unsigned char *a = (const unsigned char *)lhs;
  const unsigned char *b = (const unsigned char *)rhs;
  for (size_t i = 0; i < n; i++) {
    if (a[i] != b[i] || a[i] == '\0') {
      return (int)a[i] - (int)b[i];
    }
  }
  return 0;
}

char *SILK_RT_PREFIX(strcpy)(char *restrict dst, const char *restrict src) {
  char *out = dst;
  while ((*dst++ = *src++) != '\0') {
  }
  return out;
}

char *SILK_RT_PREFIX(strncpy)(char *restrict dst, const char *restrict src, size_t n) {
  size_t i = 0;
  for (; i < n && src[i] != '\0'; i++) {
    dst[i] = src[i];
  }
  for (; i < n; i++) {
    dst[i] = '\0';
  }
  return dst;
}

char *SILK_RT_PREFIX(strcat)(char *restrict dst, const char *restrict src) {
  char *out = dst;
  while (*dst != '\0') {
    dst++;
  }
  while ((*dst++ = *src++) != '\0') {
  }
  return out;
}

char *SILK_RT_PREFIX(strncat)(char *restrict dst, const char *restrict src, size_t n) {
  char *out = dst;
  while (*dst != '\0') {
    dst++;
  }
  size_t i = 0;
  for (; i < n && src[i] != '\0'; i++) {
    dst[i] = src[i];
  }
  dst[i] = '\0';
  return out;
}

char *SILK_RT_PREFIX(strchr)(const char *s, int c) {
  char ch = (char)c;
  for (;; s++) {
    if (*s == ch) {
      return (char *)s;
    }
    if (*s == '\0') {
      return NULL;
    }
  }
}

char *SILK_RT_PREFIX(strrchr)(const char *s, int c) {
  char ch = (char)c;
  const char *last = NULL;
  for (;; s++) {
    if (*s == ch) {
      last = s;
    }
    if (*s == '\0') {
      return (char *)last;
    }
  }
}

char *SILK_RT_PREFIX(strstr)(const char *haystack, const char *needle) {
  if (*needle == '\0') {
    return (char *)haystack;
  }
  for (const char *h = haystack; *h != '\0'; h++) {
    const char *a = h;
    const char *b = needle;
    while (*a != '\0' && *b != '\0' && *a == *b) {
      a++;
      b++;
    }
    if (*b == '\0') {
      return (char *)h;
    }
  }
  return NULL;
}

size_t SILK_RT_PREFIX(strcspn)(const char *s, const char *reject) {
  size_t i = 0;
  for (; s[i] != '\0'; i++) {
    for (size_t j = 0; reject[j] != '\0'; j++) {
      if (s[i] == reject[j]) {
        return i;
      }
    }
  }
  return i;
}

size_t SILK_RT_PREFIX(strspn)(const char *s, const char *accept) {
  size_t i = 0;
  for (; s[i] != '\0'; i++) {
    bool found = false;
    for (size_t j = 0; accept[j] != '\0'; j++) {
      if (s[i] == accept[j]) {
        found = true;
        break;
      }
    }
    if (!found) {
      return i;
    }
  }
  return i;
}

char *SILK_RT_PREFIX(strpbrk)(const char *s, const char *accept) {
  for (; *s != '\0'; s++) {
    for (size_t j = 0; accept[j] != '\0'; j++) {
      if (*s == accept[j]) {
        return (char *)s;
      }
    }
  }
  return NULL;
}

/* ============================================================================
 * Freestanding <stdlib.h> integer arithmetic & string-to-int conversions
 * ============================================================================ */

#ifndef SILK_RT_HAS_STDLIB_DIV_T
typedef struct { int quot; int rem; } silk_div_t;
typedef struct { long quot; long rem; } silk_ldiv_t;
typedef struct { long long quot; long long rem; } silk_lldiv_t;
#endif

int SILK_RT_PREFIX(abs)(int x) { return x < 0 ? -x : x; }
long SILK_RT_PREFIX(labs)(long x) { return x < 0L ? -x : x; }
long long SILK_RT_PREFIX(llabs)(long long x) { return x < 0LL ? -x : x; }

silk_div_t SILK_RT_PREFIX(div)(int num, int den) {
  silk_div_t r;
  r.quot = num / den;
  r.rem = num % den;
  return r;
}

silk_ldiv_t SILK_RT_PREFIX(ldiv)(long num, long den) {
  silk_ldiv_t r;
  r.quot = num / den;
  r.rem = num % den;
  return r;
}

silk_lldiv_t SILK_RT_PREFIX(lldiv)(long long num, long long den) {
  silk_lldiv_t r;
  r.quot = num / den;
  r.rem = num % den;
  return r;
}

static bool silk_isspace_ascii(unsigned char c) {
  return c == ' ' || c == '\t' || c == '\n' || c == '\r' || c == '\v' || c == '\f';
}

static int silk_digit_val(unsigned char c) {
  if (c >= '0' && c <= '9') { return (int)(c - '0'); }
  if (c >= 'a' && c <= 'z') { return (int)(c - 'a') + 10; }
  if (c >= 'A' && c <= 'Z') { return (int)(c - 'A') + 10; }
  return -1;
}

static unsigned long long silk_parse_uint(const char *nptr, char **endptr, int base,
                                          bool is_signed, unsigned long long pos_max,
                                          unsigned long long neg_abs_max, bool *out_neg,
                                          bool *out_overflow) {
  const char *p = nptr;
  while (silk_isspace_ascii((unsigned char)*p)) {
    p++;
  }
  bool neg = false;
  if (*p == '+') {
    p++;
  } else if (*p == '-') {
    neg = true;
    p++;
  }
  if (base != 0 && (base < 2 || base > 36)) {
    if (endptr != NULL) { *endptr = (char *)nptr; }
    *out_neg = false;
    *out_overflow = false;
    return 0ULL;
  }
  if (base == 0) {
    if (p[0] == '0' && (p[1] == 'x' || p[1] == 'X') && silk_digit_val((unsigned char)p[2]) >= 0 &&
        silk_digit_val((unsigned char)p[2]) < 16) {
      base = 16;
      p += 2;
    } else if (p[0] == '0' && (p[1] == 'b' || p[1] == 'B') &&
               (p[2] == '0' || p[2] == '1')) {
      base = 2;
      p += 2;
    } else if (p[0] == '0') {
      base = 8;
    } else {
      base = 10;
    }
  } else if (base == 16 && p[0] == '0' && (p[1] == 'x' || p[1] == 'X') &&
             silk_digit_val((unsigned char)p[2]) >= 0 &&
             silk_digit_val((unsigned char)p[2]) < 16) {
    p += 2;
  } else if (base == 2 && p[0] == '0' && (p[1] == 'b' || p[1] == 'B') &&
             (p[2] == '0' || p[2] == '1')) {
    p += 2;
  }

  unsigned long long limit = (is_signed && neg) ? neg_abs_max : pos_max;
  unsigned long long cutoff = limit / (unsigned long long)base;
  unsigned long long cutlim = limit % (unsigned long long)base;
  unsigned long long acc = 0ULL;
  bool any = false;
  bool overflow = false;

  for (;; p++) {
    int d = silk_digit_val((unsigned char)*p);
    if (d < 0 || d >= base) {
      break;
    }
    any = true;
    if (overflow || acc > cutoff || (acc == cutoff && (unsigned long long)d > cutlim)) {
      overflow = true;
    } else {
      acc = acc * (unsigned long long)base + (unsigned long long)d;
    }
  }

  if (endptr != NULL) {
    *endptr = (char *)(any ? p : nptr);
  }
  *out_neg = neg;
  *out_overflow = overflow;
  return acc;
}

long SILK_RT_PREFIX(strtol)(const char *restrict nptr, char **restrict endptr, int base) {
  bool neg = false, ov = false;
  unsigned long long pos_max = (unsigned long long)LONG_MAX;
  unsigned long long neg_abs = pos_max + 1ULL;
  unsigned long long acc = silk_parse_uint(nptr, endptr, base, true, pos_max, neg_abs, &neg, &ov);
  if (ov) { return neg ? LONG_MIN : LONG_MAX; }
  if (neg) {
    if (acc == neg_abs) { return LONG_MIN; }
    return -(long)acc;
  }
  return (long)acc;
}

unsigned long SILK_RT_PREFIX(strtoul)(const char *restrict nptr, char **restrict endptr, int base) {
  bool neg = false, ov = false;
  unsigned long long acc = silk_parse_uint(nptr, endptr, base, false, (unsigned long long)ULONG_MAX,
                                           (unsigned long long)ULONG_MAX, &neg, &ov);
  if (ov) { return ULONG_MAX; }
  unsigned long v = (unsigned long)acc;
  return neg ? (0UL - v) : v;
}

long long SILK_RT_PREFIX(strtoll)(const char *restrict nptr, char **restrict endptr, int base) {
  bool neg = false, ov = false;
  unsigned long long pos_max = (unsigned long long)LLONG_MAX;
  unsigned long long neg_abs = pos_max + 1ULL;
  unsigned long long acc = silk_parse_uint(nptr, endptr, base, true, pos_max, neg_abs, &neg, &ov);
  if (ov) { return neg ? LLONG_MIN : LLONG_MAX; }
  if (neg) {
    if (acc == neg_abs) { return LLONG_MIN; }
    return -(long long)acc;
  }
  return (long long)acc;
}

unsigned long long SILK_RT_PREFIX(strtoull)(const char *restrict nptr, char **restrict endptr, int base) {
  bool neg = false, ov = false;
  unsigned long long acc = silk_parse_uint(nptr, endptr, base, false, ULLONG_MAX, ULLONG_MAX, &neg, &ov);
  if (ov) { return ULLONG_MAX; }
  return neg ? (0ULL - acc) : acc;
}

/* ============================================================================
 * Freestanding <math.h> core helpers
 * ============================================================================ */

static uint32_t silk_f32_to_bits(float x) {
  uint32_t u;
  SILK_RT_PREFIX(memcpy)(&u, &x, 4u);
  return u;
}

static float silk_bits_to_f32(uint32_t u) {
  float x;
  SILK_RT_PREFIX(memcpy)(&x, &u, 4u);
  return x;
}

static uint64_t silk_f64_to_bits(double x) {
  uint64_t u;
  SILK_RT_PREFIX(memcpy)(&u, &x, 8u);
  return u;
}

static double silk_bits_to_f64(uint64_t u) {
  double x;
  SILK_RT_PREFIX(memcpy)(&x, &u, 8u);
  return x;
}

float SILK_RT_PREFIX(fabsf)(float x) {
  return silk_bits_to_f32(silk_f32_to_bits(x) & 0x7FFFFFFFu);
}

double SILK_RT_PREFIX(fabs)(double x) {
  return silk_bits_to_f64(silk_f64_to_bits(x) & 0x7FFFFFFFFFFFFFFFULL);
}

long double SILK_RT_PREFIX(fabsl)(long double x) {
  return __builtin_fabsl(x);
}

float SILK_RT_PREFIX(copysignf)(float x, float y) {
  uint32_t bx = silk_f32_to_bits(x) & 0x7FFFFFFFu;
  uint32_t by = silk_f32_to_bits(y) & 0x80000000u;
  return silk_bits_to_f32(bx | by);
}

double SILK_RT_PREFIX(copysign)(double x, double y) {
  uint64_t bx = silk_f64_to_bits(x) & 0x7FFFFFFFFFFFFFFFULL;
  uint64_t by = silk_f64_to_bits(y) & 0x8000000000000000ULL;
  return silk_bits_to_f64(bx | by);
}

long double SILK_RT_PREFIX(copysignl)(long double x, long double y) {
  return __builtin_copysignl(x, y);
}

double SILK_RT_PREFIX(fmax)(double x, double y) {
  if (__builtin_isnan(x)) { return y; }
  if (__builtin_isnan(y)) { return x; }
  if (x == 0.0 && y == 0.0) { return __builtin_signbit(x) ? y : x; }
  return x >= y ? x : y;
}

float SILK_RT_PREFIX(fmaxf)(float x, float y) {
  if (__builtin_isnan(x)) { return y; }
  if (__builtin_isnan(y)) { return x; }
  if (x == 0.0f && y == 0.0f) { return __builtin_signbit(x) ? y : x; }
  return x >= y ? x : y;
}

double SILK_RT_PREFIX(fmin)(double x, double y) {
  if (__builtin_isnan(x)) { return y; }
  if (__builtin_isnan(y)) { return x; }
  if (x == 0.0 && y == 0.0) { return __builtin_signbit(x) ? x : y; }
  return x <= y ? x : y;
}

float SILK_RT_PREFIX(fminf)(float x, float y) {
  if (__builtin_isnan(x)) { return y; }
  if (__builtin_isnan(y)) { return x; }
  if (x == 0.0f && y == 0.0f) { return __builtin_signbit(x) ? x : y; }
  return x <= y ? x : y;
}

double SILK_RT_PREFIX(trunc)(double x) {
  uint64_t u = silk_f64_to_bits(x);
  int exp = (int)((u >> 52) & 0x7FFu) - 1023;
  if (exp < 0) {
    return silk_bits_to_f64(u & 0x8000000000000000ULL);
  }
  if (exp >= 52) {
    return x;
  }
  uint64_t mask = (1ULL << (52 - exp)) - 1ULL;
  return silk_bits_to_f64(u & ~mask);
}

float SILK_RT_PREFIX(truncf)(float x) {
  uint32_t u = silk_f32_to_bits(x);
  int exp = (int)((u >> 23) & 0xFFu) - 127;
  if (exp < 0) {
    return silk_bits_to_f32(u & 0x80000000u);
  }
  if (exp >= 23) {
    return x;
  }
  uint32_t mask = (1u << (23 - exp)) - 1u;
  return silk_bits_to_f32(u & ~mask);
}

double SILK_RT_PREFIX(floor)(double x) {
  double t = SILK_RT_PREFIX(trunc)(x);
  if (t != x && x < 0.0) {
    return t - 1.0;
  }
  return t;
}

float SILK_RT_PREFIX(floorf)(float x) {
  float t = SILK_RT_PREFIX(truncf)(x);
  if (t != x && x < 0.0f) {
    return t - 1.0f;
  }
  return t;
}

double SILK_RT_PREFIX(ceil)(double x) {
  double t = SILK_RT_PREFIX(trunc)(x);
  if (t != x && x > 0.0) {
    return t + 1.0;
  }
  return t;
}

float SILK_RT_PREFIX(ceilf)(float x) {
  float t = SILK_RT_PREFIX(truncf)(x);
  if (t != x && x > 0.0f) {
    return t + 1.0f;
  }
  return t;
}

/* ============================================================================
 * Freestanding <fenv.h> software fallback environment
 * ============================================================================ */

#ifndef _SILK_FENV_HOSTED_NEXT
const fenv_t SILK_RT_PREFIX(__silk_fe_dfl_env) = { FE_TONEAREST, 0u };
static fenv_t silk_soft_fenv = { FE_TONEAREST, 0u };

int SILK_RT_PREFIX(feclearexcept)(int excepts) {
  silk_soft_fenv.__except_flags &= ~(unsigned int)(excepts & FE_ALL_EXCEPT);
  return 0;
}

int SILK_RT_PREFIX(fegetexceptflag)(fexcept_t *flagp, int excepts) {
  *flagp = silk_soft_fenv.__except_flags & (unsigned int)(excepts & FE_ALL_EXCEPT);
  return 0;
}

int SILK_RT_PREFIX(feraiseexcept)(int excepts) {
  silk_soft_fenv.__except_flags |= (unsigned int)(excepts & FE_ALL_EXCEPT);
  return 0;
}

int SILK_RT_PREFIX(fesetexceptflag)(const fexcept_t *flagp, int excepts) {
  unsigned int mask = (unsigned int)(excepts & FE_ALL_EXCEPT);
  silk_soft_fenv.__except_flags = (silk_soft_fenv.__except_flags & ~mask) | (*flagp & mask);
  return 0;
}

int SILK_RT_PREFIX(fetestexcept)(int excepts) {
  return (int)(silk_soft_fenv.__except_flags & (unsigned int)(excepts & FE_ALL_EXCEPT));
}

int SILK_RT_PREFIX(fegetround)(void) {
  return (int)silk_soft_fenv.__rounding_mode;
}

int SILK_RT_PREFIX(fesetround)(int round) {
  if (round != FE_TONEAREST && round != FE_DOWNWARD &&
      round != FE_UPWARD && round != FE_TOWARDZERO) {
    return -1;
  }
  silk_soft_fenv.__rounding_mode = (unsigned int)round;
  return 0;
}

int SILK_RT_PREFIX(fegetenv)(fenv_t *envp) {
  *envp = silk_soft_fenv;
  return 0;
}

int SILK_RT_PREFIX(feholdexcept)(fenv_t *envp) {
  *envp = silk_soft_fenv;
  silk_soft_fenv.__except_flags = 0u;
  return 0;
}

int SILK_RT_PREFIX(fesetenv)(const fenv_t *envp) {
  silk_soft_fenv = *envp;
  return 0;
}

int SILK_RT_PREFIX(feupdateenv)(const fenv_t *envp) {
  unsigned int saved = silk_soft_fenv.__except_flags;
  silk_soft_fenv = *envp;
  silk_soft_fenv.__except_flags |= saved;
  return 0;
}
#endif /* !_SILK_FENV_HOSTED_NEXT */
