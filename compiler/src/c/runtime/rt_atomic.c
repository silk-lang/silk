/*
 * Silk C Runtime Support Library: Non-Lock-Free Atomics Lock Table (`RT-3`, §9.15)
 *
 * Implements the standard GNU/LLVM `libatomic` ABI (`__atomic_load`, `__atomic_store`,
 * `__atomic_exchange`, `__atomic_compare_exchange`, `__atomic_is_lock_free`) backed by
 * a 64-shard cache-line-aligned spinlock table so arbitrarily large `_Atomic` objects
 * work across every target without external `libatomic` dependencies.
 *
 * Freestanding C11: compiles cleanly with `-nostdinc -I compiler/headers/c -Wall -Wextra -Werror -pedantic-errors`.
 */

#define SILK_RUNTIME 1
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef SILK_RT_PREFIX
#define SILK_ATOM_DECL(ret, name, params) ret SILK_RT_PREFIX(name) params
#define SILK_ATOM_DEF(ret, name, params) ret SILK_RT_PREFIX(name) params
#else
#define SILK_ATOM_STR2(x) #x
#define SILK_ATOM_STR(x) SILK_ATOM_STR2(x)
#ifdef __USER_LABEL_PREFIX__
#define SILK_ATOM_ASM(name) __asm__(SILK_ATOM_STR(__USER_LABEL_PREFIX__) #name)
#else
#define SILK_ATOM_ASM(name) __asm__(#name)
#endif
#define SILK_ATOM_DECL(ret, name, params) ret __silkrt_rt_impl_##name params SILK_ATOM_ASM(name)
#define SILK_ATOM_DEF(ret, name, params) ret __silkrt_rt_impl_##name params
#endif

#define SILK_ATOMIC_LOCK_COUNT 64u
#define SILK_ATOMIC_LOCK_MASK  (SILK_ATOMIC_LOCK_COUNT - 1u)

typedef struct {
  _Alignas(64) unsigned int state;
  unsigned char pad[60];
} silk_atomic_shard;

static silk_atomic_shard silk_atomic_locks[SILK_ATOMIC_LOCK_COUNT];

static size_t silk_atomic_shard_index(const void *ptr) {
  uintptr_t addr = (uintptr_t)ptr;
  return (size_t)(((addr >> 6) ^ (addr >> 12)) & (uintptr_t)SILK_ATOMIC_LOCK_MASK);
}

static void silk_atomic_lock(const void *ptr) {
  unsigned int *lock = &silk_atomic_locks[silk_atomic_shard_index(ptr)].state;
  for (;;) {
    if (__atomic_exchange_n(lock, 1u, __ATOMIC_ACQUIRE) == 0u) {
      return;
    }
    while (__atomic_load_n(lock, __ATOMIC_RELAXED) != 0u) {
      /* Spin until shard lock is released. */
    }
  }
}

static void silk_atomic_unlock(const void *ptr) {
  unsigned int *lock = &silk_atomic_locks[silk_atomic_shard_index(ptr)].state;
  __atomic_store_n(lock, 0u, __ATOMIC_RELEASE);
}

static void silk_atomic_copy(void *dst, const void *src, size_t n) {
  unsigned char *d = (unsigned char *)dst;
  const unsigned char *s = (const unsigned char *)src;
  for (size_t i = 0; i < n; i++) {
    d[i] = s[i];
  }
}

static bool silk_atomic_equal(const void *a, const void *b, size_t n) {
  const unsigned char *pa = (const unsigned char *)a;
  const unsigned char *pb = (const unsigned char *)b;
  for (size_t i = 0; i < n; i++) {
    if (pa[i] != pb[i]) {
      return false;
    }
  }
  return true;
}

static bool silk_is_aligned_lock_free(size_t size, const volatile void *ptr) {
  if (size != 1u && size != 2u && size != 4u && size != 8u) {
    return false;
  }
  if (size > sizeof(void *) && size > 8u) {
    return false;
  }
  if (ptr != NULL && (((uintptr_t)ptr & (uintptr_t)(size - 1u)) != 0u)) {
    return false;
  }
  return true;
}

static int silk_norm_load_model(int model) {
  if (model == __ATOMIC_RELAXED || model == __ATOMIC_CONSUME ||
      model == __ATOMIC_ACQUIRE || model == __ATOMIC_SEQ_CST) {
    return model;
  }
  return __ATOMIC_SEQ_CST;
}

static int silk_norm_store_model(int model) {
  if (model == __ATOMIC_RELAXED || model == __ATOMIC_RELEASE || model == __ATOMIC_SEQ_CST) {
    return model;
  }
  return __ATOMIC_SEQ_CST;
}

static int silk_norm_rmw_model(int model) {
  if (model >= __ATOMIC_RELAXED && model <= __ATOMIC_SEQ_CST) {
    return model;
  }
  return __ATOMIC_SEQ_CST;
}

SILK_ATOM_DECL(bool, __atomic_is_lock_free, (size_t size, const volatile void *ptr));
SILK_ATOM_DEF(bool, __atomic_is_lock_free, (size_t size, const volatile void *ptr)) {
  return silk_is_aligned_lock_free(size, ptr);
}

SILK_ATOM_DECL(void, __atomic_load, (size_t size, const void *src, void *dest, int model));
SILK_ATOM_DEF(void, __atomic_load, (size_t size, const void *src, void *dest, int model)) {
  int ord = silk_norm_load_model(model);
  if (silk_is_aligned_lock_free(size, src)) {
    if (size == 1u) {
      uint8_t v = __atomic_load_n((const uint8_t *)src, ord);
      silk_atomic_copy(dest, &v, 1u);
      return;
    }
    if (size == 2u) {
      uint16_t v = __atomic_load_n((const uint16_t *)src, ord);
      silk_atomic_copy(dest, &v, 2u);
      return;
    }
    if (size == 4u) {
      uint32_t v = __atomic_load_n((const uint32_t *)src, ord);
      silk_atomic_copy(dest, &v, 4u);
      return;
    }
    if (size == 8u) {
      uint64_t v = __atomic_load_n((const uint64_t *)src, ord);
      silk_atomic_copy(dest, &v, 8u);
      return;
    }
  }
  silk_atomic_lock(src);
  silk_atomic_copy(dest, src, size);
  silk_atomic_unlock(src);
}

SILK_ATOM_DECL(void, __atomic_store, (size_t size, void *dest, const void *src, int model));
SILK_ATOM_DEF(void, __atomic_store, (size_t size, void *dest, const void *src, int model)) {
  int ord = silk_norm_store_model(model);
  if (silk_is_aligned_lock_free(size, dest)) {
    if (size == 1u) {
      uint8_t v;
      silk_atomic_copy(&v, src, 1u);
      __atomic_store_n((uint8_t *)dest, v, ord);
      return;
    }
    if (size == 2u) {
      uint16_t v;
      silk_atomic_copy(&v, src, 2u);
      __atomic_store_n((uint16_t *)dest, v, ord);
      return;
    }
    if (size == 4u) {
      uint32_t v;
      silk_atomic_copy(&v, src, 4u);
      __atomic_store_n((uint32_t *)dest, v, ord);
      return;
    }
    if (size == 8u) {
      uint64_t v;
      silk_atomic_copy(&v, src, 8u);
      __atomic_store_n((uint64_t *)dest, v, ord);
      return;
    }
  }
  silk_atomic_lock(dest);
  silk_atomic_copy(dest, src, size);
  silk_atomic_unlock(dest);
}

SILK_ATOM_DECL(void, __atomic_exchange, (size_t size, void *ptr, const void *val, void *ret, int model));
SILK_ATOM_DEF(void, __atomic_exchange, (size_t size, void *ptr, const void *val, void *ret, int model)) {
  int ord = silk_norm_rmw_model(model);
  if (silk_is_aligned_lock_free(size, ptr)) {
    if (size == 1u) {
      uint8_t nv;
      silk_atomic_copy(&nv, val, 1u);
      uint8_t old = __atomic_exchange_n((uint8_t *)ptr, nv, ord);
      silk_atomic_copy(ret, &old, 1u);
      return;
    }
    if (size == 2u) {
      uint16_t nv;
      silk_atomic_copy(&nv, val, 2u);
      uint16_t old = __atomic_exchange_n((uint16_t *)ptr, nv, ord);
      silk_atomic_copy(ret, &old, 2u);
      return;
    }
    if (size == 4u) {
      uint32_t nv;
      silk_atomic_copy(&nv, val, 4u);
      uint32_t old = __atomic_exchange_n((uint32_t *)ptr, nv, ord);
      silk_atomic_copy(ret, &old, 4u);
      return;
    }
    if (size == 8u) {
      uint64_t nv;
      silk_atomic_copy(&nv, val, 8u);
      uint64_t old = __atomic_exchange_n((uint64_t *)ptr, nv, ord);
      silk_atomic_copy(ret, &old, 8u);
      return;
    }
  }
  silk_atomic_lock(ptr);
  silk_atomic_copy(ret, ptr, size);
  silk_atomic_copy(ptr, val, size);
  silk_atomic_unlock(ptr);
}

SILK_ATOM_DECL(bool, __atomic_compare_exchange,
               (size_t size, void *ptr, void *expected, const void *desired, int success_model, int failure_model));
SILK_ATOM_DEF(bool, __atomic_compare_exchange,
              (size_t size, void *ptr, void *expected, const void *desired, int success_model, int failure_model)) {
  int succ = silk_norm_rmw_model(success_model);
  int fail = silk_norm_load_model(failure_model);
  if (silk_is_aligned_lock_free(size, ptr)) {
    if (size == 1u) {
      uint8_t exp_v, des_v;
      silk_atomic_copy(&exp_v, expected, 1u);
      silk_atomic_copy(&des_v, desired, 1u);
      bool ok = __atomic_compare_exchange_n((uint8_t *)ptr, &exp_v, des_v, false, succ, fail);
      if (!ok) { silk_atomic_copy(expected, &exp_v, 1u); }
      return ok;
    }
    if (size == 2u) {
      uint16_t exp_v, des_v;
      silk_atomic_copy(&exp_v, expected, 2u);
      silk_atomic_copy(&des_v, desired, 2u);
      bool ok = __atomic_compare_exchange_n((uint16_t *)ptr, &exp_v, des_v, false, succ, fail);
      if (!ok) { silk_atomic_copy(expected, &exp_v, 2u); }
      return ok;
    }
    if (size == 4u) {
      uint32_t exp_v, des_v;
      silk_atomic_copy(&exp_v, expected, 4u);
      silk_atomic_copy(&des_v, desired, 4u);
      bool ok = __atomic_compare_exchange_n((uint32_t *)ptr, &exp_v, des_v, false, succ, fail);
      if (!ok) { silk_atomic_copy(expected, &exp_v, 4u); }
      return ok;
    }
    if (size == 8u) {
      uint64_t exp_v, des_v;
      silk_atomic_copy(&exp_v, expected, 8u);
      silk_atomic_copy(&des_v, desired, 8u);
      bool ok = __atomic_compare_exchange_n((uint64_t *)ptr, &exp_v, des_v, false, succ, fail);
      if (!ok) { silk_atomic_copy(expected, &exp_v, 8u); }
      return ok;
    }
  }
  silk_atomic_lock(ptr);
  bool eq = silk_atomic_equal(ptr, expected, size);
  if (eq) {
    silk_atomic_copy(ptr, desired, size);
  } else {
    silk_atomic_copy(expected, ptr, size);
  }
  silk_atomic_unlock(ptr);
  return eq;
}

#if defined(__x86_64__) || defined(__aarch64__)
/* GCC calls it after it changed an atomic floating-point number, with the bits of the machine's status register. */
SILK_ATOM_DECL(void, __atomic_feraiseexcept, (int excepts));
SILK_ATOM_DEF(void, __atomic_feraiseexcept, (int excepts)) {
#if defined(__x86_64__)
  enum { INVALID = 1, BY_ZERO = 4, TOO_LARGE = 8, TOO_SMALL = 16, INEXACT = 32 };
#else
  enum { INVALID = 1, BY_ZERO = 2, TOO_LARGE = 4, TOO_SMALL = 8, INEXACT = 16 };
#endif
  volatile float zero = 0.0f, one = 1.0f, three = 3.0f, most = __FLT_MAX__, least = __FLT_MIN__;
  volatile float out;
  if ((excepts & INVALID) != 0) { out = zero / zero; }
  if ((excepts & BY_ZERO) != 0) { out = one / zero; }
  if ((excepts & TOO_LARGE) != 0) { out = most * most; }
  if ((excepts & TOO_SMALL) != 0) { out = least * least; }
  if ((excepts & INEXACT) != 0) { out = one / three; }
  (void)out;
}
#endif
