/* Silk C compiler-owned <stdatomic.h> (ISO C11-C23, HDR-7). */
#ifndef _SILK_STDATOMIC_H
#define _SILK_STDATOMIC_H

#include <stddef.h>
#include <stdint.h>

#if defined(__STDC_VERSION__) && __STDC_VERSION__ >= 202311L
#define __STDC_VERSION_STDATOMIC_H__ 202311L
#endif

/* Lock-free feature macros mapped to target compiler queries. */
#ifdef __CLANG_ATOMIC_BOOL_LOCK_FREE
#define ATOMIC_BOOL_LOCK_FREE     __CLANG_ATOMIC_BOOL_LOCK_FREE
#define ATOMIC_CHAR_LOCK_FREE     __CLANG_ATOMIC_CHAR_LOCK_FREE
#define ATOMIC_CHAR16_T_LOCK_FREE __CLANG_ATOMIC_CHAR16_T_LOCK_FREE
#define ATOMIC_CHAR32_T_LOCK_FREE __CLANG_ATOMIC_CHAR32_T_LOCK_FREE
#define ATOMIC_WCHAR_T_LOCK_FREE  __CLANG_ATOMIC_WCHAR_T_LOCK_FREE
#define ATOMIC_SHORT_LOCK_FREE    __CLANG_ATOMIC_SHORT_LOCK_FREE
#define ATOMIC_INT_LOCK_FREE      __CLANG_ATOMIC_INT_LOCK_FREE
#define ATOMIC_LONG_LOCK_FREE     __CLANG_ATOMIC_LONG_LOCK_FREE
#define ATOMIC_LLONG_LOCK_FREE    __CLANG_ATOMIC_LLONG_LOCK_FREE
#define ATOMIC_POINTER_LOCK_FREE  __CLANG_ATOMIC_POINTER_LOCK_FREE
#ifdef __CLANG_ATOMIC_CHAR8_T_LOCK_FREE
#define ATOMIC_CHAR8_T_LOCK_FREE  __CLANG_ATOMIC_CHAR8_T_LOCK_FREE
#else
#define ATOMIC_CHAR8_T_LOCK_FREE  ATOMIC_CHAR_LOCK_FREE
#endif
#elif defined(__GCC_ATOMIC_BOOL_LOCK_FREE)
#define ATOMIC_BOOL_LOCK_FREE     __GCC_ATOMIC_BOOL_LOCK_FREE
#define ATOMIC_CHAR_LOCK_FREE     __GCC_ATOMIC_CHAR_LOCK_FREE
#define ATOMIC_CHAR8_T_LOCK_FREE  __GCC_ATOMIC_CHAR_LOCK_FREE
#define ATOMIC_CHAR16_T_LOCK_FREE __GCC_ATOMIC_CHAR16_T_LOCK_FREE
#define ATOMIC_CHAR32_T_LOCK_FREE __GCC_ATOMIC_CHAR32_T_LOCK_FREE
#define ATOMIC_WCHAR_T_LOCK_FREE  __GCC_ATOMIC_WCHAR_T_LOCK_FREE
#define ATOMIC_SHORT_LOCK_FREE    __GCC_ATOMIC_SHORT_LOCK_FREE
#define ATOMIC_INT_LOCK_FREE      __GCC_ATOMIC_INT_LOCK_FREE
#define ATOMIC_LONG_LOCK_FREE     __GCC_ATOMIC_LONG_LOCK_FREE
#define ATOMIC_LLONG_LOCK_FREE    __GCC_ATOMIC_LLONG_LOCK_FREE
#define ATOMIC_POINTER_LOCK_FREE  __GCC_ATOMIC_POINTER_LOCK_FREE
#else
#define ATOMIC_BOOL_LOCK_FREE     2
#define ATOMIC_CHAR_LOCK_FREE     2
#define ATOMIC_CHAR8_T_LOCK_FREE  2
#define ATOMIC_CHAR16_T_LOCK_FREE 2
#define ATOMIC_CHAR32_T_LOCK_FREE 2
#define ATOMIC_WCHAR_T_LOCK_FREE  2
#define ATOMIC_SHORT_LOCK_FREE    2
#define ATOMIC_INT_LOCK_FREE      2
#define ATOMIC_LONG_LOCK_FREE     2
#define ATOMIC_LLONG_LOCK_FREE    2
#define ATOMIC_POINTER_LOCK_FREE  2
#endif

typedef enum memory_order {
#ifdef __ATOMIC_RELAXED
  memory_order_relaxed = __ATOMIC_RELAXED,
  memory_order_consume = __ATOMIC_CONSUME,
  memory_order_acquire = __ATOMIC_ACQUIRE,
  memory_order_release = __ATOMIC_RELEASE,
  memory_order_acq_rel = __ATOMIC_ACQ_REL,
  memory_order_seq_cst = __ATOMIC_SEQ_CST
#else
  memory_order_relaxed = 0,
  memory_order_consume = 1,
  memory_order_acquire = 2,
  memory_order_release = 3,
  memory_order_acq_rel = 4,
  memory_order_seq_cst = 5
#endif
} memory_order;

#define ATOMIC_FLAG_INIT { 0 }
#if !defined(__STDC_VERSION__) || __STDC_VERSION__ < 202311L
#define ATOMIC_VAR_INIT(val) (val)
#endif
#define kill_dependency(expr) (expr)

#if defined(__STDC_VERSION__) && __STDC_VERSION__ >= 201112L

#define __SILK_ATOM_TD(NAME, BASE) typedef _Atomic(BASE) NAME

__SILK_ATOM_TD(atomic_bool, _Bool);
__SILK_ATOM_TD(atomic_char, char);
__SILK_ATOM_TD(atomic_schar, signed char);
__SILK_ATOM_TD(atomic_uchar, unsigned char);
__SILK_ATOM_TD(atomic_short, short);
__SILK_ATOM_TD(atomic_ushort, unsigned short);
__SILK_ATOM_TD(atomic_int, int);
__SILK_ATOM_TD(atomic_uint, unsigned int);
__SILK_ATOM_TD(atomic_long, long);
__SILK_ATOM_TD(atomic_ulong, unsigned long);
__SILK_ATOM_TD(atomic_llong, long long);
__SILK_ATOM_TD(atomic_ullong, unsigned long long);
#if __STDC_VERSION__ >= 202311L
__SILK_ATOM_TD(atomic_char8_t, unsigned char);
#endif
__SILK_ATOM_TD(atomic_char16_t, uint_least16_t);
__SILK_ATOM_TD(atomic_char32_t, uint_least32_t);
__SILK_ATOM_TD(atomic_wchar_t, wchar_t);
__SILK_ATOM_TD(atomic_int_least8_t, int_least8_t);
__SILK_ATOM_TD(atomic_uint_least8_t, uint_least8_t);
__SILK_ATOM_TD(atomic_int_least16_t, int_least16_t);
__SILK_ATOM_TD(atomic_uint_least16_t, uint_least16_t);
__SILK_ATOM_TD(atomic_int_least32_t, int_least32_t);
__SILK_ATOM_TD(atomic_uint_least32_t, uint_least32_t);
__SILK_ATOM_TD(atomic_int_least64_t, int_least64_t);
__SILK_ATOM_TD(atomic_uint_least64_t, uint_least64_t);
__SILK_ATOM_TD(atomic_int_fast8_t, int_fast8_t);
__SILK_ATOM_TD(atomic_uint_fast8_t, uint_fast8_t);
__SILK_ATOM_TD(atomic_int_fast16_t, int_fast16_t);
__SILK_ATOM_TD(atomic_uint_fast16_t, uint_fast16_t);
__SILK_ATOM_TD(atomic_int_fast32_t, int_fast32_t);
__SILK_ATOM_TD(atomic_uint_fast32_t, uint_fast32_t);
__SILK_ATOM_TD(atomic_int_fast64_t, int_fast64_t);
__SILK_ATOM_TD(atomic_uint_fast64_t, uint_fast64_t);
__SILK_ATOM_TD(atomic_intptr_t, intptr_t);
__SILK_ATOM_TD(atomic_uintptr_t, uintptr_t);
__SILK_ATOM_TD(atomic_size_t, size_t);
__SILK_ATOM_TD(atomic_ptrdiff_t, ptrdiff_t);
__SILK_ATOM_TD(atomic_intmax_t, intmax_t);
__SILK_ATOM_TD(atomic_uintmax_t, uintmax_t);

#undef __SILK_ATOM_TD

typedef struct atomic_flag {
  atomic_bool __silk_flag_val;
} atomic_flag;

/* Fences */
static inline void atomic_thread_fence(memory_order ord) {
#if defined(__clang__)
  __c11_atomic_thread_fence(ord);
#else
  __atomic_thread_fence(ord);
#endif
}

static inline void atomic_signal_fence(memory_order ord) {
#if defined(__clang__)
  __c11_atomic_signal_fence(ord);
#else
  __atomic_signal_fence(ord);
#endif
}

/* Flag operations */
static inline _Bool atomic_flag_test_and_set_explicit(volatile atomic_flag *obj, memory_order ord) {
#if defined(__clang__)
  return __c11_atomic_exchange(&obj->__silk_flag_val, 1, ord);
#else
  return __atomic_exchange_n(&obj->__silk_flag_val, 1, ord);
#endif
}

static inline _Bool atomic_flag_test_and_set(volatile atomic_flag *obj) {
  return atomic_flag_test_and_set_explicit(obj, memory_order_seq_cst);
}

static inline void atomic_flag_clear_explicit(volatile atomic_flag *obj, memory_order ord) {
#if defined(__clang__)
  __c11_atomic_store(&obj->__silk_flag_val, 0, ord);
#else
  __atomic_store_n(&obj->__silk_flag_val, 0, ord);
#endif
}

static inline void atomic_flag_clear(volatile atomic_flag *obj) {
  atomic_flag_clear_explicit(obj, memory_order_seq_cst);
}

/* Generic C11 atomic operations */
#if defined(__clang__)
#define atomic_init(obj, val) __c11_atomic_init((obj), (val))
#define atomic_is_lock_free(obj) ((_Bool)__c11_atomic_is_lock_free(sizeof(*(obj))))

#define atomic_store_explicit(obj, val, ord) __c11_atomic_store((obj), (val), (ord))
#define atomic_store(obj, val) __c11_atomic_store((obj), (val), memory_order_seq_cst)

#define atomic_load_explicit(obj, ord) __c11_atomic_load((obj), (ord))
#define atomic_load(obj) __c11_atomic_load((obj), memory_order_seq_cst)

#define atomic_exchange_explicit(obj, val, ord) __c11_atomic_exchange((obj), (val), (ord))
#define atomic_exchange(obj, val) __c11_atomic_exchange((obj), (val), memory_order_seq_cst)

#define atomic_compare_exchange_strong_explicit(obj, exp, des, succ, fail) \
  ((_Bool)__c11_atomic_compare_exchange_strong((obj), (exp), (des), (succ), (fail)))
#define atomic_compare_exchange_strong(obj, exp, des) \
  atomic_compare_exchange_strong_explicit((obj), (exp), (des), memory_order_seq_cst, memory_order_seq_cst)

#define atomic_compare_exchange_weak_explicit(obj, exp, des, succ, fail) \
  ((_Bool)__c11_atomic_compare_exchange_weak((obj), (exp), (des), (succ), (fail)))
#define atomic_compare_exchange_weak(obj, exp, des) \
  atomic_compare_exchange_weak_explicit((obj), (exp), (des), memory_order_seq_cst, memory_order_seq_cst)

#define atomic_fetch_add_explicit(obj, arg, ord) __c11_atomic_fetch_add((obj), (arg), (ord))
#define atomic_fetch_add(obj, arg) __c11_atomic_fetch_add((obj), (arg), memory_order_seq_cst)

#define atomic_fetch_sub_explicit(obj, arg, ord) __c11_atomic_fetch_sub((obj), (arg), (ord))
#define atomic_fetch_sub(obj, arg) __c11_atomic_fetch_sub((obj), (arg), memory_order_seq_cst)

#define atomic_fetch_or_explicit(obj, arg, ord) __c11_atomic_fetch_or((obj), (arg), (ord))
#define atomic_fetch_or(obj, arg) __c11_atomic_fetch_or((obj), (arg), memory_order_seq_cst)

#define atomic_fetch_xor_explicit(obj, arg, ord) __c11_atomic_fetch_xor((obj), (arg), (ord))
#define atomic_fetch_xor(obj, arg) __c11_atomic_fetch_xor((obj), (arg), memory_order_seq_cst)

#define atomic_fetch_and_explicit(obj, arg, ord) __c11_atomic_fetch_and((obj), (arg), (ord))
#define atomic_fetch_and(obj, arg) __c11_atomic_fetch_and((obj), (arg), memory_order_seq_cst)
#else
#define atomic_init(obj, val) (*(obj) = (val))
#define atomic_is_lock_free(obj) ((_Bool)__atomic_is_lock_free(sizeof(*(obj)), (obj)))
#define atomic_store_explicit(obj, val, ord) __atomic_store_n((obj), (val), (ord))
#define atomic_store(obj, val) __atomic_store_n((obj), (val), memory_order_seq_cst)
#define atomic_load_explicit(obj, ord) __atomic_load_n((obj), (ord))
#define atomic_load(obj) __atomic_load_n((obj), memory_order_seq_cst)
#define atomic_exchange_explicit(obj, val, ord) __atomic_exchange_n((obj), (val), (ord))
#define atomic_exchange(obj, val) __atomic_exchange_n((obj), (val), memory_order_seq_cst)
#define atomic_compare_exchange_strong_explicit(obj, exp, des, succ, fail) \
  ((_Bool)__atomic_compare_exchange_n((obj), (exp), (des), 0, (succ), (fail)))
#define atomic_compare_exchange_strong(obj, exp, des) \
  atomic_compare_exchange_strong_explicit((obj), (exp), (des), memory_order_seq_cst, memory_order_seq_cst)
#define atomic_compare_exchange_weak_explicit(obj, exp, des, succ, fail) \
  ((_Bool)__atomic_compare_exchange_n((obj), (exp), (des), 1, (succ), (fail)))
#define atomic_compare_exchange_weak(obj, exp, des) \
  atomic_compare_exchange_weak_explicit((obj), (exp), (des), memory_order_seq_cst, memory_order_seq_cst)
#define atomic_fetch_add_explicit(obj, arg, ord) __atomic_fetch_add((obj), (arg), (ord))
#define atomic_fetch_add(obj, arg) __atomic_fetch_add((obj), (arg), memory_order_seq_cst)
#define atomic_fetch_sub_explicit(obj, arg, ord) __atomic_fetch_sub((obj), (arg), (ord))
#define atomic_fetch_sub(obj, arg) __atomic_fetch_sub((obj), (arg), memory_order_seq_cst)
#define atomic_fetch_or_explicit(obj, arg, ord) __atomic_fetch_or((obj), (arg), (ord))
#define atomic_fetch_or(obj, arg) __atomic_fetch_or((obj), (arg), memory_order_seq_cst)
#define atomic_fetch_xor_explicit(obj, arg, ord) __atomic_fetch_xor((obj), (arg), (ord))
#define atomic_fetch_xor(obj, arg) __atomic_fetch_xor((obj), (arg), memory_order_seq_cst)
#define atomic_fetch_and_explicit(obj, arg, ord) __atomic_fetch_and((obj), (arg), (ord))
#define atomic_fetch_and(obj, arg) __atomic_fetch_and((obj), (arg), memory_order_seq_cst)
#endif

#endif /* C11+ */

#endif /* _SILK_STDATOMIC_H */
