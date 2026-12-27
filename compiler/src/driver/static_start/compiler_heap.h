/* Part of `compiler.c`: the heap of `start.c` for several threads.
 *
 * `start.c` includes this after its heap. What follows there then calls these functions. One lock is
 * enough, because `driver.heap` keeps small blocks for each thread. Only work on the lists is done
 * under it, and nothing that takes long, such as to copy or to clear a large block. */

/* 0: free, 1: taken, 2: taken, and others may wait. */
static int heapLock;
/* Whether there ever was a second thread. */
static int isShared;

static void waitFor(int *word, int value, int isPrivate) {
  __silk_rt_syscall((i64)word, isPrivate ? 128 : 0, value, 0, 0, 0, SYS_futex);
}

static void lock(int *word) {
  int seen = 0;
  int tries;
  if (__atomic_compare_exchange_n(word, &seen, 1, 0, __ATOMIC_ACQUIRE, __ATOMIC_RELAXED)) { return; }
  for (tries = 0; tries < 100; tries++) {
    __builtin_ia32_pause();
    seen = 0;
    if (__atomic_load_n(word, __ATOMIC_RELAXED) == 0
        && __atomic_compare_exchange_n(word, &seen, 1, 0, __ATOMIC_ACQUIRE, __ATOMIC_RELAXED)) {
      return;
    }
  }
  while (__atomic_exchange_n(word, 2, __ATOMIC_ACQUIRE) != 0) { waitFor(word, 2, 1); }
}

static void unlock(int *word) {
  if (__atomic_exchange_n(word, 0, __ATOMIC_RELEASE) == 2) {
    __silk_rt_syscall((i64)word, 129, 1, 0, 0, 0, SYS_futex);
  }
}

static void lockHeap(void) {
  if (isShared) { lock(&heapLock); }
}

static void unlockHeap(void) {
  if (isShared) { unlock(&heapLock); }
}

#undef malloc
#undef free
#undef calloc
#undef realloc
#undef aligned_alloc
#undef posix_memalign
#define malloc own_malloc
#define free own_free
#define calloc own_calloc
#define realloc own_realloc
#define aligned_alloc own_aligned_alloc
#define posix_memalign own_posix_memalign

static void *malloc(u64 size) {
  void *data;
  lockHeap();
  data = heap_malloc(size);
  unlockHeap();
  return data;
}

static void free(void *data) {
  if (data == NULL) { return; }
  lockHeap();
  heap_free(data);
  unlockHeap();
}

static void *calloc(u64 count, u64 size) {
  u64 bytes;
  u8 *data;
  u8 *fresh;
  Chunk *c;
  if (__builtin_mul_overflow(count, size, &bytes)) {
    lastError = ENOMEM;
    return NULL;
  }
  lockHeap();
  fresh = heapFresh;
  data = heap_malloc(bytes);
  if (data != NULL) {
    c = CHUNK(data);
    /* As in `heap_calloc`: what was never in use is zero. */
    if (c->head & MAPPED) {
      bytes = 0;
    } else if (fresh != NULL && heapFresh != fresh && data + bytes > fresh && data < fresh + CUT_SIZE
        && AT(c, SIZE(c)) == top) {
      const u64 used = data < fresh ? (u64)(fresh - data) : 0;
      if (used < bytes) { bytes = used; }
    }
  }
  unlockHeap();
  return data == NULL || bytes == 0 ? data : memset(data, 0, bytes);
}

static void *realloc(void *data, u64 wanted) {
  void *moved;
  u64 have;
  if (isShared && data != NULL && wanted >= 8 * PAGE && wanted < (1ul << 47)) {
    Chunk *c = CHUNK(data);
    int stays;
    lockHeap();
    have = SIZE(c);
    stays = (c->head & (USED | RESTING)) != USED || (c->head & MAPPED) || chunkSize(wanted) <= have;
    if (!stays && have > SMALL_LIMIT) {
      const Chunk *after = AT(c, have);
      const u64 more = chunkSize(wanted) - have;
      stays = after == top ? topSize >= more + 2 * LEAST : !(after->head & USED) && SIZE(after) >= more;
    }
    if (!stays) {
      unlockHeap();
      moved = malloc(wanted);
      if (moved == NULL) { return NULL; }
      memcpy(moved, data, have - 8);
      free(data);
      return moved;
    }
  } else {
    lockHeap();
  }
  moved = heap_realloc(data, wanted);
  unlockHeap();
  return moved;
}

static void *aligned_alloc(u64 alignment, u64 size) {
  void *data;
  lockHeap();
  data = heap_aligned_alloc(alignment, size);
  unlockHeap();
  return data;
}

static int posix_memalign(void **out, u64 alignment, u64 size) {
  int result;
  lockHeap();
  result = heap_posix_memalign(out, alignment, size);
  unlockHeap();
  return result;
}
